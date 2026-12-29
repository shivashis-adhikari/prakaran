//! Any server that speaks the OpenAI chat format: DeepSeek, OpenAI, OpenRouter, Ollama, LM Studio, vLLM.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::Problem;
use crate::text::{ascii_digits, re};

pub trait Model: Sync {
    fn name(&self) -> &str;
    /// How many questions it can take at once.
    fn parallel(&self) -> usize;
    fn ask(&self, system: &str, prompt: &str, tokens: u32, stop: &AtomicBool) -> Result<String, Problem>;
}

pub struct Server {
    /// Up to and including /v1.
    pub url: String,
    pub name: String,
    pub key: Option<String>,
    pub gate: Gate,
    /// One for all requests, so connections are reused.
    agent: ureq::Agent,
    /// What this model has refused, so it isn't sent again.
    refused: Mutex<Refused>,
    /// How long an answer usually takes, in seconds.
    usual: Mutex<Option<f64>>,
}

#[derive(Clone, Copy, Default)]
struct Refused {
    temperature: bool,
    tokens: bool,
    effort: bool,
}

impl Server {
    pub fn new(url: String, name: String, key: Option<String>) -> Self {
        Self {
            url: url.trim().trim_end_matches('/').to_owned(),
            name: name.trim().to_owned(),
            key: key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty()),
            gate: Gate::default(),
            agent: agent(),
            refused: Mutex::default(),
            usual: Mutex::default(),
        }
    }

    fn learn(&self, why: &str) -> bool {
        let mut no = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        let why = why.to_lowercase();
        let flag = if why.contains("max_completion_tokens") || why.contains("max_tokens") && why.contains("unsupported")
        {
            &mut no.tokens
        } else if why.contains("temperature") {
            &mut no.temperature
        } else if re!(r"reasoning|effort|thinking|chat_template").is_match(&why) {
            &mut no.effort
        } else {
            return false;
        };
        !std::mem::replace(flag, true)
    }
}

/// How many requests the server has turned out to take at once. Some accounts get four.
pub struct Gate(Mutex<Room>, Condvar);
struct Room {
    inside: usize,
    most: usize,
    served: usize,
}
impl Default for Gate {
    fn default() -> Self {
        Self(Mutex::new(Room { inside: 0, most: usize::MAX, served: 0 }), Condvar::new())
    }
}
impl Gate {
    fn enter(&self, stop: &AtomicBool) -> Result<(), Problem> {
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        while g.inside >= g.most {
            if stop.load(Ordering::Relaxed) {
                return Err(Problem("stopped"));
            }
            g = self.1.wait_timeout(g, Duration::from_millis(50)).unwrap_or_else(PoisonError::into_inner).0;
        }
        g.inside += 1;
        Ok(())
    }
    /// Of 12 sent and 8 refused, the last refusal leaves four running, and that's the limit.
    /// A server can also be busy with somebody else, so after a while one more is tried.
    fn leave(&self, refused: bool) {
        let mut g = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        g.inside = g.inside.saturating_sub(1);
        g.served = if refused { 0 } else { g.served + 1 };
        if refused {
            g.most = g.most.min(g.inside.max(1));
        } else if g.served >= 20 {
            (g.most, g.served) = (g.most.saturating_add(1), 0);
        }
        self.1.notify_one();
    }
}

pub fn is_local(url: &str) -> bool {
    re!(r"^https?://(?:localhost|127\.|\[::1\]|192\.168\.|10\.)").is_match(url)
}

/// A key goes only over HTTPS, or to a machine on the local network.
pub fn usable(url: &str) -> bool {
    url.starts_with("https://") || is_local(url)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(12)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into()
}

const fn code(status: u16) -> &'static str {
    match status {
        401 | 403 => "key",
        402 => "credit",
        404 => "missing",
        429 => "busy",
        400 | 413 | 422 => "refused",
        _ => "other",
    }
}

/// Runs a request on its own thread so that Stop doesn't have to wait for the network.
fn until_stopped<T: Send + 'static>(
    stop: &AtomicBool,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Problem> {
    let (send, receive) = channel();
    std::thread::spawn(move || send.send(work()));
    loop {
        match receive.recv_timeout(Duration::from_millis(50)) {
            Ok(done) => return Ok(done),
            Err(RecvTimeoutError::Disconnected) => return Err(Problem("other")),
            Err(RecvTimeoutError::Timeout) if stop.load(Ordering::Relaxed) => return Err(Problem("stopped")),
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

impl Model for Server {
    fn name(&self) -> &str {
        &self.name
    }
    fn parallel(&self) -> usize {
        if is_local(&self.url) {
            2
        } else if self.url.contains("gonkarouter") {
            4
        } else {
            12
        }
    }

    fn ask(&self, system: &str, prompt: &str, tokens: u32, stop: &AtomicBool) -> Result<String, Problem> {
        if !usable(&self.url) {
            return Err(Problem("address"));
        }
        // Each question is small, so a little reasoning is enough. It counts towards max_tokens.
        let router = self.url.starts_with("https://openrouter.ai/");
        let deep = re!(r"^https://api\.(?:deepseek\.com|gonkarouter\.io)/").is_match(&self.url);
        let mut quiet = self.url.contains("gonkarouter") || deep && tokens <= 120;
        let mut thinks = !quiet && (router || deep);
        let mut extra: u32 = if thinks { 4000 } else { 0 };
        let url = format!("{}/chat/completions", self.url.trim_end_matches('/'));

        let mut dry = false;
        let mut attempt: usize = 0;
        let mut timeouts: usize = 0;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Problem("stopped"));
            }
            let patience = if is_local(&self.url) {
                300
            } else if attempt > 1 {
                90
            } else {
                let cap = if tokens <= 120 { 45.0 } else { 90.0 };
                self.usual.lock().unwrap_or_else(PoisonError::into_inner).map_or(cap, |u| (u * 5.0).clamp(20.0, cap))
                    as u64
            };
            let no = *self.refused.lock().unwrap_or_else(PoisonError::into_inner);
            let mut body = json!({
                "model": self.name,
                "messages": [{ "role": "system", "content": system }, { "role": "user", "content": prompt }],
            });
            body[if no.tokens { "max_completion_tokens" } else { "max_tokens" }] = (tokens + extra).into();
            if !no.temperature {
                body["temperature"] = 0.into();
            }
            if !no.effort && !is_local(&self.url) {
                if quiet && router {
                    body["reasoning"] = json!({ "enabled": false });
                } else if quiet && deep {
                    body["thinking"] = json!({ "type": "disabled" });
                    if self.url.contains("gonkarouter") {
                        body["chat_template_kwargs"] = json!({ "thinking": false, "enable_thinking": false });
                    }
                } else if thinks && router {
                    body["reasoning"] = json!({ "effort": "low" });
                } else if thinks && deep {
                    body["reasoning_effort"] = "low".into();
                }
            }

            let mut request =
                self.agent.post(&url).config().timeout_global(Some(Duration::from_secs(patience))).build();
            if let Some(key) = &self.key {
                request = request.header("authorization", format!("Bearer {key}"));
            }
            let sent = body;
            self.gate.enter(stop)?;
            let began = std::time::Instant::now();
            let answered = until_stopped(stop, move || {
                let mut r = request.send_json(sent)?;
                let wait = r.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                let (status, text) = (r.status().as_u16(), r.body_mut().read_to_string().unwrap_or_default());
                // OpenRouter holds credit back for every request that is running: too many at once, not out of credit
                let held = status == 402 && text.contains("in-flight");
                Ok::<_, ureq::Error>((if held { 429 } else { status }, wait, text))
            });
            self.gate.leave(matches!(answered, Ok(Ok((429, ..)))));
            if std::env::var_os("PRAKARAN_TRACE").is_some() {
                eprintln!(
                    "  [model] {:.1?} tok={tokens} quiet={quiet} try={attempt} {:?}",
                    began.elapsed(),
                    answered.as_ref().map(|r| r.as_ref().map(|r| (r.0, r.2.len())))
                );
            }
            let (timed_out, status, wait, raw) = match answered? {
                Ok((s, w, r)) => (false, s, w, r),
                // one lost connection among sixty questions shouldn't cost the whole answer
                Err(ureq::Error::Timeout(_)) => (true, 503, None, String::new()),
                Err(_) if attempt < 2 => (false, 503, None, String::new()),
                Err(_) => return Err(Problem("offline")),
            };
            if status == 200 {
                let took = began.elapsed().as_secs_f64();
                let mut usual = self.usual.lock().unwrap_or_else(PoisonError::into_inner);
                *usual = Some(usual.map_or(took, |u| u * 0.8 + took * 0.2));
                drop(usual);
                let reply: Value = serde_json::from_str(&raw).unwrap_or_default();
                if reply.get("error").is_some() || reply["choices"].as_array().is_none_or(Vec::is_empty) {
                    if attempt < 4 {
                        attempt += 1;
                        let delay = (800u64 << attempt).min(10_000);
                        until_stopped(stop, move || std::thread::sleep(Duration::from_millis(delay)))?;
                        continue;
                    }
                    return Err(Problem("other"));
                }
                let said = reply["choices"][0]["message"]["content"].as_str().unwrap_or("");
                let said = re!(r"(?s)<think>.*?(?:</think>|$)").replace_all(said, "").trim().to_owned();
                // It thought until the tokens ran out, and never got to the answer or stopped half way through it.
                if !dry && reply["choices"][0]["finish_reason"] == "length" && (said.is_empty() || thinks) {
                    dry = true;
                    if thinks {
                        quiet = true;
                        thinks = false;
                        extra = 0;
                    } else {
                        extra = extra.max(4000);
                    }
                    continue;
                }
                return Ok(said);
            }
            if matches!(status, 400 | 422) && self.learn(&raw) {
                continue;
            }
            if timed_out {
                timeouts += 1;
                if timeouts >= 3 {
                    return Err(Problem("offline"));
                }
                quiet = true;
                thinks = false;
                extra = 0;
                attempt += 1;
                continue;
            }
            if (status == 429 || status >= 500) && attempt < 7 {
                let wait = wait.map_or(800 << attempt, |s| s * 1000).min(20_000);
                attempt += 1;
                until_stopped(stop, move || std::thread::sleep(Duration::from_millis(wait)))?;
                continue;
            }
            return Err(Problem(code(status)));
        }
    }
}

pub fn list(url: &str, key: Option<&str>) -> Result<Vec<String>, Problem> {
    if !usable(url) {
        return Err(Problem("address"));
    }
    let mut request = agent().get(format!("{}/models", url.trim_end_matches('/')));
    if let Some(key) = key {
        request = request.header("authorization", format!("Bearer {key}"));
    }
    let mut r = request.call().map_err(|_| Problem("offline"))?;
    if r.status() != 200 {
        return Err(Problem(code(r.status().as_u16())));
    }
    let reply: Value = r.body_mut().read_json().map_err(|_| Problem("other"))?;
    let mut names: Vec<String> = reply["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m["id"].as_str().map(str::to_owned))
        .filter(|n| {
            !re!(r"(?i)embed|whisper|tts|dall-e|image|moderation|rerank|transcribe|realtime|audio|veo|imagen|sora")
                .is_match(n)
        })
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// The numbers in a reply, whichever digits it used.
pub fn numbers(s: &str) -> Vec<usize> {
    re!("[0-9]+").find_iter(&ascii_digits(s)).filter_map(|m| m.as_str().parse().ok()).collect()
}

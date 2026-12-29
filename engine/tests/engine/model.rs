use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use prakaran_engine::model::{Model, Server, usable};
use serde_json::{Value, json};

fn body_of(stream: &TcpStream) -> Vec<u8> {
    let mut r = BufReader::new(stream);
    let mut size = 0;
    loop {
        let mut line = String::new();
        r.read_line(&mut line).unwrap();
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            size = n.trim().parse().unwrap();
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; size];
    r.read_exact(&mut body).unwrap();
    body
}

/// Answers each request with the next of these, and gives back what was asked.
fn serve(replies: Vec<Value>) -> (String, std::thread::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let asked = std::thread::spawn(move || {
        replies.into_iter().map(|reply| {
        let mut stream = listener.accept().unwrap().0;
        let body = body_of(&stream);
        let reply = reply.to_string();
        write!(stream, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len()).unwrap();
        serde_json::from_slice(&body).unwrap()
    }).collect()
    });
    (url, asked)
}

#[test]
fn a_model_that_thinks_until_it_runs_out_is_asked_again_with_more_room() {
    let (url, asked) = serve(vec![
        json!({ "choices": [{ "finish_reason": "length", "message": { "content": "<think>पहिले" } }] }),
        json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "<think>पहिले</think> 4, 7" } }] }),
    ]);
    let model = Server::new(url, "m".into(), None);
    assert_eq!(model.ask("", "", 80, &AtomicBool::new(false)).unwrap(), "4, 7");
    let asked = asked.join().unwrap();
    assert_eq!((&asked[0]["max_tokens"], &asked[1]["max_tokens"]), (&json!(80), &json!(4080)));
}

#[test]
fn a_server_that_takes_four_at_once_is_soon_sent_four() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let (busy, refused) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let counts = (busy.clone(), refused.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let (busy, refused) = counts.clone();
            std::thread::spawn(move || {
                let mut stream = stream.unwrap();
                let full = busy.fetch_add(1, Ordering::SeqCst) >= 4;
                body_of(&stream);
                if full {
                    refused.fetch_add(1, Ordering::SeqCst);
                } else {
                    std::thread::sleep(Duration::from_millis(60));
                }
                busy.fetch_sub(1, Ordering::SeqCst);
                let body = r#"{"choices":[{"finish_reason":"stop","message":{"content":"1"}}]}"#;
                let _ = write!(
                    stream,
                    "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    if full { "429 Busy" } else { "200 OK" },
                    body.len()
                );
            });
        }
    });
    let model = Server::new(url, "m".into(), None);
    std::thread::scope(|t| {
        for _ in 0..24 {
            t.spawn(|| {
                for _ in 0..3 {
                    assert_eq!(model.ask("", "", 80, &AtomicBool::new(false)).unwrap(), "1");
                }
            });
        }
    });
    // 72 questions: the first wave is refused down to four, and hardly any after that
    assert!(refused.load(Ordering::SeqCst) < 36, "{refused:?}");
}

#[test]
fn credit_held_for_running_requests_is_waited_for() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let held = r#"{"error":{"message":"This request would exceed your available credits given your current in-flight requests."}}"#;
        let none = r#"{"error":{"message":"Insufficient credits"}}"#;
        let fine = r#"{"choices":[{"finish_reason":"stop","message":{"content":"1"}}]}"#;
        for (stream, (status, body)) in
            listener.incoming().zip([("402 Payment Required", held), ("200 OK", fine), ("402 Payment Required", none)])
        {
            let mut stream = stream.unwrap();
            body_of(&stream);
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let model = Server::new(url, "m".into(), None);
    let ask = || model.ask("", "", 80, &AtomicBool::new(false));
    assert_eq!(ask().unwrap(), "1");
    assert_eq!(ask().unwrap_err().0, "credit");
}

#[test]
fn refused_parameters_are_dropped_and_remembered() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let seen = Arc::new(std::sync::Mutex::new(Vec::<Value>::new()));
    let keep = seen.clone();
    let script = [
        (
            "400 Bad Request",
            r#"{"error":{"message":"Unsupported parameter: 'max_tokens'. Use 'max_completion_tokens' instead."}}"#,
        ),
        ("400 Bad Request", r#"{"error":{"message":"'temperature' does not support 0 with this model"}}"#),
        ("200 OK", r#"{"choices":[{"finish_reason":"stop","message":{"content":"OK"}}]}"#),
        ("200 OK", r#"{"choices":[{"finish_reason":"stop","message":{"content":"OK"}}]}"#),
    ];
    std::thread::spawn(move || {
        for (stream, (status, body)) in listener.incoming().zip(script) {
            let mut stream = stream.unwrap();
            let raw = body_of(&stream);
            keep.lock().unwrap().push(serde_json::from_slice(&raw).unwrap());
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let model = Server::new(url, "o3".into(), None);
    assert_eq!(model.ask("s", "p", 50, &AtomicBool::new(false)).unwrap(), "OK");
    assert_eq!(model.ask("s", "p", 50, &AtomicBool::new(false)).unwrap(), "OK");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 4);
    for b in &seen[2..] {
        assert!(
            b.get("max_tokens").is_none() && b.get("temperature").is_none() && b.get("max_completion_tokens").is_some()
        );
    }
    assert!(usable("https://api.openai.com/v1") && usable("http://localhost:11434/v1"));
    assert!(!usable("http://example.com/v1"));
}

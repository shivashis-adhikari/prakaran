//! What the interface can ask for, by name. The window calls this through Tauri, and examples/serve.rs over HTTP.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::draft::Report;
use crate::files::{self, Doc, Piece};
use crate::library::Library;
use crate::model::{self, Model, Server};
use crate::schema::VERSION;
use crate::user::UserData;
use crate::{Problem, draft, export, limits, nkp, preeti, research, update};

/// Tells the window something while a call is still running.
pub type Send = Box<dyn Fn(&str, Value) + std::marker::Send + Sync>;

pub struct App {
    /// Holds user.db and any newer library downloaded since.
    folder: PathBuf,
    lib: RwLock<Arc<Library>>,
    user: Mutex<UserData>,
    key: Mutex<Option<String>>,
    /// Kept between calls, since it learns what the server puts up with.
    model: Mutex<Option<Arc<Server>>>,
    running: Mutex<Arc<AtomicBool>>,
    updating: AtomicBool,
    send: Send,
}

/// The arguments of a call, taken in order.
struct Args(std::vec::IntoIter<Value>);
impl Args {
    fn next<T: DeserializeOwned>(&mut self) -> Result<T, Problem> {
        serde_json::from_value(self.0.next().unwrap_or(Value::Null)).map_err(|e| {
            eprintln!("bad argument: {e}");
            Problem("other")
        })
    }
    fn opt<T: DeserializeOwned>(&mut self) -> Option<T> {
        self.0.next().and_then(|v| serde_json::from_value(v).ok())
    }
}
fn ok(v: impl Serialize) -> Result<Value, Problem> {
    serde_json::to_value(v).map_err(|_| Problem("other"))
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The newest library there is: one downloaded into `folder`, or else the one that came with the app. Older ones are deleted.
/// Each download gets its own name because Windows won't replace a file that is open.
fn open_library(shipped: &Path, folder: &Path) -> rusqlite::Result<Library> {
    let usable = |l: &Library| l.meta("version") == Some(VERSION.to_string());
    let theirs = Library::open(shipped);
    let shipped_last = theirs.as_ref().map_or(0, Library::last_id);
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            name == "library.db" || (name.starts_with("library-") && name.ends_with(".db"))
        })
        .collect();
    candidates.sort();
    let mut best: Option<(i64, PathBuf, Library)> = None;
    let mut old: Vec<PathBuf> = Vec::new();
    for path in candidates {
        if let Ok(mine) = Library::open(&path)
            && usable(&mine)
            && mine.last_id() >= shipped_last
        {
            let last = mine.last_id();
            if best.as_ref().is_none_or(|b| last >= b.0) {
                if let Some((_, prev, prev_lib)) = best.replace((last, path, mine)) {
                    drop(prev_lib);
                    old.push(prev);
                }
                continue;
            }
            drop(mine);
        }
        old.push(path);
    }
    for stale in old {
        let _ = std::fs::remove_file(stale);
    }
    if let Some((_, _, mine)) = best {
        return Ok(mine);
    }
    theirs
}

struct Flag<'a>(&'a AtomicBool);
impl Drop for Flag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl App {
    pub fn new(shipped: PathBuf, folder: &Path, send: Send) -> Result<Self, Problem> {
        std::fs::create_dir_all(folder).map_err(|_| Problem("userdata"))?;
        let user = UserData::open(&folder.join("user.db")).map_err(|_| Problem("userdata"))?;
        let lib = open_library(&shipped, folder).map_err(|_| Problem("library"))?;
        Ok(Self {
            lib: RwLock::new(Arc::new(lib)),
            user: Mutex::new(user),
            key: Mutex::default(),
            model: Mutex::default(),
            running: Mutex::default(),
            updating: AtomicBool::new(false),
            folder: folder.to_path_buf(),
            send,
        })
    }
    pub fn set_key(&self, key: Option<String>) {
        *lock(&self.key) = key;
        *lock(&self.model) = None;
    }
    pub fn has_key(&self) -> bool {
        lock(&self.key).is_some()
    }
    /// Is there any point in asking the keychain for a key?
    pub fn uses_model(&self) -> bool {
        lock(&self.user).settings().ok().and_then(|s| s.get("modelUrl").cloned()).is_some_and(|u| !u.trim().is_empty())
    }
    /// "en" or "ne". The menus need it before the page is there to say.
    pub fn language(&self) -> String {
        self.prefs()["language"].as_str().unwrap_or("en").to_owned()
    }
    fn prefs(&self) -> Value {
        let settings = lock(&self.user).settings().unwrap_or_default();
        settings.get("prefs").and_then(|p| serde_json::from_str(p).ok()).unwrap_or_default()
    }
    /// Whether a Word file is in English, and whether its citations are. Asked for in the call, or as in Settings.
    fn wording(&self, a: &mut Args) -> (bool, bool) {
        let prefs = self.prefs();
        let mut english = |key: &str| a.opt::<String>().as_deref().or(prefs[key].as_str()) == Some("en");
        (english("language"), english("style"))
    }
    fn lib(&self) -> Arc<Library> {
        self.lib.read().unwrap_or_else(PoisonError::into_inner).clone()
    }
    fn model(&self) -> Result<Option<Arc<Server>>, Problem> {
        if let Some(m) = lock(&self.model).clone() {
            return Ok(Some(m));
        }
        let mut s = lock(&self.user).settings()?;
        let mut get = |k: &str| s.remove(k).filter(|v| !v.trim().is_empty());
        let built = get("modelUrl")
            .zip(get("modelName"))
            .map(|(url, name)| Arc::new(Server::new(url, name, lock(&self.key).clone())));
        *lock(&self.model) = built.clone();
        Ok(built)
    }

    pub fn call(&self, method: &str, args: Vec<Value>) -> Result<Value, Problem> {
        let mut a = Args(args.into_iter());
        let lib = self.lib();
        let user = || lock(&self.user);
        match method {
            // library
            "stats" => ok(lib.stats()),
            "search" => {
                let q: String = a.next()?;
                ok(lib.search(&q, &a.next()?, a.next()?, a.next()?))
            }
            "direct" => {
                ok(lib.direct(&a.next::<String>()?).into_iter().filter_map(|id| lib.card(id)).collect::<Vec<_>>())
            }
            "decision" => {
                let id = a.next()?;
                let d = lib.decision(id);
                if d.is_some() {
                    user().look("decision", id)?;
                }
                ok(d)
            }
            "judges" => ok(lib.judges(&a.next::<String>()?)),
            "laws" => ok(lib.law_list(&a.next::<String>()?, true)),
            "law" => ok(lib.law(a.next()?)),
            "sections" => ok(lib.sections(&a.next::<String>()?, 12)),
            "applying" => ok(lib.applying(a.next()?, &a.next::<String>()?)),
            "trace" => ok(lib.trace(&a.next::<String>()?, None, 12)),
            "limits" => ok(limits::find(&lib, &a.next::<String>()?)),
            "preeti" => {
                let text: String = a.next()?;
                ok(if a.next()? { preeti::from_unicode(&text) } else { preeti::to_unicode(&text) })
            }
            "recent" => ok(user().recent("decision", 8)?.into_iter().filter_map(|id| lib.card(id)).collect::<Vec<_>>()),

            // research
            "ask" => self.ask(&lib, &a.next::<String>()?, a.next()?, a.next()?),
            "stop" => {
                lock(&self.running).store(true, Ordering::Relaxed);
                ok(())
            }
            "threads" => ok(user().threads()?),
            "thread" => ok(user().messages(a.next()?)?),
            "renameThread" => ok(user().rename_thread(a.next()?, &a.next::<String>()?)?),
            "moveThread" => ok(user().move_thread(a.next()?, a.next()?)?),
            "deleteThread" => ok(user().delete_thread(a.next()?)?),

            // matters
            "matters" => ok(user().matters()?),
            "addMatter" => ok(user().add_matter(&a.next::<String>()?)?),
            "editMatter" => ok(user().edit_matter(a.next()?, &a.next::<String>()?, &a.next::<String>()?)?),
            "closeMatter" => ok(user().close_matter(a.next()?, a.next()?)?),
            "deleteMatter" => ok(user().delete_matter(a.next()?)?),
            "saved" => {
                let list = user().saved(a.next()?)?;
                ok(list
                    .into_iter()
                    .map(|s| {
                        let decision = s.item.kind == "decision";
                        let card = lib.card(s.item.id).filter(|_| decision);
                        let law = if decision {
                            None
                        } else {
                            lib.law(s.item.id)
                                .map(|l| json!({ "id": l.card.id, "title": l.card.title, "year": l.card.year }))
                        };
                        let mut v = json!({ "card": card, "law": law });
                        if let (Value::Object(v), Ok(Value::Object(s))) = (&mut v, serde_json::to_value(&s)) {
                            v.extend(s);
                        }
                        v
                    })
                    .collect::<Vec<_>>())
            }
            "savedFor" => ok(user().saved_for(&a.next::<String>()?, a.next()?)?),
            "save" => ok(user().save(&a.next()?)?),
            "annotate" => ok(user().annotate(a.next()?, &a.next::<String>()?)?),
            "unsave" => ok(user().unsave(a.next()?)?),

            // drafts
            "drafts" => ok(user().drafts()?),
            "draft" => ok(user().draft(a.next()?)?),
            "moveDraft" => ok(user().move_draft(a.next()?, a.next()?)?),
            "deleteDraft" => ok(user().delete_draft(a.next()?)?),
            "checkFile" => {
                let path: String = a.next()?;
                let doc = read_draft(&path, a.next()?)?;
                let title = Path::new(&path).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let report = check(&lib, &doc);
                ok(user().add_draft(&title, Some(&path), a.next()?, &report)?)
            }
            "checkText" => {
                let doc = files::plain(&a.next::<String>()?);
                let title = crate::text::head(doc.text.lines().next().unwrap_or(""), 60).to_owned();
                let report = check(&lib, &doc);
                ok(user().add_draft(&title, None, a.next()?, &report)?)
            }
            "recheck" => {
                let id = a.next()?;
                let d = user().draft(id)?.ok_or(Problem("other"))?;
                let pages: Option<Vec<Vec<Piece>>> = a.next()?;
                // the file as it is now, if it's still there
                let doc = match &d.path {
                    Some(p) if pages.is_some() || Path::new(p).exists() => read_draft(p, pages)?,
                    _ => Doc { text: d.report.text, damaged: d.report.damaged },
                };
                let report = check(&lib, &doc);
                ok(user().update_draft(id, &report)?)
            }

            // Word files
            "saveAnswer" => {
                let path: String = a.next()?;
                let answer = user().answer(a.next()?)?.ok_or(Problem("other"))?;
                let (english, en_cite) = self.wording(&mut a);
                ok(std::fs::write(path, export::answer_in(&answer, english, en_cite)?)?)
            }
            "saveMatter" => {
                let (path, id): (String, i64) = (a.next()?, a.next()?);
                let (matters, saved) = {
                    let u = user();
                    (u.matters()?, u.saved(id)?)
                };
                let matter = matters.iter().find(|m| m.id == id).ok_or(Problem("other"))?;
                let (english, en_cite) = self.wording(&mut a);
                ok(std::fs::write(path, export::authorities_in(&lib, matter, &saved, english, en_cite)?)?)
            }
            "saveReport" => {
                let path: String = a.next()?;
                let d = user().draft(a.next()?)?.ok_or(Problem("other"))?;
                let wording: Vec<Vec<String>> = a.next()?;
                let (english, en_cite) = self.wording(&mut a);
                ok(std::fs::write(path, export::report_in(&d.title, &d.report, &wording, english, en_cite)?)?)
            }

            // settings
            "settings" => ok(user().settings()?),
            "set" => {
                let (k, v): (String, String) = (a.next()?, a.next()?);
                if k == "modelUrl" && !v.trim().is_empty() && !model::usable(v.trim()) {
                    return Err(Problem("address"));
                }
                user().set(&k, &v)?;
                if matches!(k.as_str(), "modelUrl" | "modelName") {
                    *lock(&self.model) = None;
                }
                ok(())
            }
            "models" => {
                let url: String = a.next()?;
                let key = lock(&self.key).clone();
                ok(model::list(&url, key.as_deref())?)
            }
            "tryModel" => match self.model()? {
                Some(m) => {
                    ok(m.ask("Reply with one word.", "Reply with: OK", 8, &AtomicBool::new(false)).map(|_| true)?)
                }
                None => ok(false),
            },
            "updateLibrary" => {
                if self.updating.compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed).is_err() {
                    return Err(Problem("busy"));
                }
                let _guard = Flag(&self.updating);
                let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
                let target = self.folder.join(format!("library-{stamp}.db"));
                let added =
                    update::update(&lib.path, lib.last_id(), &target, Duration::from_millis(250), nkp::fetch, |n| {
                        (self.send)("update", n.into())
                    })?;
                if added > 0 {
                    let next = Arc::new(Library::open(&target)?);
                    *self.lib.write().unwrap_or_else(PoisonError::into_inner) = next;
                }
                ok(added)
            }
            _ => Err(Problem("other")),
        }
    }

    /// A new question stops the one still running.
    fn ask(&self, lib: &Library, question: &str, thread: Option<i64>, matter: Option<i64>) -> Result<Value, Problem> {
        let mine = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *lock(&self.running), mine.clone()).store(true, Ordering::Relaxed);
        let before = match thread {
            Some(t) => lock(&self.user).asked(t)?,
            None => vec![],
        };
        let model = self.model()?;
        let tell = |s: research::Step| {
            if !mine.load(Ordering::Relaxed) {
                (self.send)("step", json!(s));
            }
        };
        let answer =
            research::research(lib, question, model.as_deref().map(|m| m as &dyn Model), &tell, &before, &mine)?;
        if mine.load(Ordering::Relaxed) {
            return Err(Problem("stopped"));
        }
        let (thread, message) = lock(&self.user).add_answer(thread, matter, &answer)?;
        ok(json!({ "thread": thread, "message": message }))
    }
}

fn check(lib: &Library, doc: &Doc) -> Report {
    Report { damaged: doc.damaged || !lib.readable(&doc.text), ..draft::check(lib, &doc.text) }
}

/// `pages`: what pdf.js read, when the file is a PDF.
fn read_draft(path: &str, pages: Option<Vec<Vec<Piece>>>) -> Result<Doc, Problem> {
    match pages {
        Some(p) => files::pdf(&p),
        None => files::read_document(Path::new(path)),
    }
}

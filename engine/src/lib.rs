//! Prakaran's engine: the library of judgments and laws, search, citation and draft checking, and research.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub mod align;
pub mod app;
pub mod cite;
pub mod dates;
pub mod decision;
pub mod draft;
pub mod export;
pub mod files;
pub mod format;
pub mod laws;
pub mod library;
pub mod limits;
pub mod model;
pub mod nkp;
pub mod preeti;
pub mod query;
pub mod repair;
pub mod research;
pub mod schema;
pub mod text;
pub mod treatment;
pub mod update;
pub mod user;
pub mod write;

/// Does the work on several threads and keeps the order.
pub(crate) fn each<T: Sync, R: Send>(items: &[T], threads: usize, work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(items.iter().map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|s| {
        for _ in 0..threads.min(items.len()) {
            s.spawn(|| {
                while let i = next.fetch_add(1, Ordering::Relaxed)
                    && i < items.len()
                {
                    let r = work(&items[i]);
                    done.lock().unwrap()[i] = Some(r);
                }
            });
        }
    });
    done.into_inner().unwrap().into_iter().flatten().collect()
}
pub(crate) fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, usize::from)
}

/// Why something couldn't be done, as a code. The interface has the words for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Problem(pub &'static str);

impl From<std::io::Error> for Problem {
    fn from(e: std::io::Error) -> Self {
        Self(if e.kind() == std::io::ErrorKind::NotFound { "gone" } else { "other" })
    }
}
impl From<rusqlite::Error> for Problem {
    fn from(e: rusqlite::Error) -> Self {
        eprintln!("{e}");
        Self("other")
    }
}

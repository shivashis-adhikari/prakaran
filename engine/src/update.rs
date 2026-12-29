//! Adds decisions published since the library was built.

use std::path::Path;
use std::time::Duration;

use crate::Problem;
use crate::decision::parse;
use crate::write::Writer;

/// Numbers on the site run on with small holes; this many empty ones in a row is the end.
const GAP: usize = 30;

/// Writes the enlarged library to `to`. Returns how many were added; with none, `to` is left alone.
/// `get` returns None for a number that isn't in use.
pub fn update<E>(
    from: &Path,
    last: i64,
    to: &Path,
    pause: Duration,
    mut get: impl FnMut(i64) -> Result<Option<String>, E>,
    tell: impl Fn(usize),
) -> Result<usize, Problem> {
    let next = to.with_extension("next");
    let _ = std::fs::remove_file(&next);
    let done = fill(from, last, &next, pause, &mut get, &tell);
    if matches!(done, Ok(n) if n > 0) {
        std::fs::rename(&next, to)?;
    } else {
        let _ = std::fs::remove_file(&next);
    }
    done
}

fn fill<E>(
    from: &Path,
    last: i64,
    next: &Path,
    pause: Duration,
    get: &mut impl FnMut(i64) -> Result<Option<String>, E>,
    tell: &impl Fn(usize),
) -> Result<usize, Problem> {
    let mut writer: Option<Writer> = None;
    let (mut added, mut empty, mut id) = (0, 0, last);
    while empty < GAP {
        id += 1;
        let html = match get(id) {
            Ok(html) => html,
            Err(_) if added > 0 => break, // keep what came through; the next update carries on from there
            Err(_) => return Err(Problem("network")),
        };
        if let Some(html) = html {
            empty = 0;
            let w = match &mut writer {
                Some(w) => w,
                None => {
                    std::fs::copy(from, next)?;
                    let mut copy = std::fs::metadata(next)?.permissions();
                    #[allow(clippy::permissions_set_readonly_false)]
                    copy.set_readonly(false); // the one that came with the app may be
                    std::fs::set_permissions(next, copy)?;
                    writer.insert(Writer::open(next)?)
                }
            };
            if w.add_decision(parse(id, &html))? {
                added += 1;
                tell(added);
            }
        } else {
            empty += 1;
        }
        std::thread::sleep(pause);
    }
    if let Some(w) = writer.filter(|_| added > 0) {
        w.finish()?;
    }
    Ok(added)
}

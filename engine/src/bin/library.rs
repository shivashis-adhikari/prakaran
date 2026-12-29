//! Builds data/library.db.
//!
//!     cargo run --release --bin library -- fetch [first] [last]   nkp.gov.np -> data/raw.db
//!     cargo run --release --bin library                           data/raw.db + data/laws.json -> data/library.db
//!
//! Fetching is safe to stop and restart: it only asks for what it doesn't have.

use std::error::Error;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use prakaran_engine::write::{Prepared, Writer, prepare};
use prakaran_engine::{decision, nkp};
use rusqlite::{Connection, params};

const RAW: &str = "data/raw.db";
const OUT: &str = "data/library.db";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("fetch") => {
            fetch(args.get(1).map_or(Ok(1), |s| s.parse())?, args.get(2).map_or(Ok(11_000), |s| s.parse())?)
        }
        None => build(),
        Some(other) => Err(format!("unknown command: {other}").into()),
    }
}

fn fetch(first: i64, last: i64) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all("data")?;
    let db = Connection::open(RAW)?;
    db.execute_batch("PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS nkp (id INTEGER PRIMARY KEY, html BLOB, fetched TEXT NOT NULL);")?;
    let mut failures = 0;
    for id in first..=last {
        if db.query_row("SELECT EXISTS (SELECT 1 FROM nkp WHERE id = ?)", [id], |r| r.get(0))? {
            continue;
        }
        match nkp::fetch(id) {
            Ok(page) => {
                let packed = page
                    .map(|p| {
                        let mut z = GzEncoder::new(Vec::new(), Compression::default());
                        z.write_all(p.as_bytes()).and_then(|()| z.finish())
                    })
                    .transpose()?;
                db.execute("INSERT INTO nkp (id, html, fetched) VALUES (?, ?, datetime('now'))", params![id, packed])?;
                failures = 0;
            }
            Err(e) if failures >= 20 => return Err(format!("giving up after 20 failures in a row: {e}").into()),
            Err(e) => {
                failures += 1;
                eprintln!("{id}: {e}");
                std::thread::sleep(Duration::from_secs(2 * failures));
            }
        }
        if id % 100 == 0 {
            println!("{id}/{last}");
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(())
}

fn build() -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    let next = Path::new(OUT).with_extension("next");
    let _ = std::fs::remove_file(&next);
    let raw = Connection::open(RAW)?;
    let mut lib = Writer::create(&next)?;
    lib.add_laws(serde_json::from_slice(&std::fs::read("data/laws.json")?)?)?;

    let ids: Vec<i64> = raw
        .prepare("SELECT id FROM nkp WHERE html IS NOT NULL ORDER BY id")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    let mut page = raw.prepare("SELECT html FROM nkp WHERE id = ?")?;
    let cores = std::thread::available_parallelism()?.get();
    for (i, some) in ids.chunks(cores * 32).enumerate() {
        let packed: Vec<(i64, Vec<u8>)> =
            some.iter().map(|id| Ok((*id, page.query_row([id], |r| r.get(0))?))).collect::<rusqlite::Result<_>>()?;
        let read = |(id, html): &(i64, Vec<u8>)| -> Option<Prepared> {
            let mut text = String::new();
            GzDecoder::new(&html[..]).read_to_string(&mut text).ok()?;
            prepare(&lib.scanner, decision::parse(*id, &text))
        };
        let ready: Vec<Prepared> = std::thread::scope(|s| {
            let parts: Vec<_> =
                packed.chunks(32).map(|p| s.spawn(move || p.iter().filter_map(read).collect::<Vec<_>>())).collect();
            parts.into_iter().flat_map(|p| p.join().expect("a page that can't be parsed")).collect()
        });
        for d in &ready {
            lib.add_prepared(d)?;
        }
        if i % 8 == 7 {
            println!("{} of {}, {} s", (i + 1) * cores * 32, ids.len(), started.elapsed().as_secs());
        }
    }
    println!("{}", lib.finish()?);
    std::fs::rename(next, OUT)?;
    println!("done in {} s", started.elapsed().as_secs());
    Ok(())
}

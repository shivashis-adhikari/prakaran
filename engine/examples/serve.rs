//! The engine over HTTP, so the interface can be worked on in a browser: `npm run vite` serves the page.
//!
//!     cargo run --release --example serve -- [folder for user data]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use prakaran_engine::app::App;
use serde_json::{Value, json};
use tiny_http::{Header, Method, Response, Server};

fn main() {
    let folder = std::env::args().nth(1).map_or_else(|| std::env::temp_dir().join("prakaran-dev"), PathBuf::from);
    // the page asks for these with /events, twice a second
    let events: Arc<Mutex<Vec<Value>>> = Arc::default();
    let queue = events.clone();
    let send = move |event: &str, data: Value| queue.lock().unwrap().push(json!({ "event": event, "data": data }));
    let app = App::new("data/library.db".into(), &folder, Box::new(send))
        .expect("run it from the project folder, with data/library.db built");
    app.set_key(std::env::var("MODEL_KEY").ok());

    let port = std::env::args().nth(2).unwrap_or_else(|| "5181".into());
    let server = Server::http(format!("127.0.0.1:{port}")).expect("port is taken");
    println!("http://127.0.0.1:{port}, data in {}", folder.display());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for mut request in server.incoming_requests() {
                    let bad_origin = request.headers().iter().find(|h| h.field.equiv("Origin")).is_some_and(|h| {
                        let v = h.value.as_str();
                        !v.starts_with("http://localhost:") && !v.starts_with("http://127.0.0.1:")
                    });
                    if bad_origin {
                        let _ = request.respond(Response::from_string("forbidden").with_status_code(403));
                        continue;
                    }
                    let mut body = String::new();
                    let _ = request.as_reader().read_to_string(&mut body);
                    let reply = if request.url() == "/events" {
                        json!(std::mem::take(&mut *events.lock().unwrap()))
                    } else if *request.method() == Method::Post {
                        let args = serde_json::from_str(&body).unwrap_or_default();
                        match app.call(request.url().trim_start_matches('/'), args) {
                            Ok(value) => json!({ "value": value }),
                            Err(p) => json!({ "problem": p.0 }),
                        }
                    } else {
                        Value::Null
                    };
                    let kind = Header::from_bytes("Content-Type", "application/json").unwrap();
                    let _ = request.respond(Response::from_string(reply.to_string()).with_header(kind));
                }
            });
        }
    });
}

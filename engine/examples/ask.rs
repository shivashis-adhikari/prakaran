//! Research from the command line, one question per argument. Answers go to the same place as the dev server's.
//!
//!     MODEL_URL=http://localhost:11434/v1 MODEL_NAME=qwen3 cargo run --release --example ask -- "अंशबन्डाको हदम्याद कति हो?"

use std::time::Instant;

use prakaran_engine::app::App;
use serde_json::{Value, json};

fn main() {
    let app = App::new("data/library.db".into(), &std::env::temp_dir().join("prakaran-dev"), Box::new(|_, _| {}))
        .expect("run it from the project folder, with data/library.db built");
    let env = |name| std::env::var(name).unwrap_or_default();
    app.set_key(std::env::var("MODEL_KEY").ok());
    let call = |method: &str, args: Vec<Value>| app.call(method, args).unwrap_or_else(|p| panic!("{method}: {}", p.0));
    call("set", vec!["modelUrl".into(), env("MODEL_URL").into()]);
    call("set", vec!["modelName".into(), env("MODEL_NAME").into()]);

    for question in std::env::args().skip(1) {
        let started = Instant::now();
        let thread = call("ask", vec![question.clone().into(), json!(null), json!(null)])["thread"].clone();
        let seconds = started.elapsed().as_secs_f32();
        let messages = call("thread", vec![thread]);
        let a = &messages[0]["answer"];
        let list = |k: &str| a[k].as_array().cloned().unwrap_or_default();
        println!(
            "\n# {question}\n{seconds:.1} s, {} calls{}\n",
            a["model"]["calls"],
            a["model"]["problem"].as_str().map(|p| format!(", {p}")).unwrap_or_default()
        );
        for l in list("lines") {
            println!("{} {}", l["text"].as_str().unwrap_or(""), l["cites"]);
        }
        for l in list("struck") {
            println!("struck ({}): {}", l["why"].as_str().unwrap_or(""), l["text"].as_str().unwrap_or(""));
        }
        for c in list("conflicts") {
            println!("conflict: {c}");
        }
        for e in list("excerpts") {
            println!(
                "[{}] {} {} {}",
                e["n"],
                e["stance"].as_str().unwrap_or("-"),
                e["card"]["number"],
                e["text"].as_str().unwrap_or("").chars().take(160).collect::<String>()
            );
        }
        for s in list("statutes") {
            println!(
                "[{}] {} {}: {}",
                s["n"],
                s["title"].as_str().unwrap_or(""),
                s["no"].as_str().unwrap_or(""),
                s["heading"].as_str().unwrap_or("")
            );
        }
    }
}

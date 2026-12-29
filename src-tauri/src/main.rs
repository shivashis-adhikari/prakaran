#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console behind the window

#[cfg(target_os = "macos")]
mod menu;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use prakaran_engine::app::App as Engine;
use prakaran_engine::files;
use serde_json::Value;
use tauri::async_runtime::spawn_blocking;
use tauri::ipc::Response;
use tauri::path::BaseDirectory;
use tauri::{App, AppHandle, Emitter, Manager, State, Theme, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_window_state::StateFlags;

type Shared<'a> = State<'a, Arc<Engine>>;

#[tauri::command]
async fn engine(state: Shared<'_>, method: String, args: Vec<Value>) -> Result<Value, &'static str> {
    let engine = state.inner().clone();
    spawn_blocking(move || engine.call(&method, args)).await.map_err(|_| "other")?.map_err(|p| p.0)
}

#[tauri::command]
async fn read_pdf(path: PathBuf) -> Result<Response, &'static str> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
        return Err("type");
    }
    spawn_blocking(move || files::read(&path)).await.map_err(|_| "other")?.map(Response::new).map_err(|p| p.0)
}

#[tauri::command]
async fn open_draft(window: WebviewWindow) -> Option<String> {
    spawn_blocking(move || {
        let picked = window
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("Word, PDF, text", &["docx", "pdf", "txt", "md"])
            .blocking_pick_file()?;
        Some(picked.into_path().ok()?.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn save_as(window: WebviewWindow, name: String) -> Option<String> {
    spawn_blocking(move || {
        let name: String = name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], " ");
        let (stem, kind) = name.rsplit_once('.')?;
        let stem: String = stem.trim().chars().take(80).collect();
        let stem = if stem.is_empty() { "Prakaran" } else { stem.as_str() };
        let mut ask = window
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter("Word", &[kind])
            .set_file_name(format!("{stem}.{kind}"));
        if let Ok(documents) = window.path().document_dir() {
            ask = ask.set_directory(documents);
        }
        Some(ask.blocking_save_file()?.into_path().ok()?.to_string_lossy().into_owned())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
fn reveal(path: PathBuf) {
    let _ = tauri_plugin_opener::reveal_item_in_dir(path);
}

#[tauri::command]
fn link(url: &str) {
    if url.starts_with("https://") {
        let _ = tauri_plugin_opener::open_url(url, None::<&str>);
    }
}

#[tauri::command]
fn theme(app: AppHandle, mode: &str) {
    app.set_theme(match mode {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    });
}

/// The menu bar has words in it. Other systems have no menu bar here.
#[tauri::command]
fn language(app: AppHandle, code: &str) {
    #[cfg(target_os = "macos")]
    let _ = menu::set(&app, code == "ne");
    #[cfg(not(target_os = "macos"))]
    let _ = (app, code);
}

fn keychain() -> keyring::Result<keyring::Entry> {
    keyring::Entry::new("np.prakaran.desktop", "model")
}

/// On a Linux desktop with no keyring the key lasts until the app closes.
#[tauri::command]
async fn set_key(state: Shared<'_>, value: Option<String>) -> Result<(), ()> {
    let engine = state.inner().clone();
    let _ = spawn_blocking(move || {
        let kept = keychain().and_then(|k| match &value {
            Some(v) => k.set_password(v),
            None => k.delete_credential(),
        });
        if let (Err(e), true) = (kept, value.is_some()) {
            eprintln!("keychain: {e}");
        }
        engine.set_key(value);
    })
    .await;
    Ok(())
}
#[tauri::command]
fn has_key(state: Shared) -> bool {
    state.has_key()
}

#[tauri::command]
fn ready(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

fn start(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let library = if cfg!(debug_assertions) {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/library.db")
    } else {
        app.path().resolve("library.db", BaseDirectory::Resource)?
    };
    let folder = std::env::var_os("PRAKARAN_DATA").map_or_else(|| app.path().app_data_dir(), |f| Ok(f.into()))?;
    let handle = app.handle().clone();
    let engine = match Engine::new(
        library,
        &folder,
        Box::new(move |event, data| {
            let _ = handle.emit(event, data);
        }),
    ) {
        Ok(engine) => engine,
        Err(e) => {
            let msg = if e.0 == "userdata" {
                format!("Prakaran couldn't open its data folder ({}).", folder.display())
            } else {
                "The library is missing or damaged. Reinstall Prakaran.".into()
            };
            app.dialog().message(msg).kind(MessageDialogKind::Error).blocking_show();
            std::process::exit(1);
        }
    };
    if engine.uses_model() {
        engine.set_key(keychain().and_then(|k| k.get_password()).ok());
    }
    let nepali = engine.language() == "ne";
    app.manage(Arc::new(engine));

    let config = &app.config().app.windows[0];
    let window = WebviewWindowBuilder::from_config(app.handle(), config)?
        .on_navigation(|url| {
            matches!(url.scheme(), "tauri")
                || matches!(url.host_str(), Some("tauri.localhost"))
                || cfg!(debug_assertions) && matches!(url.host_str(), Some("localhost"))
        })
        .build()?;
    #[cfg(target_os = "macos")]
    {
        menu::set(app.handle(), nepali)?;
        app.on_menu_event(|app, item| {
            let _ = app.emit("go", &item.id().0);
        });
        // closing the window leaves the app in the Dock, as Mac apps do
        window.clone().on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
    Ok(())
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        ready(w);
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::all() - StateFlags::VISIBLE - StateFlags::DECORATIONS)
                .build(),
        )
        .setup(start)
        .invoke_handler(tauri::generate_handler![
            engine, read_pdf, open_draft, save_as, reveal, link, theme, language, set_key, has_key, ready
        ])
        .build(tauri::generate_context!())
        .expect("couldn't start")
        .run(|_app, _event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = _event {
                show(_app);
            }
        });
}

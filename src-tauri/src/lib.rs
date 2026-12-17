mod clip;
mod paste;
mod store;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use store::{Entry, Settings, Store};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

pub struct AppState {
    pub store: Mutex<Store>,
    pub focus_mode: AtomicBool,
    shown_at: Mutex<Instant>,
    thumbs: Mutex<HashMap<String, String>>,
}

/// The default shortcut on each platform. On Linux Wayland apps cannot grab keys:
/// bind the `satchel` command in the desktop's keyboard settings instead.
pub fn shortcut() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("Cmd+Shift+V")
    } else if cfg!(target_os = "windows") {
        Some("Super+Shift+V")
    } else if clip::wayland() {
        None
    } else {
        Some("Super+V")
    }
}

#[tauri::command]
fn list(state: tauri::State<AppState>) -> Vec<Entry> {
    state.store.lock().unwrap().load()
}

#[derive(Serialize)]
struct Image {
    url: String,
    width: u32,
    height: u32,
    bytes: usize,
}

#[tauri::command]
async fn image(key: String, state: tauri::State<'_, AppState>) -> Result<Image, String> {
    let png = state.store.lock().unwrap().png(&key);
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(&png))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_dimensions().ok())
        .unwrap_or((0, 0));
    Ok(Image { url: format!("data:image/png;base64,{}", B64.encode(&png)), width, height, bytes: png.len() })
}

#[tauri::command]
async fn thumbnail(key: String, state: tauri::State<'_, AppState>) -> Result<String, String> {
    if let Some(t) = state.thumbs.lock().unwrap().get(&key) {
        return Ok(t.clone());
    }
    let png = state.store.lock().unwrap().png(&key);
    let img = image::load_from_memory(&png).map_err(|e| e.to_string())?;
    let small = img.resize_to_fill(48, 48, image::imageops::FilterType::Triangle);
    let mut out = std::io::Cursor::new(Vec::new());
    small.write_to(&mut out, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let url = format!("data:image/png;base64,{}", B64.encode(out.get_ref()));
    state.thumbs.lock().unwrap().insert(key, url.clone());
    Ok(url)
}

#[tauri::command]
fn copy(key: String, paste: Option<bool>, app: AppHandle, state: tauri::State<AppState>) -> Result<(), String> {
    let (kind, text, png, auto) = {
        let s = state.store.lock().unwrap();
        let auto = paste.unwrap_or(false) && s.settings.paste_on_enter;
        let kind = s.kind(&key).ok_or("unknown entry")?;
        let png = if kind == "image" { s.png(&key) } else { Vec::new() };
        (kind, s.text(&key).unwrap_or_default(), png, auto)
    };
    hide(&app);
    if kind == "image" {
        clip::set_png(&png)?;
    } else {
        clip::set_text(&text)?;
    }
    if auto && paste::method().is_some() {
        paste::paste_later();
    }
    Ok(())
}

#[tauri::command]
fn pin(key: String, state: tauri::State<AppState>) -> bool {
    state.store.lock().unwrap().toggle_pin(&key)
}

#[tauri::command]
fn remove(key: String, state: tauri::State<AppState>) {
    state.store.lock().unwrap().hide(&key);
}

#[tauri::command]
fn open_link(url: String, app: AppHandle) -> Result<(), String> {
    hide(&app);
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(state: tauri::State<AppState>) -> Settings {
    state.store.lock().unwrap().settings.clone()
}

#[tauri::command]
fn set_settings(settings: Settings, app: AppHandle, state: tauri::State<AppState>) {
    use tauri_plugin_autostart::ManagerExt;
    let login = settings.start_at_login;
    state.store.lock().unwrap().save_settings(settings);
    let al = app.autolaunch();
    let _ = if login { al.enable() } else { al.disable() };
}

#[tauri::command]
fn clear_history(state: tauri::State<AppState>) {
    state.store.lock().unwrap().clear();
}

#[tauri::command]
fn reset_all(app: AppHandle, state: tauri::State<AppState>) {
    use tauri_plugin_autostart::ManagerExt;
    state.store.lock().unwrap().reset();
    state.thumbs.lock().unwrap().clear();
    let _ = app.autolaunch().enable();
}

#[tauri::command]
fn close(app: AppHandle) {
    hide(&app);
}

#[tauri::command]
fn platform() -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "shortcut": shortcut(),
        "paste": paste::method(),
        "wayland": cfg!(target_os = "linux") && clip::wayland(),
    })
}

fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    // give focus back to the app the user came from
    #[cfg(target_os = "macos")]
    let _ = app.hide();
}

pub fn toggle(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.is_visible().unwrap_or(false) {
        hide(app);
        return;
    }
    clip::capture_on_open(app);
    *app.state::<AppState>().shown_at.lock().unwrap() = Instant::now();
    let _ = w.center();
    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit("opened", ());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let hidden_start = std::env::args().any(|a| a == "--hidden");
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == "--quit") {
                app.exit(0);
            } else if !argv.iter().any(|a| a == "--hidden") {
                toggle(app);
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ));

    #[cfg(desktop)]
    {
        builder = builder.plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        toggle(app);
                    }
                })
                .build(),
        );
    }

    builder
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // SATCHEL_HOME points Satchel at another data folder, used for demo screenshots
            let data = match std::env::var_os("SATCHEL_HOME") {
                Some(dir) => std::path::PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let store = Store::open(&data.join("state.sqlite"))?;
            let login = store.settings.start_at_login;
            app.manage(AppState {
                store: Mutex::new(store),
                focus_mode: AtomicBool::new(false),
                shown_at: Mutex::new(Instant::now()),
                thumbs: Mutex::new(HashMap::new()),
            });

            {
                // refreshed on every start, so the login entry follows where Satchel is installed
                use tauri_plugin_autostart::ManagerExt;
                let al = app.autolaunch();
                let _ = if login { al.enable() } else { al.disable() };
            }

            #[cfg(desktop)]
            if let Some(keys) = shortcut() {
                use tauri_plugin_global_shortcut::GlobalShortcutExt;
                if let Err(e) = app.global_shortcut().register(keys) {
                    eprintln!("satchel: could not register {keys}: {e}");
                }
            }

            let open_label = match shortcut() {
                Some(k) => format!("Open Satchel    {k}"),
                None => "Open Satchel".into(),
            };
            let open = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let mut tray = TrayIconBuilder::with_id("satchel")
                .tooltip("Satchel")
                .menu(&menu)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => toggle(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            clip::start(app.handle().clone());
            if !hidden_start {
                toggle(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::Focused(false) => {
                let app = window.app_handle();
                let shown = *app.state::<AppState>().shown_at.lock().unwrap();
                if shown.elapsed() > Duration::from_millis(400) {
                    hide(app);
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                hide(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            list, image, thumbnail, copy, pin, remove, open_link, close, platform,
            get_settings, set_settings, clear_history, reset_all
        ])
        .run(tauri::generate_context!())
        .expect("error while running Satchel");
}

mod clip;
mod desktop_keys;
mod paste;
mod store;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use store::{Entry, Settings, Store};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

pub struct AppState {
    pub store: Mutex<Store>,
    pub focus_mode: AtomicBool,
    pub recording_keys: AtomicBool, // the user is choosing a new shortcut in Settings
    shown_at: Mutex<Instant>,
    thumbs: Mutex<HashMap<String, String>>,
    /// set while a new window loads; the page calls `ready` and then it is shown
    show_when_ready: AtomicBool,
    /// bumped on every show and hide, so an old unload timer knows it is stale
    visits: AtomicU64,
}

/// How long the window may stay hidden before its web view is closed to free memory,
/// from the settings (SATCHEL_IDLE_SECS overrides it for tests). None means never.
/// The next open builds the window again, which takes up to a second.
fn idle_unload(app: &AppHandle) -> Option<Duration> {
    if let Some(secs) = std::env::var("SATCHEL_IDLE_SECS").ok().and_then(|s| s.parse().ok()) {
        return Some(Duration::from_secs(secs));
    }
    let minutes = app.state::<AppState>().store.lock().unwrap().settings.unload_minutes;
    (minutes > 0).then(|| Duration::from_secs(minutes as u64 * 60))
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

/// The keys that open Satchel now: the user's own choice, or the platform default.
/// None on Wayland, where apps cannot grab keys.
fn active_shortcut(app: &AppHandle) -> Option<String> {
    if wayland_desktop().is_some() {
        return wayland_desktop().and_then(desktop_keys::current);
    }
    shortcut()?;
    let own = app.state::<AppState>().store.lock().unwrap().settings.shortcut.clone();
    Some(if own.is_empty() { shortcut().unwrap().to_string() } else { own })
}

/// The desktop whose own settings hold Satchel's shortcut (COSMIC, GNOME on Wayland)
fn wayland_desktop() -> Option<desktop_keys::Desktop> {
    let wayland = clip::wayland() || desktop_keys::xwayland();
    if cfg!(target_os = "linux") && wayland { desktop_keys::desktop() } else { None }
}

/// The keys "Use default" restores
fn default_shortcut() -> Option<&'static str> {
    if wayland_desktop().is_some() { Some("Super+V") } else { shortcut() }
}

/// Swap the registered global shortcut for `keys`. Leaves nothing registered when `keys` is None.
#[cfg(desktop)]
fn register(app: &AppHandle, keys: Option<&str>) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let Some(keys) = keys else { return Ok(()) };
    let parsed: Shortcut = keys.parse().map_err(|_| format!("{keys} is not a shortcut Satchel can use"))?;
    gs.register(parsed).map_err(|_| format!("{keys} is taken by another app or the system"))
}

fn tray_label(keys: Option<&str>) -> String {
    match keys {
        Some(k) => format!("Open Satchel    {k}"),
        None => "Open Satchel".into(),
    }
}

struct OpenItem(MenuItem<tauri::Wry>);

/// Use `keys` to open Satchel ("" = the default). Returns the keys now in use,
/// or an error after putting the previous shortcut back.
#[tauri::command]
fn set_shortcut(keys: String, app: AppHandle, state: tauri::State<AppState>) -> Result<String, String> {
    state.recording_keys.store(false, Ordering::SeqCst);
    let keys = keys.trim().to_string();
    let wanted = if keys.is_empty() { default_shortcut().unwrap_or_default().to_string() } else { keys.clone() };
    if let Some(d) = wayland_desktop() {
        let saved = desktop_keys::set(d, &wanted)?;
        let _ = app.state::<OpenItem>().0.set_text(tray_label(Some(&saved)));
        return Ok(saved);
    }
    #[cfg(desktop)]
    if let Err(e) = register(&app, Some(&wanted)) {
        let _ = register(&app, active_shortcut(&app).as_deref());
        return Err(e);
    }
    {
        let mut store = state.store.lock().unwrap();
        let mut settings = store.settings.clone();
        settings.shortcut = keys;
        store.save_settings(settings);
    }
    let _ = app.state::<OpenItem>().0.set_text(tray_label(Some(&wanted)));
    Ok(wanted)
}

/// Stop listening while the user records new keys, so pressing the old ones does not close the window.
#[tauri::command]
fn pause_shortcut(paused: bool, app: AppHandle) {
    app.state::<AppState>().recording_keys.store(paused, Ordering::SeqCst);
    if wayland_desktop().is_some() {
        return;
    }
    #[cfg(desktop)]
    let _ = register(&app, if paused { None } else { active_shortcut(&app) }.as_deref());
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
fn set_settings(mut settings: Settings, app: AppHandle, state: tauri::State<AppState>) {
    use tauri_plugin_autostart::ManagerExt;
    let login = settings.start_at_login;
    let mut store = state.store.lock().unwrap();
    settings.shortcut = store.settings.shortcut.clone(); // only set_shortcut changes it
    store.save_settings(settings);
    drop(store);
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
    // on COSMIC and GNOME the shortcut lives in the desktop's settings: leave it there
    if wayland_desktop().is_none() {
        let keys = shortcut();
        #[cfg(desktop)]
        let _ = register(&app, keys);
        let _ = app.state::<OpenItem>().0.set_text(tray_label(keys));
    }
}

#[tauri::command]
fn close(app: AppHandle) {
    hide(&app);
}

#[tauri::command]
fn platform(app: AppHandle) -> serde_json::Value {
    serde_json::json!({
        "os": std::env::consts::OS,
        "shortcut": active_shortcut(&app),
        "defaultShortcut": default_shortcut(),
        "via": wayland_desktop().map(|d| d.name()),
        "paste": paste::method(),
        "wayland": cfg!(target_os = "linux") && (clip::wayland() || desktop_keys::xwayland()),
        "xwayland": desktop_keys::xwayland(),
    })
}

fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    schedule_unload(app);
    // give focus back to the app the user came from
    #[cfg(target_os = "macos")]
    let _ = app.hide();
}

pub fn toggle(app: &AppHandle) {
    let state = app.state::<AppState>();
    state.visits.fetch_add(1, Ordering::SeqCst);
    let Some(w) = app.get_webview_window("main") else {
        // no window yet, or it was unloaded: build it and show it once the page is ready
        clip::capture_on_open(app);
        state.show_when_ready.store(true, Ordering::SeqCst);
        if let Err(e) = create_window(app) {
            eprintln!("satchel: could not open the window: {e}");
        }
        return;
    };
    if w.is_visible().unwrap_or(false) {
        hide(app);
        return;
    }
    clip::capture_on_open(app);
    show(app, &w);
    let _ = app.emit("opened", ());
}

fn show(app: &AppHandle, w: &tauri::WebviewWindow) {
    *app.state::<AppState>().shown_at.lock().unwrap() = Instant::now();
    let _ = w.center();
    let _ = w.show();
    let _ = w.set_focus();
}

fn create_window(app: &AppHandle) -> tauri::Result<()> {
    let config = app.config().app.windows.iter().find(|w| w.label == "main").cloned()
        .ok_or_else(|| tauri::Error::WindowNotFound)?;
    let w = tauri::WebviewWindowBuilder::from_config(app, &config)?.build()?;
    #[cfg(target_os = "linux")]
    let _ = w.with_webview(|wv| {
        // one small page with no navigation: WebKit's smallest cache is enough
        use webkit2gtk::{CacheModel, WebContextExt, WebViewExt};
        if let Some(ctx) = wv.inner().context() {
            ctx.set_cache_model(CacheModel::DocumentViewer);
        }
    });
    #[cfg(not(target_os = "linux"))]
    let _ = w;
    Ok(())
}

/// Close the web view after it has been hidden for a while; only the small Rust
/// part keeps running and recording the clipboard.
fn schedule_unload(app: &AppHandle) {
    let visit = app.state::<AppState>().visits.fetch_add(1, Ordering::SeqCst) + 1;
    let Some(after) = idle_unload(app) else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        let state = app.state::<AppState>();
        if state.visits.load(Ordering::SeqCst) != visit {
            return; // opened again since
        }
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(w) = handle.get_webview_window("main") {
                if !w.is_visible().unwrap_or(true) {
                    let _ = w.destroy();
                    handle.state::<AppState>().thumbs.lock().unwrap().clear();
                }
            }
        });
    });
}

/// The page calls this once it has loaded, so a new window never shows up empty
#[tauri::command]
fn ready(app: AppHandle) {
    if app.state::<AppState>().show_when_ready.swap(false, Ordering::SeqCst) {
        if let Some(w) = app.get_webview_window("main") {
            show(&app, &w);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    desktop_keys::use_xwayland_on_cinnamon();
    let hidden_start = std::env::args().any(|a| a == "--hidden");
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if argv.iter().any(|a| a == "--quit") {
                app.exit(0);
            } else if !argv.iter().any(|a| a == "--hidden")
                && !app.state::<AppState>().recording_keys.load(Ordering::SeqCst)
            {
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
                recording_keys: AtomicBool::new(false),
                shown_at: Mutex::new(Instant::now()),
                thumbs: Mutex::new(HashMap::new()),
                show_when_ready: AtomicBool::new(false),
                visits: AtomicU64::new(0),
            });

            {
                // refreshed on every start, so the login entry follows where Satchel is installed
                use tauri_plugin_autostart::ManagerExt;
                let al = app.autolaunch();
                let _ = if login { al.enable() } else { al.disable() };
            }

            let mut keys = active_shortcut(app.handle());
            #[cfg(desktop)]
            if wayland_desktop().is_some() {
                // the desktop runs `satchel` on its own shortcut
            } else if let Err(e) = register(app.handle(), keys.as_deref()) {
                // a saved shortcut that no longer works falls back to the default
                eprintln!("satchel: {e}");
                keys = shortcut().map(String::from);
                if let Err(e) = register(app.handle(), keys.as_deref()) {
                    eprintln!("satchel: {e}");
                }
            }

            let open = MenuItem::with_id(app, "open", tray_label(keys.as_deref()), true, None::<&str>)?;
            app.manage(OpenItem(open.clone()));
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
            get_settings, set_settings, set_shortcut, pause_shortcut, clear_history, reset_all, ready
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Satchel")
        .run(|_app, event| {
            // closing the idle window must not quit; only Quit (an explicit exit code) does
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event {
                api.prevent_exit();
            }
        });
}

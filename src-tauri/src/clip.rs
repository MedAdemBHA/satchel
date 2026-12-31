//! Watching and setting the clipboard on each platform.
//!
//! - Windows, macOS and Linux X11: clipboard-rs watches the system clipboard.
//! - Linux Wayland: `wl-paste --watch` (needs the data-control protocol: COSMIC,
//!   KDE Plasma, Hyprland, Sway, river, labwc...). Copies go out through `wl-copy`.
//! - GNOME on Wayland blocks watching: Satchel saves what is on the clipboard each
//!   time the popup opens ("focus" mode).

use crate::AppState;
use clipboard_rs::{
    common::{RustImage, RustImageData},
    Clipboard, ClipboardContext, ClipboardHandler, ClipboardWatcher, ClipboardWatcherContext, ContentFormat,
};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
#[cfg(target_os = "linux")]
use std::sync::{Mutex, MutexGuard, OnceLock};
use tauri::{AppHandle, Emitter, Manager};

/// Formats that password managers set so clipboard managers skip the entry
const SECRET_FORMATS: &[&str] = &[
    "x-kde-passwordManagerHint",
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    "ExcludeClipboardContentFromMonitorProcessing",
];

pub fn wayland() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() && which("wl-paste")
}

fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

fn saved(app: &AppHandle, ok: bool) {
    if ok {
        let _ = app.emit("history-changed", ());
    }
}

/// The one clipboard context Satchel keeps for its whole life.
///
/// On Linux every `ClipboardContext` opens two connections to the X server and starts a
/// thread to answer requests on them, and nothing ever closes them: the thread outlives
/// the context. Making a new one for each copy leaked two X clients every time, until the
/// X server ran out of clients ("Maximum number of clients reached") and refused every new
/// connection, Satchel's own second launch included. So Satchel makes exactly one and
/// shares it: its thread goes on serving what Satchel copied, as it did before.
#[cfg(target_os = "linux")]
fn shared_clipboard() -> Option<&'static Mutex<ClipboardContext>> {
    static CLIPBOARD: OnceLock<Mutex<ClipboardContext>> = OnceLock::new();
    static BUILDING: Mutex<()> = Mutex::new(());
    if CLIPBOARD.get().is_none() {
        // one thread builds it while the others wait, so only one is ever made
        let _building = BUILDING.lock().ok()?;
        if CLIPBOARD.get().is_none() {
            let _ = CLIPBOARD.set(Mutex::new(ClipboardContext::new().ok()?));
        }
    }
    CLIPBOARD.get()
}

/// The clipboard Satchel reads and writes through
#[cfg(target_os = "linux")]
fn clipboard() -> Option<MutexGuard<'static, ClipboardContext>> {
    Some(shared_clipboard()?.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(not(target_os = "linux"))]
fn clipboard() -> Option<ClipboardContext> {
    ClipboardContext::new().ok()
}

pub fn start(app: AppHandle) {
    if std::env::var("SATCHEL_RECORD").as_deref() == Ok("0") {
        return;
    }
    if wayland() {
        start_wayland(app);
    } else {
        std::thread::spawn(move || {
            struct Handler(AppHandle);
            impl ClipboardHandler for Handler {
                fn on_clipboard_change(&mut self) {
                    capture_generic(&self.0);
                }
            }
            match ClipboardWatcherContext::new() {
                Ok(mut w) => {
                    w.add_handler(Handler(app));
                    w.start_watch();
                }
                Err(e) => eprintln!("satchel: cannot watch the clipboard: {e}"),
            }
        });
    }
}

fn start_wayland(app: AppHandle) {
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let mut cmd = Command::new("wl-paste");
        cmd.args(["--watch", "echo", "changed"]).stdout(Stdio::piped()).stderr(Stdio::null());
        // end the watcher when Satchel ends. Left running, every old watcher kept asking the
        // copying app for the data on each copy, which can freeze Chrome and Electron apps
        #[cfg(target_os = "linux")]
        unsafe {
            use std::os::unix::process::CommandExt;
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let child = cmd.spawn();
        let Ok(mut child) = child else { return };
        if let Some(out) = child.stdout.take() {
            for _ in BufReader::new(out).lines().map_while(Result::ok) {
                capture_wayland(&app);
            }
        }
        let _ = child.wait();
        if started.elapsed().as_secs() < 3 {
            // the desktop refused (GNOME on Wayland): fall back to saving on open
            app.state::<AppState>().focus_mode.store(true, Ordering::Relaxed);
            eprintln!("satchel: this desktop does not let apps watch the clipboard; saving on open instead");
        }
    });
}

/// Run a clipboard helper and return what it printed. Gives up after two seconds: an app
/// that never answers must not leave a read hanging, since the copying app waits on it too.
fn run(cmd: &str, args: &[&str]) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::time::{Duration, Instant};
    let mut child = Command::new(cmd).args(args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = reader.join().ok()?;
                return status.success().then_some(buf);
            }
            Ok(None) if start.elapsed() < Duration::from_secs(2) => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                eprintln!("satchel: {cmd} took too long, skipped this copy");
                return None;
            }
        }
    }
}

pub fn capture_wayland(app: &AppHandle) {
    let Some(types) = run("wl-paste", &["--list-types"]) else { return };
    let types = String::from_utf8_lossy(&types);
    if SECRET_FORMATS.iter().any(|s| types.contains(s)) {
        return;
    }
    let state = app.state::<AppState>();
    if types.lines().any(|t| t == "image/png") {
        if let Some(png) = run("wl-paste", &["--no-newline", "--type", "image/png"]) {
            saved(app, state.store.lock().unwrap().add_png(&png));
        }
    } else if types.lines().any(|t| t.starts_with("text/plain") || t == "UTF8_STRING" || t == "STRING" || t == "TEXT") {
        if let Some(text) = run("wl-paste", &["--no-newline", "--type", "text"]) {
            saved(app, state.store.lock().unwrap().add_text(&String::from_utf8_lossy(&text)));
        }
    }
}

pub fn capture_generic(app: &AppHandle) {
    let Some(ctx) = clipboard() else { return };
    let formats = ctx.available_formats().unwrap_or_default();
    if formats.iter().any(|f| SECRET_FORMATS.iter().any(|s| f.contains(s))) {
        return;
    }
    let state = app.state::<AppState>();
    if ctx.has(ContentFormat::Image) {
        if let Ok(png) = ctx.get_image().and_then(|img| img.to_png()) {
            saved(app, state.store.lock().unwrap().add_png(png.get_bytes()));
            return;
        }
    }
    if ctx.has(ContentFormat::Text) {
        if let Ok(text) = ctx.get_text() {
            saved(app, state.store.lock().unwrap().add_text(&text));
        }
    }
}

/// Called when the popup opens, for desktops where watching is not possible.
pub fn capture_on_open(app: &AppHandle) {
    if app.state::<AppState>().focus_mode.load(Ordering::Relaxed) {
        if wayland() {
            capture_wayland(app);
        } else {
            capture_generic(app);
        }
    }
}

pub fn set_text(text: &str) -> Result<(), String> {
    if wayland() && which("wl-copy") {
        return pipe(&["wl-copy"], text.as_bytes());
    }
    clipboard()
        .ok_or_else(|| "cannot reach the clipboard".to_string())?
        .set_text(text.to_string())
        .map_err(|e| e.to_string())
}

pub fn set_png(png: &[u8]) -> Result<(), String> {
    if wayland() && which("wl-copy") {
        return pipe(&["wl-copy", "--type", "image/png"], png);
    }
    let img = RustImageData::from_bytes(png).map_err(|e| e.to_string())?;
    clipboard()
        .ok_or_else(|| "cannot reach the clipboard".to_string())?
        .set_image(img)
        .map_err(|e| e.to_string())
}

fn pipe(cmd: &[&str], data: &[u8]) -> Result<(), String> {
    let mut child = Command::new(cmd[0])
        .args(&cmd[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    child.stdin.take().ok_or("no stdin")?.write_all(data).map_err(|e| e.to_string())?;
    // wl-copy forks to serve the data and exits: reap it so no zombies pile up
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    /// Unix sockets the process has open: every clipboard context of its own keeps two
    fn sockets() -> usize {
        std::fs::read_dir("/proc/self/fd")
            .map(|fds| {
                fds.filter_map(Result::ok)
                    .filter(|fd| fd.path().read_link().map(|l| l.to_string_lossy().starts_with("socket:")).unwrap_or(false))
                    .count()
            })
            .unwrap_or(0)
    }

    /// Needs an X server to talk to, so it does nothing where there is none
    #[test]
    fn keeps_one_clipboard_context() {
        let Some(first) = shared_clipboard() else { return };
        let before = sockets();
        for _ in 0..20 {
            assert!(std::ptr::eq(first, shared_clipboard().unwrap()));
            drop(clipboard().unwrap());
        }
        assert_eq!(sockets(), before);
    }

    /// Changes the clipboard, so run it on purpose: `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn copies_back_through_the_shared_context() {
        let Some(first) = shared_clipboard() else { return };
        let before = sockets();
        for i in 0..3 {
            let text = format!("satchel test {i}");
            clipboard().unwrap().set_text(text.clone()).unwrap();
            assert_eq!(clipboard().unwrap().get_text().unwrap(), text);
        }
        // an image goes out the same way, as PNG
        let icon = include_bytes!("../icons/32x32.png");
        clipboard().unwrap().set_image(RustImageData::from_bytes(icon).unwrap()).unwrap();
        assert!(clipboard().unwrap().has(ContentFormat::Image));
        assert!(clipboard().unwrap().get_image().is_ok());
        assert!(std::ptr::eq(first, shared_clipboard().unwrap()));
        assert_eq!(sockets(), before);
    }
}

//! Pastes into the app the user came from, after Satchel has hidden itself.
//!
//! Windows and macOS send Ctrl+V / Cmd+V through enigo (macOS asks once for
//! Accessibility access). Linux uses whatever helper is installed: xdotool on X11,
//! wtype or ydotool on Wayland. When nothing can paste, the entry simply stays on the
//! clipboard, so the user can paste it by hand.

use std::{thread, time::Duration};

/// Wait long enough for the previous window to get focus back.
const FOCUS_DELAY: Duration = Duration::from_millis(140);

pub fn paste_later() {
    thread::spawn(|| {
        thread::sleep(FOCUS_DELAY);
        if let Err(e) = paste() {
            eprintln!("satchel: could not paste automatically: {e}");
        }
    });
}

/// Whether this system can paste for the user, and with what
pub fn method() -> Option<&'static str> {
    #[cfg(target_os = "windows")]
    return Some("windows");
    #[cfg(target_os = "macos")]
    return Some("macos");
    #[cfg(target_os = "linux")]
    {
        // through Xwayland, xdotool's keys only reach X11 apps: only ydotool reaches every app
        let helpers: &[&str] = if crate::desktop_keys::xwayland() {
            &["ydotool"]
        } else if crate::clip::wayland() {
            &["wtype", "ydotool"]
        } else {
            &["xdotool"]
        };
        helpers.iter().copied().find(|h| which(h))
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    None
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn paste() -> Result<(), String> {
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};
    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    let (modifier, v) = (Key::Meta, Key::Unicode('v'));
    #[cfg(target_os = "windows")]
    let (modifier, v) = (Key::Control, Key::Other(0x56)); // VK_V, the same on every layout
    enigo.key(modifier, Direction::Press).map_err(|e| e.to_string())?;
    let typed = enigo.key(v, Direction::Click);
    enigo.key(modifier, Direction::Release).map_err(|e| e.to_string())?;
    typed.map_err(|e| e.to_string())
}

#[cfg(target_os = "linux")]
fn paste() -> Result<(), String> {
    use std::process::Command;
    let args: &[&str] = match method() {
        Some("xdotool") => &["key", "--clearmodifiers", "ctrl+v"],
        Some("wtype") => &["-M", "ctrl", "v", "-m", "ctrl"],
        // evdev codes: 29 = left ctrl, 47 = v
        Some("ydotool") => &["key", "29:1", "47:1", "47:0", "29:0"],
        _ => return Err("install xdotool (X11), or wtype or ydotool (Wayland)".into()),
    };
    let helper = method().unwrap();
    let ok = Command::new(helper).args(args).status().map_err(|e| e.to_string())?.success();
    if ok { Ok(()) } else { Err(format!("{helper} failed")) }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
fn paste() -> Result<(), String> {
    Err("not supported on this system".into())
}

#[cfg(target_os = "linux")]
fn which(cmd: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
        .unwrap_or(false)
}

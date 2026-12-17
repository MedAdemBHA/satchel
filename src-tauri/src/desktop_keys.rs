//! On Wayland apps cannot grab global keys, so the shortcut that opens Satchel lives in the
//! desktop's own settings. Here Satchel reads and writes its own entry there:
//! COSMIC's custom shortcuts file and GNOME's custom keybindings. Shortcuts use the same
//! "Super+Shift+V" form as the rest of the app.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

static XWAYLAND: AtomicBool = AtomicBool::new(false);

/// Cinnamon's Wayland session has no data-control protocol, and wl-clipboard can crash it
/// (linuxmint/wayland#71). There Satchel runs through Xwayland, like on Cinnamon X11:
/// call this first thing, before any thread or window starts.
pub fn use_xwayland_on_cinnamon() {
    if !cfg!(target_os = "linux") {
        return;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let x = std::env::var_os("DISPLAY").is_some();
    if desktop.contains("CINNAMON") && wayland && x {
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::set_var("GDK_BACKEND", "x11");
        XWAYLAND.store(true, Ordering::SeqCst);
        eprintln!("satchel: Cinnamon on Wayland, running through Xwayland");
    }
}

/// True when Satchel runs through Xwayland on a Wayland desktop (Cinnamon)
pub fn xwayland() -> bool {
    XWAYLAND.load(Ordering::SeqCst)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Desktop {
    Cosmic,
    Gnome,
    Cinnamon,
}

pub fn desktop() -> Option<Desktop> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let d = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase();
    if d.contains("CINNAMON") {
        cinnamon_ready().then_some(Desktop::Cinnamon)
    } else if d.contains("COSMIC") {
        Some(Desktop::Cosmic)
    } else if d.contains("GNOME") && gnome_ready() {
        Some(Desktop::Gnome)
    } else {
        None
    }
}

impl Desktop {
    pub fn name(self) -> &'static str {
        match self {
            Desktop::Cosmic => "cosmic",
            Desktop::Gnome => "gnome",
            Desktop::Cinnamon => "cinnamon",
        }
    }
}

/// The command the desktop should run: the AppImage itself, or this program.
fn command() -> String {
    if let Some(p) = std::env::var_os("APPIMAGE") {
        return p.to_string_lossy().into_owned();
    }
    std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "satchel".into())
}

/// An entry that starts Satchel, whatever path it was installed at
fn runs_satchel(cmd: &str) -> bool {
    let first = cmd.split_whitespace().next().unwrap_or("");
    let base = first.rsplit('/').next().unwrap_or("").to_lowercase();
    base == "satchel" || base.starts_with("satchel_") || base.starts_with("satchel-") || first == command()
}

struct Combo {
    mods: Vec<&'static str>, // Super, Ctrl, Alt, Shift in that order
    key: String,             // as the app writes it: V, 5, F5, Space, Slash…
}

fn parse(keys: &str) -> Result<Combo, String> {
    let mut mods = Vec::new();
    let mut key = None;
    for t in keys.split('+').map(str::trim) {
        match t.to_lowercase().as_str() {
            "super" | "cmd" | "command" | "meta" => mods.push("Super"),
            "ctrl" | "control" => mods.push("Ctrl"),
            "alt" | "option" => mods.push("Alt"),
            "shift" => mods.push("Shift"),
            "" => return Err(format!("{keys} is not a shortcut Satchel can use")),
            _ if key.is_none() => key = Some(t.to_string()),
            _ => return Err(format!("{keys} is not a shortcut Satchel can use")),
        }
    }
    let key = key.ok_or_else(|| format!("{keys} needs a key besides the modifiers"))?;
    let order = ["Super", "Ctrl", "Alt", "Shift"];
    mods.sort_by_key(|m| order.iter().position(|o| o == m));
    mods.dedup();
    Ok(Combo { mods, key })
}

// app key name <-> xkb keysym name, for the keys that differ beyond letter case
const XKB: &[(&str, &str)] = &[
    ("Space", "space"), ("Enter", "Return"), ("Tab", "Tab"), ("Escape", "Escape"), ("Backspace", "BackSpace"),
    ("Delete", "Delete"), ("Insert", "Insert"), ("Home", "Home"), ("End", "End"),
    ("PageUp", "Page_Up"), ("PageDown", "Page_Down"), ("Up", "Up"), ("Down", "Down"), ("Left", "Left"), ("Right", "Right"),
    ("Backquote", "grave"), ("Minus", "minus"), ("Equal", "equal"), ("Comma", "comma"), ("Period", "period"),
    ("Slash", "slash"), ("Backslash", "backslash"), ("Semicolon", "semicolon"), ("Quote", "apostrophe"),
    ("BracketLeft", "bracketleft"), ("BracketRight", "bracketright"),
];

fn to_xkb(key: &str) -> Result<String, String> {
    if key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Ok(key.to_lowercase());
    }
    if key.len() <= 3 && key.starts_with('F') && key[1..].parse::<u8>().is_ok() {
        return Ok(key.to_string());
    }
    XKB.iter().find(|(a, _)| a.eq_ignore_ascii_case(key)).map(|(_, x)| x.to_string())
        .ok_or_else(|| format!("{key} can't be used for a desktop shortcut"))
}

fn from_xkb(sym: &str) -> String {
    if sym.len() == 1 {
        return sym.to_uppercase();
    }
    XKB.iter().find(|(_, x)| x.eq_ignore_ascii_case(sym)).map(|(a, _)| a.to_string()).unwrap_or_else(|| sym.to_string())
}

fn join(mods: &[&str], key: &str) -> String {
    let mut parts: Vec<String> = mods.iter().map(|m| m.to_string()).collect();
    parts.push(key.to_string());
    parts.join("+")
}

/// The keys that open Satchel now, read from the desktop's settings
pub fn current(d: Desktop) -> Option<String> {
    match d {
        Desktop::Cosmic => cosmic_current(),
        Desktop::Gnome => gnome_current(),
        Desktop::Cinnamon => cinnamon_current(),
    }
}

/// Make `keys` open Satchel. Returns the keys as saved.
pub fn set(d: Desktop, keys: &str) -> Result<String, String> {
    let combo = parse(keys)?;
    if combo.mods.is_empty() && !(combo.key.starts_with('F') && combo.key.len() <= 3) {
        return Err("Add Ctrl, Alt, Shift or Super so normal typing still works".into());
    }
    match d {
        Desktop::Cosmic => cosmic_set(&combo),
        Desktop::Gnome => gnome_set(&combo),
        Desktop::Cinnamon => cinnamon_set(&combo),
    }?;
    Ok(join(&combo.mods, &combo.key))
}

// ---------- COSMIC ----------
// ~/.config/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom is a RON map with one
// binding per line, e.g.  (modifiers: [Super], key: "v"): Spawn("/usr/bin/satchel"),
// COSMIC watches the file, so a change works at once.

fn cosmic_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("cosmic/com.system76.CosmicSettings.Shortcuts/v1"))
}

/// (modifiers, key, action) of one binding line
fn cosmic_line(line: &str) -> Option<(Vec<String>, String, String)> {
    let l = line.trim();
    let m0 = l.find("modifiers: [")? + 12;
    let m1 = m0 + l[m0..].find(']')?;
    let mods = l[m0..m1].split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
    let k0 = l.find("key: \"")? + 6;
    let k1 = k0 + l[k0..].find('"')?;
    let a0 = l[k1..].find("):")? + k1 + 2;
    let action = l[a0..].trim().trim_end_matches(',').trim().to_string();
    Some((mods, l[k0..k1].to_string(), action))
}

fn cosmic_spawned(action: &str) -> Option<String> {
    let s = action.strip_prefix("Spawn(\"")?.strip_suffix("\")")?;
    Some(s.replace("\\\"", "\"").replace("\\\\", "\\"))
}

fn same(mods: &[String], key: &str, combo: &Combo, sym: &str) -> bool {
    let mut a: Vec<&str> = mods.iter().map(|s| s.as_str()).collect();
    a.sort();
    let mut b = combo.mods.clone();
    b.sort();
    a == b && key.eq_ignore_ascii_case(sym)
}

fn cosmic_current() -> Option<String> {
    let text = std::fs::read_to_string(cosmic_dir()?.join("custom")).ok()?;
    text.lines().filter_map(cosmic_line).find_map(|(mods, key, action)| {
        let cmd = cosmic_spawned(&action)?;
        runs_satchel(&cmd).then(|| {
            let mods: Vec<&str> = ["Super", "Ctrl", "Alt", "Shift"].into_iter().filter(|m| mods.iter().any(|x| x == m)).collect();
            join(&mods, &from_xkb(&key))
        })
    })
}

fn cosmic_set(combo: &Combo) -> Result<(), String> {
    let sym = to_xkb(&combo.key)?;
    let dir = cosmic_dir().ok_or("can't find the COSMIC settings folder")?;
    let path = dir.join("custom");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "{\n}\n".into());
    let keys = join(&combo.mods, &combo.key);

    // refuse keys COSMIC or another custom shortcut already uses
    let defaults = std::fs::read_to_string("/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1/defaults").unwrap_or_default();
    for (mods, key, action) in text.lines().chain(defaults.lines()).filter_map(cosmic_line) {
        if !same(&mods, &key, combo, &sym) {
            continue;
        }
        if cosmic_spawned(&action).is_some_and(|c| runs_satchel(&c)) {
            continue;
        }
        let what = action.split('(').next().unwrap_or("").to_string();
        let inner = action.trim_end_matches(')').split('(').nth(1).unwrap_or("").trim_matches('"').to_string();
        let what = if inner.is_empty() { what } else { inner };
        return Err(format!("{keys} is already used in COSMIC ({what})"));
    }

    let cmd = command().replace('\\', "\\\\").replace('"', "\\\"");
    let entry = format!("    (modifiers: [{}], key: \"{}\"): Spawn(\"{}\"),", combo.mods.join(", "), sym, cmd);
    let mut out: Vec<String> = Vec::new();
    let mut placed = false;
    for line in text.lines() {
        let ours = cosmic_line(line).and_then(|(_, _, a)| cosmic_spawned(&a)).is_some_and(|c| runs_satchel(&c));
        if ours {
            if !placed {
                out.push(entry.clone());
                placed = true;
            }
            continue;
        }
        out.push(line.to_string());
    }
    if !placed {
        let close = out.iter().rposition(|l| l.trim() == "}").ok_or("COSMIC's shortcuts file looks unusual, so Satchel left it alone")?;
        out.insert(close, entry);
    }
    let new = out.join("\n") + "\n";
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if path.exists() && !dir.join("custom.before-satchel").exists() {
        let _ = std::fs::copy(&path, dir.join("custom.before-satchel"));
    }
    // write next to it, then rename, so COSMIC never reads half a file
    let tmp = dir.join(".custom.satchel");
    std::fs::write(&tmp, new).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

// ---------- GNOME ----------

const MEDIA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ONE: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const OURS: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/satchel/";

fn gsettings(args: &[&str]) -> Option<String> {
    let out = Command::new("gsettings").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn gnome_ready() -> bool {
    gsettings(&["list-keys", MEDIA]).is_some_and(|k| k.lines().any(|l| l == "custom-keybindings"))
}

/// "'/a/', '/b/'" or "@as []" -> paths
fn gnome_paths() -> Vec<String> {
    let raw = gsettings(&["get", MEDIA, "custom-keybindings"]).unwrap_or_default();
    raw.split('\'').skip(1).step_by(2).map(String::from).collect()
}

fn unquote(s: String) -> String {
    s.trim_matches('\'').to_string()
}

fn gnome_ours() -> Option<String> {
    gnome_paths().into_iter().find(|p| {
        let schema = format!("{ONE}:{p}");
        gsettings(&["get", &schema, "command"]).map(unquote).is_some_and(|c| runs_satchel(&c))
    })
}

fn gnome_current() -> Option<String> {
    let p = gnome_ours()?;
    from_accel(&unquote(gsettings(&["get", &format!("{ONE}:{p}"), "binding"])?))
}

/// "<Super><Shift>v" -> "Super+Shift+V"
fn from_accel(b: &str) -> Option<String> {
    let mut mods = Vec::new();
    for (tag, m) in [("<Super>", "Super"), ("<Control>", "Ctrl"), ("<Primary>", "Ctrl"), ("<Alt>", "Alt"), ("<Shift>", "Shift")] {
        if b.contains(tag) && !mods.contains(&m) {
            mods.push(m);
        }
    }
    let key = b.rsplit('>').next().unwrap_or("");
    (!key.is_empty()).then(|| join(&mods, &from_xkb(key)))
}

/// Combo -> "<Super><Shift>v"
fn to_accel(combo: &Combo) -> Result<String, String> {
    let sym = to_xkb(&combo.key)?;
    let tags: String = combo.mods.iter().map(|m| match *m {
        "Super" => "<Super>",
        "Ctrl" => "<Control>",
        "Alt" => "<Alt>",
        _ => "<Shift>",
    }).collect();
    Ok(format!("{tags}{sym}"))
}

fn gnome_set(combo: &Combo) -> Result<(), String> {
    let binding = to_accel(combo)?;
    let path = match gnome_ours() {
        Some(p) => p,
        None => {
            let mut paths = gnome_paths();
            paths.push(OURS.into());
            let list = format!("[{}]", paths.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
            gsettings(&["set", MEDIA, "custom-keybindings", &list]).ok_or("GNOME refused the new shortcut")?;
            OURS.into()
        }
    };
    let schema = format!("{ONE}:{path}");
    for (k, v) in [("name", "Satchel".to_string()), ("command", command()), ("binding", binding)] {
        gsettings(&["set", &schema, k, &v]).ok_or("GNOME refused the new shortcut")?;
    }
    Ok(())
}

// ---------- Cinnamon ----------
// org.cinnamon.desktop.keybindings custom-list holds names like 'custom0'; each one is a
// custom-keybinding at /org/cinnamon/desktop/keybindings/custom-keybindings/<name>/ whose
// binding is a list of accelerators.

const CIN: &str = "org.cinnamon.desktop.keybindings";
const CIN_ONE: &str = "org.cinnamon.desktop.keybindings.custom-keybinding";
const CIN_PATH: &str = "/org/cinnamon/desktop/keybindings/custom-keybindings";

fn cinnamon_ready() -> bool {
    gsettings(&["list-keys", CIN]).is_some_and(|k| k.lines().any(|l| l == "custom-list"))
}

fn cinnamon_names() -> Vec<String> {
    let raw = gsettings(&["get", CIN, "custom-list"]).unwrap_or_default();
    raw.split('\'').skip(1).step_by(2).map(String::from).collect()
}

fn cinnamon_schema(name: &str) -> String {
    format!("{CIN_ONE}:{CIN_PATH}/{name}/")
}

fn cinnamon_ours() -> Option<String> {
    cinnamon_names().into_iter().filter(|n| n != "__dummy__").find(|n| {
        gsettings(&["get", &cinnamon_schema(n), "command"]).map(unquote).is_some_and(|c| runs_satchel(&c))
    })
}

fn cinnamon_current() -> Option<String> {
    let n = cinnamon_ours()?;
    let raw = gsettings(&["get", &cinnamon_schema(&n), "binding"])?; // ['<Super>v']
    let first = raw.split('\'').nth(1)?;
    from_accel(first)
}

fn cinnamon_set(combo: &Combo) -> Result<(), String> {
    let binding = to_accel(combo)?;
    let name = match cinnamon_ours() {
        Some(n) => n,
        None => {
            let mut names = cinnamon_names();
            let n = (0..).map(|i| format!("custom{i}")).find(|n| !names.contains(n)).unwrap();
            names.insert(0, n.clone());
            let list = format!("[{}]", names.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "));
            gsettings(&["set", CIN, "custom-list", &list]).ok_or("Cinnamon refused the new shortcut")?;
            n
        }
    };
    let schema = cinnamon_schema(&name);
    for (k, v) in [("name", "Satchel".to_string()), ("command", command()), ("binding", format!("['{binding}']"))] {
        gsettings(&["set", &schema, k, &v]).ok_or("Cinnamon refused the new shortcut")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cosmic_lines() {
        let (m, k, a) = cosmic_line(r#"    (modifiers: [Super, Shift], key: "v"): Spawn("/usr/bin/satchel"),"#).unwrap();
        assert_eq!(m, vec!["Super", "Shift"]);
        assert_eq!(k, "v");
        assert_eq!(cosmic_spawned(&a).unwrap(), "/usr/bin/satchel");
        assert!(cosmic_line("{").is_none());
        let (m, k, _) = cosmic_line(r#"(modifiers: [], key: "Print"): System(Screenshot),"#).unwrap();
        assert!(m.is_empty());
        assert_eq!(k, "Print");
    }

    #[test]
    fn maps_keys() {
        assert_eq!(to_xkb("V").unwrap(), "v");
        assert_eq!(to_xkb("Space").unwrap(), "space");
        assert_eq!(to_xkb("F5").unwrap(), "F5");
        assert_eq!(from_xkb("v"), "V");
        assert_eq!(from_xkb("grave"), "Backquote");
        let c = parse("Shift+Super+V").unwrap();
        assert_eq!(join(&c.mods, &c.key), "Super+Shift+V");
        assert!(parse("Ctrl+Shift").is_err());
    }

    #[test]
    fn accelerators() {
        assert_eq!(to_accel(&parse("Super+Shift+V").unwrap()).unwrap(), "<Super><Shift>v");
        assert_eq!(from_accel("<Super><Shift>v").unwrap(), "Super+Shift+V");
        assert_eq!(from_accel("<Primary>grave").unwrap(), "Ctrl+Backquote");
    }

    #[test]
    fn knows_satchel() {
        assert!(runs_satchel("/home/me/.local/bin/satchel"));
        assert!(runs_satchel("satchel --toggle"));
        assert!(runs_satchel("/opt/Satchel_0.3.4_amd64.AppImage"));
        assert!(!runs_satchel("code"));
    }
}

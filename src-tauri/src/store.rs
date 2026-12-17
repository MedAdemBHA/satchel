//! History, pins and hidden entries in one SQLite file.
//! On Linux, also reads the history saved by the COSMIC clipboard applet.

use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_TEXT_TO_UI: usize = 40_000;

#[derive(Clone)]
enum Src {
    Own,
    Pin,
    #[allow(dead_code)]
    Applet(i64),
}

#[derive(Serialize, Clone)]
pub struct Entry {
    pub key: String,
    pub kind: String,
    pub text: String,
    pub created: i64,
    pub source: String,
    pub pinned: bool,
    pub lines: usize,
    pub chars: usize,
}

/// What the user can change in the settings panel
#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: String,       // ember, paper, tide
    pub accent: String,      // "" = the theme's own accent, or a #hex color
    pub keep: i64,           // unpinned entries to keep
    pub keep_days: i64,      // 0 = forever
    pub save_images: bool,
    pub start_at_login: bool,
    pub paste_on_enter: bool, // paste into the previous app after copying
    pub unload_minutes: i64,  // close the hidden window after this long to free memory, 0 = never
    pub shortcut: String,     // keys that open Satchel, "" = the platform default
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "ember".into(),
            accent: String::new(),
            keep: 2000,
            keep_days: 0,
            save_images: true,
            start_at_login: true,
            paste_on_enter: true,
            unload_minutes: 5,
            shortcut: String::new(),
        }
    }
}

pub struct Store {
    pub settings: Settings,
    db: Connection,
    applet: Option<PathBuf>,
    index: HashMap<String, (Src, String, String)>, // key -> (where, kind, full text)
}

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn sha1(bytes: &[u8]) -> String {
    sha1_smol::Sha1::from(bytes).digest().to_string()
}

pub fn classify(text: &str) -> &'static str {
    static LINK: OnceLock<Regex> = OnceLock::new();
    static COLOR: OnceLock<Regex> = OnceLock::new();
    static START: OnceLock<Regex> = OnceLock::new();
    static SIGN: OnceLock<Regex> = OnceLock::new();
    let t = text.trim();
    if LINK.get_or_init(|| Regex::new(r"^https?://\S+$").unwrap()).is_match(t) {
        return "link";
    }
    if COLOR.get_or_init(|| Regex::new(r"^#(?:[0-9a-fA-F]{3}){1,2}$").unwrap()).is_match(t) {
        return "color";
    }
    let start = START.get_or_init(|| {
        Regex::new(
            r"(?i)^\s*(def |class |import |from \S+ import|const |let |var |function |return\b|if \(|for \(|while \(|#include|public |private |async |await |export |SELECT |INSERT |UPDATE |CREATE |sudo |cd |git |npm |npx |pnpm |pip |cargo |docker |curl |ls |cat |echo |\$ |<\w+|@\w+)",
        )
        .unwrap()
    });
    let sign = SIGN.get_or_init(|| Regex::new(r"[{};]\s*$|=>|::|\)\s*\{|^\s{2,}\S|</\w+>|\w+\(.*\)").unwrap());
    let lines: Vec<&str> = if t.is_empty() { vec![t] } else { t.lines().collect() };
    let starts = lines.iter().filter(|l| start.is_match(l)).count();
    let signs = lines.iter().filter(|l| sign.is_match(l)).count();
    if lines.len() == 1 {
        return if starts > 0 && (signs > 0 || t.len() < 200) { "code" } else { "text" };
    }
    if (starts + signs) as f64 / lines.len() as f64 >= 0.4 || starts >= 3 {
        "code"
    } else {
        "text"
    }
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Store> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE IF NOT EXISTS pins(key TEXT PRIMARY KEY, kind TEXT, text TEXT,
                                             png BLOB, created INTEGER, pinned_at INTEGER);
             CREATE TABLE IF NOT EXISTS hidden(key TEXT PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS history(key TEXT PRIMARY KEY, kind TEXT, text TEXT,
                                                png BLOB, created INTEGER);
             CREATE INDEX IF NOT EXISTS history_created ON history(created);
             CREATE TABLE IF NOT EXISTS meta(name TEXT PRIMARY KEY, value TEXT);",
        )?;
        let mut store = Store { settings: Settings::default(), db, applet: None, index: HashMap::new() };
        store.import_legacy();
        if let Some(json) = store.meta("settings") {
            store.settings = serde_json::from_str(&json).unwrap_or_default();
        }
        Ok(store)
    }

    /// First run on Linux: bring over the history of the Python version of Satchel.
    fn import_legacy(&mut self) {
        if self.meta("legacy_imported").is_some() {
            return;
        }
        let _ = self.set_meta("legacy_imported", "1");
        let Some(home) = home_dir() else { return };
        let old = home.join(".local/share/satchel/state.sqlite");
        if !old.exists() {
            return;
        }
        let sql = format!(
            "ATTACH DATABASE '{}' AS old;
             INSERT OR IGNORE INTO pins SELECT * FROM old.pins;
             INSERT OR IGNORE INTO hidden SELECT * FROM old.hidden;
             INSERT OR IGNORE INTO history SELECT * FROM old.history;
             DETACH DATABASE old;",
            old.display().to_string().replace('\'', "''")
        );
        if let Err(e) = self.db.execute_batch(&sql) {
            eprintln!("satchel: could not import old history: {e}");
        }
    }

    pub fn meta(&self, name: &str) -> Option<String> {
        self.db
            .query_row("SELECT value FROM meta WHERE name=?", [name], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_meta(&self, name: &str, value: &str) -> rusqlite::Result<usize> {
        self.db.execute("INSERT OR REPLACE INTO meta VALUES(?,?)", params![name, value])
    }

    /// Save one copy. Returns false when there was nothing to save.
    pub fn add_text(&mut self, text: &str) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let key = format!("txt:{}", sha1(text.as_bytes()));
        self.insert(&key, classify(text), text, None)
    }

    pub fn add_png(&mut self, png: &[u8]) -> bool {
        if png.is_empty() || !self.settings.save_images {
            return false;
        }
        let key = format!("img:{}", sha1(png));
        self.insert(&key, "image", "", Some(png))
    }

    fn insert(&mut self, key: &str, kind: &str, text: &str, png: Option<&[u8]>) -> bool {
        let r = (|| -> rusqlite::Result<()> {
            self.db.execute("DELETE FROM hidden WHERE key=?", [key])?;
            self.db.execute(
                "INSERT OR REPLACE INTO history VALUES(?,?,?,?,?)",
                params![key, kind, text, png, now_ms()],
            )?;
            Ok(())
        })();
        self.prune();
        r.is_ok()
    }

    /// Trim history to the size and age chosen in settings. Pins are never trimmed.
    pub fn prune(&mut self) {
        let _ = self.db.execute(
            "DELETE FROM history WHERE key IN (SELECT key FROM history ORDER BY created DESC LIMIT -1 OFFSET ?)",
            [self.settings.keep.max(10)],
        );
        if self.settings.keep_days > 0 {
            let cutoff = now_ms() - self.settings.keep_days * 86_400_000;
            let _ = self.db.execute("DELETE FROM history WHERE created < ?", [cutoff]);
        }
    }

    pub fn save_settings(&mut self, s: Settings) {
        self.settings = s;
        if let Ok(json) = serde_json::to_string(&self.settings) {
            let _ = self.set_meta("settings", &json);
        }
        self.prune();
    }

    /// Delete everything, pins included, and go back to the default settings
    pub fn reset(&mut self) {
        let _ = self.db.execute("DELETE FROM pins", []);
        let _ = self.db.execute("DELETE FROM hidden", []);
        self.clear();
        self.save_settings(Settings::default());
    }

    /// Delete all unpinned history Satchel saved
    pub fn clear(&mut self) {
        let _ = self.db.execute("DELETE FROM history", []);
        // entries read from another app's history can only be hidden
        for (key, (src, _, _)) in &self.index {
            if !matches!(src, Src::Pin) {
                let _ = self.db.execute("INSERT OR IGNORE INTO hidden VALUES(?)", [key]);
            }
        }
    }

    pub fn load(&mut self) -> Vec<Entry> {
        let hidden: HashSet<String> = self
            .db
            .prepare("SELECT key FROM hidden")
            .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
            .unwrap_or_default();
        let mut index = HashMap::new();
        let mut out = Vec::new();
        let mut seen = HashSet::new();

        // pins first, newest pin on top
        if let Ok(mut s) = self.db.prepare("SELECT key, kind, text, created FROM pins ORDER BY pinned_at DESC") {
            let rows = s.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?))
            });
            if let Ok(rows) = rows {
                for (key, kind, text, created) in rows.flatten() {
                    let text = text.unwrap_or_default();
                    seen.insert(key.clone());
                    out.push(entry(&key, &kind, &text, created, "", true));
                    index.insert(key, (Src::Pin, kind, text));
                }
            }
        }

        let mut cands: Vec<(Entry, Src, String)> = Vec::new();
        if let Ok(mut s) = self.db.prepare("SELECT key, kind, text, created FROM history") {
            if let Ok(rows) = s.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?))
            }) {
                for (key, kind, text, created) in rows.flatten() {
                    let text = text.unwrap_or_default();
                    cands.push((entry(&key, &kind, &text, created, "", false), Src::Own, text));
                }
            }
        }
        #[cfg(target_os = "linux")]
        self.load_applet(&mut cands);

        cands.sort_by_key(|c| std::cmp::Reverse(c.0.created));
        let cutoff = if self.settings.keep_days > 0 { now_ms() - self.settings.keep_days * 86_400_000 } else { 0 };
        let pins = out.len();
        for (e, src, text) in cands {
            if out.len() - pins >= self.settings.keep.max(10) as usize || e.created < cutoff {
                break;
            }
            if hidden.contains(&e.key) || !seen.insert(e.key.clone()) {
                continue;
            }
            index.insert(e.key.clone(), (src, e.kind.clone(), text));
            out.push(e);
        }
        self.index = index;
        out
    }

    #[cfg(target_os = "linux")]
    fn load_applet(&mut self, cands: &mut Vec<(Entry, Src, String)>) {
        self.applet = find_applet_db();
        let Some(path) = &self.applet else { return };
        let Ok(con) = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return };
        let sql = "SELECT e.id, e.creation, c.mime, c.content FROM ClipboardEntries e
                   JOIN ClipboardContents c ON c.id = e.id
                   WHERE c.mime IN ('text/plain;charset=utf-8','text/plain','UTF8_STRING','STRING','TEXT',
                                    'chromium/x-source-url','image/png')";
        let Ok(mut s) = con.prepare(sql) else { return };
        let rank = |m: &str| ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT"]
            .iter()
            .position(|x| *x == m)
            .unwrap_or(99);
        struct E { created: i64, text: Option<(usize, String)>, png: Option<String>, source: String }
        let mut entries: HashMap<i64, E> = HashMap::new();
        let rows = s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?, r.get::<_, Vec<u8>>(3)?)));
        let Ok(rows) = rows else { return };
        for (id, created, mime, content) in rows.flatten() {
            let e = entries.entry(id).or_insert(E { created, text: None, png: None, source: String::new() });
            match mime.as_str() {
                "image/png" => e.png = Some(sha1(&content)),
                "chromium/x-source-url" => {
                    let u = String::from_utf8_lossy(&content).trim_matches('\0').to_string();
                    e.source = u
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .trim_start_matches("www.")
                        .split('/')
                        .next()
                        .unwrap_or("")
                        .to_string();
                }
                m => {
                    let r = rank(m);
                    if e.text.as_ref().is_none_or(|(old, _)| r < *old) {
                        e.text = Some((r, String::from_utf8_lossy(&content).to_string()));
                    }
                }
            }
        }
        for (id, e) in entries {
            if let Some(h) = e.png {
                let key = format!("img:{h}");
                cands.push((entry(&key, "image", "", e.created, &e.source, false), Src::Applet(id), String::new()));
            } else if let Some((_, text)) = e.text {
                if text.trim().is_empty() {
                    continue;
                }
                let key = format!("txt:{}", sha1(text.as_bytes()));
                let kind = classify(&text);
                cands.push((entry(&key, kind, &text, e.created, &e.source, false), Src::Applet(id), text));
            }
        }
    }

    pub fn text(&self, key: &str) -> Option<String> {
        self.index.get(key).map(|(_, _, t)| t.clone())
    }

    pub fn kind(&self, key: &str) -> Option<String> {
        self.index.get(key).map(|(_, k, _)| k.clone())
    }

    pub fn png(&self, key: &str) -> Vec<u8> {
        let one = |con: &Connection, sql: &str, p: &dyn rusqlite::ToSql| -> Vec<u8> {
            con.query_row(sql, [p], |r| r.get::<_, Option<Vec<u8>>>(0)).ok().flatten().unwrap_or_default()
        };
        match self.index.get(key).map(|(s, _, _)| s.clone()) {
            Some(Src::Own) => one(&self.db, "SELECT png FROM history WHERE key=?", &key),
            Some(Src::Pin) => one(&self.db, "SELECT png FROM pins WHERE key=?", &key),
            Some(Src::Applet(id)) => match &self.applet {
                Some(p) => Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                    .map(|c| one(&c, "SELECT content FROM ClipboardContents WHERE id=? AND mime='image/png'", &id))
                    .unwrap_or_default(),
                None => Vec::new(),
            },
            None => Vec::new(),
        }
    }

    /// Pin or unpin. Returns true when the entry is now pinned.
    pub fn toggle_pin(&mut self, key: &str) -> bool {
        let pinned: bool = self
            .db
            .query_row("SELECT 1 FROM pins WHERE key=?", [key], |_| Ok(true))
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false);
        if pinned {
            let _ = self.db.execute("DELETE FROM pins WHERE key=?", [key]);
            return false;
        }
        let kind = self.kind(key).unwrap_or_else(|| "text".into());
        let text = self.text(key).unwrap_or_default();
        let png = if kind == "image" { Some(self.png(key)) } else { None };
        let created = self
            .db
            .query_row("SELECT created FROM history WHERE key=?", [key], |r| r.get::<_, i64>(0))
            .unwrap_or_else(|_| now_ms());
        let _ = self.db.execute(
            "INSERT OR REPLACE INTO pins VALUES(?,?,?,?,?,?)",
            params![key, kind, text, png, created, now_ms()],
        );
        true
    }

    pub fn hide(&mut self, key: &str) {
        let _ = self.db.execute("DELETE FROM pins WHERE key=?", [key]);
        let _ = self.db.execute("DELETE FROM history WHERE key=?", [key]);
        let _ = self.db.execute("INSERT OR IGNORE INTO hidden VALUES(?)", [key]);
    }
}

fn entry(key: &str, kind: &str, text: &str, created: i64, source: &str, pinned: bool) -> Entry {
    let chars = text.chars().count();
    let shown: String = if chars > MAX_TEXT_TO_UI { text.chars().take(MAX_TEXT_TO_UI).collect() } else { text.to_string() };
    Entry {
        key: key.into(),
        kind: kind.into(),
        lines: if text.is_empty() { 0 } else { text.lines().count().max(1) },
        chars,
        text: shown,
        created,
        source: source.into(),
        pinned,
    }
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(target_os = "linux")]
fn find_applet_db() -> Option<PathBuf> {
    if std::env::var("SATCHEL_APPLET").as_deref() == Ok("0") {
        return None;
    }
    let home = home_dir()?;
    let bases = [
        home.join(".var/app/io.github.cosmic_utils.cosmic-ext-applet-clipboard-manager/cache"),
        home.join(".cache"),
    ];
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for base in bases {
        let Ok(dirs) = std::fs::read_dir(&base) else { continue };
        for d in dirs.flatten() {
            if !d.file_name().to_string_lossy().contains("clipboard-manager") {
                continue;
            }
            let Ok(files) = std::fs::read_dir(d.path()) else { continue };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                if name.contains("clipboard-manager-db-") && name.ends_with(".sqlite") {
                    let t = f.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                    if best.as_ref().is_none_or(|(bt, _)| t > *bt) {
                        best = Some((t, f.path()));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

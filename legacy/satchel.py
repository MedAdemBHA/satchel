#!/usr/bin/env python3
"""Satchel: a keyboard-first clipboard history popup for Linux.

Satchel watches the clipboard (wl-paste on Wayland, GTK on X11) and keeps its own
history. On COSMIC it also reads the history saved by the cosmic-ext clipboard
applet, if installed.

  satchel           toggle the popup (bind this to Super+V)
  satchel --hidden  start in the background (use at login)
  satchel --filter=X  open on one filter: all, pinned, text, link, code, image
  satchel --quit     stop Satchel

Environment: SATCHEL_HOME (data folder), SATCHEL_KEEP (history size, default 2000),
SATCHEL_RECORD=0 (do not record), SATCHEL_APPLET=0 (ignore the COSMIC applet).
"""
import gi, os, re, sys, time, sqlite3, hashlib, subprocess, glob, threading

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gtk, Gdk, Gio, GLib, GObject, Pango, GdkPixbuf

APP_ID = "io.github.MedAdemBHA.Satchel" + (".Demo" if os.environ.get("SATCHEL_HOME") else "")
APPLET_GLOB = os.path.expanduser(
    "~/.var/app/io.github.cosmic_utils.cosmic-ext-applet-clipboard-manager/cache/"
    "*/*clipboard-manager-db-*.sqlite")
STATE_DIR = os.environ.get("SATCHEL_HOME") or os.path.expanduser("~/.local/share/satchel")
STATE_DB = os.path.join(STATE_DIR, "state.sqlite")
THUMB_DIR = os.path.join(os.environ.get("SATCHEL_HOME") or os.path.expanduser("~/.cache/satchel"), "thumbs")
THUMB = 40  # px, drawn at 20px for hi-dpi
INBOX = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/tmp"), "satchel-inbox" + os.environ.get("SATCHEL_HOME", "").replace("/", "-"))
KEEP = int(os.environ.get("SATCHEL_KEEP", "2000"))  # unpinned entries kept in Satchel's own history
TEXT_MIMES = ("text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT")
MAX_PREVIEW = 30000

FILTERS = [("all", "All"), ("pinned", "Pinned"), ("text", "Text"),
           ("link", "Links"), ("code", "Code"), ("image", "Images")]
KIND_TAG = {"text": "TXT", "link": "URL", "code": "CODE", "image": "IMG", "color": "HEX"}

CODE_LINE = re.compile(
    r"^\s*(def |class |import |from \S+ import|const |let |var |function |return\b|"
    r"if \(|for \(|while \(|#include|public |private |async |await |export |"
    r"SELECT |INSERT |UPDATE |CREATE |sudo |cd |git |npm |npx |pnpm |pip |cargo |"
    r"docker |curl |ls |cat |echo |\$ |<\w+|@\w+)", re.I)
CODE_SIGN = re.compile(r"[{};]\s*$|=>|::|\)\s*\{|^\s{2,}\S|</\w+>|\w+\(.*\)")


def classify(text):
    t = text.strip()
    if re.fullmatch(r"https?://\S+", t):
        return "link"
    if re.fullmatch(r"#(?:[0-9a-fA-F]{3}){1,2}", t):
        return "color"
    lines = t.splitlines() or [t]
    starts = sum(1 for l in lines if CODE_LINE.match(l))
    signs = sum(1 for l in lines if CODE_SIGN.search(l))
    if len(lines) == 1:
        return "code" if starts and (signs or len(t) < 200) else "text"
    if (starts + signs) / len(lines) >= 0.4 or starts >= 3:
        return "code"
    return "text"


def ago(ms):
    s = max(0, time.time() - ms / 1000)
    for unit, n in (("d", 86400), ("h", 3600), ("m", 60)):
        if s >= n:
            return f"{int(s // n)}{unit}"
    return "now"


class Item:
    __slots__ = ("key", "kind", "text", "applet_id", "png", "created", "source",
                 "pinned", "hay", "own")

    def __init__(self, key, kind, text, created, applet_id=None, png=None, source=""):
        self.key, self.kind, self.text, self.created = key, kind, text, created
        self.applet_id, self.png, self.source = applet_id, png, source
        self.pinned = self.own = False
        self.hay = (text or "").lower() + " " + source.lower()


class Store:
    def __init__(self):
        os.makedirs(STATE_DIR, exist_ok=True)
        self.state = sqlite3.connect(STATE_DB)
        self.state.executescript("""
            CREATE TABLE IF NOT EXISTS pins(key TEXT PRIMARY KEY, kind TEXT, text TEXT,
                                            png BLOB, created INTEGER, pinned_at INTEGER);
            CREATE TABLE IF NOT EXISTS hidden(key TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS history(key TEXT PRIMARY KEY, kind TEXT, text TEXT,
                                               png BLOB, created INTEGER);
            CREATE INDEX IF NOT EXISTS history_created ON history(created);""")
        self.applet_path = None
        self.stamp = None

    def applet_db(self):
        if os.environ.get("SATCHEL_APPLET", "1") == "0":
            return None
        dbs = sorted(glob.glob(APPLET_GLOB), key=os.path.getmtime)
        return dbs[-1] if dbs else None

    def changed(self):
        db = self.applet_db()
        stamp = tuple(os.path.getmtime(p) for p in (db, db + "-wal") if p and os.path.exists(p)) if db else ()
        stamp = (stamp, self.state.total_changes)
        if stamp != self.stamp:
            self.stamp = stamp
            return True
        return False

    def add(self, text=None, png=None):
        """Record one copy in Satchel's own history (called by the built-in recorder)."""
        now = int(time.time() * 1000)
        if png:
            key, kind, text = "img:" + hashlib.sha1(png).hexdigest(), "image", ""
        elif text and text.strip():
            key, kind = "txt:" + hashlib.sha1(text.encode()).hexdigest(), classify(text)
        else:
            return False
        self.state.execute("DELETE FROM hidden WHERE key=?", (key,))
        self.state.execute("INSERT OR REPLACE INTO history VALUES(?,?,?,?,?)", (key, kind, text, png, now))
        self.state.execute("""DELETE FROM history WHERE key IN (SELECT key FROM history
                              ORDER BY created DESC LIMIT -1 OFFSET ?)""", (KEEP,))
        self.state.commit()
        return True

    def load(self):
        items, seen, cands = [], set(), []
        hidden = {r[0] for r in self.state.execute("SELECT key FROM hidden")}
        pins = {}
        for key, kind, text, png, created in self.state.execute(
                "SELECT key, kind, text, png, created FROM pins ORDER BY pinned_at DESC"):
            it = Item(key, kind, text, created, png=png)
            it.pinned = True
            pins[key] = it
        db = self.applet_db()
        if db:
            try:
                con = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=1)
                rows = con.execute("""
                    SELECT e.id, e.creation, c.mime, c.content
                    FROM ClipboardEntries e JOIN ClipboardContents c ON c.id = e.id
                    WHERE c.mime IN ('text/plain;charset=utf-8','text/plain','UTF8_STRING',
                                     'STRING','TEXT','chromium/x-source-url')
                       OR c.mime = 'image/png'
                    ORDER BY e.creation DESC""").fetchall()
                # image rows: keep the blob out, fetch on demand
                entries = {}
                for eid, created, mime, content in rows:
                    e = entries.setdefault(eid, {"created": created})
                    if mime == "image/png":
                        e["png_len"] = len(content)
                        e["png_hash"] = hashlib.sha1(content).hexdigest()
                    elif mime == "chromium/x-source-url":
                        e["source"] = bytes(content).decode("utf-8", "replace").strip("\x00")
                    elif "text" not in e:
                        e["text"] = bytes(content).decode("utf-8", "replace")
                    elif TEXT_MIMES.index(mime) < e.get("rank", 99):
                        e["text"] = bytes(content).decode("utf-8", "replace")
                    if mime in TEXT_MIMES:
                        e["rank"] = min(e.get("rank", 99), TEXT_MIMES.index(mime))
                con.close()
                self.applet_path = db
                for eid, e in sorted(entries.items(), key=lambda kv: -kv[1]["created"]):
                    src = re.sub(r"^https?://(www\.)?", "", e.get("source", "")).split("/")[0]
                    if "png_hash" in e:
                        key = "img:" + e["png_hash"]
                        it = Item(key, "image", "", e["created"], applet_id=eid, source=src)
                    elif e.get("text", "").strip():
                        text = e["text"]
                        key = "txt:" + hashlib.sha1(text.encode()).hexdigest()
                        it = Item(key, classify(text), text, e["created"], applet_id=eid, source=src)
                    else:
                        continue
                    cands.append(it)
            except sqlite3.Error as err:
                print("satchel: cannot read applet history:", err, file=sys.stderr)
        for key, kind, text, created in self.state.execute(
                "SELECT key, kind, text, created FROM history"):
            it = Item(key, kind, text or "", created)
            it.own = True
            cands.append(it)
        cands.sort(key=lambda i: -i.created)
        for it in cands:
            if it.key in seen or it.key in hidden:
                continue
            seen.add(it.key)
            if it.key in pins:
                continue
            items.append(it)
        return list(pins.values()) + items

    def png(self, item, cache=True):
        """PNG bytes of an image item; the thread making thumbnails reads without caching."""
        if item.png is not None:
            return item.png
        if item.own:
            con = sqlite3.connect(STATE_DB, timeout=2)
            row = con.execute("SELECT png FROM history WHERE key=?", (item.key,)).fetchone()
        elif item.applet_id is not None and self.applet_path:
            con = sqlite3.connect(f"file:{self.applet_path}?mode=ro", uri=True, timeout=1)
            row = con.execute("SELECT content FROM ClipboardContents WHERE id=? AND mime='image/png'",
                              (item.applet_id,)).fetchone()
        else:
            return b""
        con.close()
        data = bytes(row[0]) if row else b""
        if cache:
            item.png = data
        return data

    def pin(self, item):
        if item.pinned:
            self.state.execute("DELETE FROM pins WHERE key=?", (item.key,))
        else:
            self.state.execute("INSERT OR REPLACE INTO pins VALUES(?,?,?,?,?,?)",
                               (item.key, item.kind, item.text,
                                self.png(item) if item.kind == "image" else None,
                                item.created, int(time.time() * 1000)))
        self.state.commit()
        item.pinned = not item.pinned

    def hide(self, item):
        self.state.execute("DELETE FROM pins WHERE key=?", (item.key,))
        self.state.execute("INSERT OR IGNORE INTO hidden VALUES(?)", (item.key,))
        self.state.commit()


ICONS = {"text": "text-x-generic-symbolic", "link": "insert-link-symbolic",
         "code": "utilities-terminal-symbolic", "image": "image-x-generic-symbolic",
         "color": "color-select-symbolic"}
KIND_NAME = {"text": "Text", "link": "Link", "code": "Code", "image": "Image", "color": "Color"}

# quiet syntax palette: the preview is the one place colour is allowed
SYNTAX = [("Comment", "#6c6f75"), ("Keyword", "#e2b36e"), ("Name.Builtin", "#86b8e0"),
          ("Name.Function", "#86b8e0"), ("Name.Class", "#86b8e0"), ("Name.Tag", "#e2b36e"),
          ("Name.Attribute", "#c6a5e8"), ("Literal.String", "#a8d4a0"),
          ("Literal.Number", "#e89a78"), ("Operator", "#b8b3a8"), ("Name.Decorator", "#c6a5e8")]

CSS = b"""
window.satchel, window.satchel.csd { background: transparent; box-shadow: none; }
.shell {
  background: #151517; border-radius: 12px;
  border: 1px solid rgba(255,255,255,0.08);
  color: #e8e6e1; font-family: "Fira Sans", sans-serif;
}
.top { padding: 16px 20px 12px 20px; }
.top image { color: rgba(232,230,225,0.45); }
.search {
  font-size: 20px; padding: 0; min-height: 28px;
  background: transparent; border: none; box-shadow: none; outline: none;
  color: #f3f1ec; caret-color: #f0b44c;
}
.search > text > placeholder { color: rgba(232,230,225,0.32); }
.count { font-family: "Fira Mono", monospace; font-size: 12px; color: rgba(232,230,225,0.38); }
.chips { padding: 0 16px 12px 16px; }
.chip {
  padding: 4px 12px; border-radius: 8px; font-size: 13px; font-weight: 500;
  background: transparent; color: rgba(232,230,225,0.5); border: none; box-shadow: none;
  min-height: 0; transition: background-color 120ms ease, color 120ms ease;
}
.chip:hover { background: rgba(255,255,255,0.05); color: rgba(232,230,225,0.8); }
.chip.on { background: rgba(255,255,255,0.08); color: #f3f1ec; }
.hair { background: rgba(255,255,255,0.07); min-height: 1px; min-width: 1px; }

list.items { background: transparent; padding: 4px 0 8px 0; }
list.items > row {
  min-height: 36px; padding: 0 12px; margin: 0 8px; border-radius: 8px;
  outline: none; transition: background-color 80ms ease;
}
list.items > row:hover { background: rgba(255,255,255,0.03); }
list.items > row:selected { background: rgba(255,255,255,0.075); }
list.items > row:selected .kind { color: #f0b44c; }
list.items > row:selected .line { color: #ffffff; }
.group { font-size: 12px; font-weight: 500; color: rgba(232,230,225,0.4); padding: 16px 20px 4px 20px; }
.group.first { padding-top: 8px; }
.kind { color: rgba(232,230,225,0.45); }
.line { font-size: 14px; color: rgba(232,230,225,0.86); }
.when { font-family: "Fira Mono", monospace; font-size: 11px; color: rgba(232,230,225,0.34); }
.pinmark { color: #f0b44c; }
.thumb { border-radius: 4px; }
.cap {
  font-family: "Fira Mono", monospace; font-size: 11px; min-width: 16px;
  padding: 1px 5px; border-radius: 5px;
  background: rgba(255,255,255,0.06); color: rgba(232,230,225,0.5);
  box-shadow: inset 0 -1px rgba(0,0,0,0.35);
}

.pane { padding: 20px 24px 16px 24px; }
.ptitle { font-size: 13px; font-weight: 500; color: rgba(232,230,225,0.55); }
.pmeta { font-family: "Fira Mono", monospace; font-size: 11px; color: rgba(232,230,225,0.36); }
textview.prev, textview.prev > text {
  background: transparent; color: #dedad2;
  font-family: "Fira Mono", monospace; font-size: 13px;
}
textview.prev.prose, textview.prev.prose > text { font-family: "Fira Sans", sans-serif; font-size: 14px; }
.linkcard { background: #1c1c1f; border-radius: 12px; padding: 20px; border: 1px solid rgba(255,255,255,0.06); }
.linkhost { font-size: 22px; font-weight: 500; color: #f3f1ec; }
.linkurl { font-family: "Fira Mono", monospace; font-size: 12px; color: rgba(232,230,225,0.55); }
.swatch { border-radius: 12px; min-height: 160px; border: 1px solid rgba(255,255,255,0.08); }
.big { font-family: "Fira Mono", monospace; font-size: 20px; color: #f3f1ec; }
.imgframe { background: #1c1c1f; border-radius: 12px; padding: 12px; }
.empty { color: rgba(232,230,225,0.4); font-size: 14px; }

.foot { padding: 10px 20px; font-size: 12px; color: rgba(232,230,225,0.42); }
.toast { color: #f0b44c; font-weight: 500; }
"""


def group_of(it):
    if it.pinned:
        return "Pinned"
    lt = time.localtime(it.created / 1000)
    now = time.localtime()
    day0 = time.mktime((now.tm_year, now.tm_mon, now.tm_mday, 0, 0, 0, 0, 0, -1))
    t = it.created / 1000
    if t >= day0:
        return "Today"
    if t >= day0 - 86400:
        return "Yesterday"
    if t >= day0 - 6 * 86400:
        return time.strftime("%A", lt)
    return "Earlier"


def keycap(text):
    return Gtk.Label(label=text, css_classes=["cap"], valign=Gtk.Align.CENTER)


class SatchelWindow(Gtk.ApplicationWindow):
    def __init__(self, app):
        super().__init__(application=app, title="Satchel")
        self.app, self.store = app, app.store
        self.items, self.rows, self.visible, self.filter, self.thumbs = [], [], [], "all", {}
        self.add_css_class("satchel")
        # an empty client-side titlebar tells COSMIC not to draw its own title bar
        self.set_titlebar(Gtk.Box(visible=False))
        self.set_default_size(960, 600)
        self.set_hide_on_close(True)

        shell = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["shell"])
        self.set_child(shell)

        top = Gtk.Box(spacing=12, css_classes=["top"])
        top.append(Gtk.Image(icon_name="edit-find-symbolic", pixel_size=18))
        self.search = Gtk.Entry(placeholder_text="Search", css_classes=["search"], hexpand=True)
        self.search.connect("changed", lambda *_: self.refilter())
        self.search.connect("activate", lambda *_: self.copy_selected())
        top.append(self.search)
        self.count = Gtk.Label(css_classes=["count"])
        top.append(self.count)
        shell.append(top)

        chips = Gtk.Box(spacing=4, css_classes=["chips"])
        self.chip_btns = {}
        for key, label in FILTERS:
            b = Gtk.Button(label=label, css_classes=["chip"], focusable=False)
            b.connect("clicked", lambda _b, k=key: self.set_filter(k))
            chips.append(b)
            self.chip_btns[key] = b
        shell.append(chips)
        shell.append(Gtk.Box(css_classes=["hair"]))

        body = Gtk.Box(vexpand=True)
        shell.append(body)
        self.listbox = Gtk.ListBox(css_classes=["items"], activate_on_single_click=False)
        self.listbox.set_selection_mode(Gtk.SelectionMode.BROWSE)
        self.listbox.set_filter_func(self.row_visible)
        self.listbox.set_header_func(self.row_header)
        self.listbox.connect("row-selected", lambda *_: self.show_preview())
        self.listbox.connect("row-activated", lambda *_: self.copy_selected())
        self.listscroll = Gtk.ScrolledWindow(child=self.listbox, width_request=400,
                                             hscrollbar_policy=Gtk.PolicyType.NEVER)
        body.append(self.listscroll)
        body.append(Gtk.Box(css_classes=["hair"]))
        body.append(self.build_pane())

        shell.append(Gtk.Box(css_classes=["hair"]))
        foot = Gtk.Box(css_classes=["foot"], spacing=6)
        for k, label in (("↵", "Copy"), ("⌃P", "Pin"), ("⌃O", "Open link"),
                         ("⌃⌫", "Remove"), ("Tab", "Filter"), ("Esc", "Close")):
            foot.append(keycap(k))
            foot.append(Gtk.Label(label=label, margin_end=12))
        self.toast = Gtk.Label(hexpand=True, xalign=1, css_classes=["toast"])
        foot.append(self.toast)
        shell.append(foot)

        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self.on_key)
        self.add_controller(keys)
        self.connect("notify::is-active", self.on_active)
        self.shown_at = 0
        self.set_filter("all", refilter=False)

    def build_pane(self):
        pane = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, hexpand=True, spacing=12,
                       css_classes=["pane"])
        head = Gtk.Box(spacing=8)
        self.p_icon = Gtk.Image(pixel_size=16, css_classes=["kind"])
        self.p_title = Gtk.Label(xalign=0, hexpand=True, css_classes=["ptitle"],
                                 ellipsize=Pango.EllipsizeMode.END)
        head.append(self.p_icon)
        head.append(self.p_title)
        pane.append(head)

        self.stack = Gtk.Stack(vexpand=True)
        self.textview = Gtk.TextView(editable=False, cursor_visible=False, focusable=False,
                                     css_classes=["prev"], pixels_below_lines=2)
        buf = self.textview.get_buffer()
        for name, color in SYNTAX:
            buf.create_tag(name, foreground=color)
        self.stack.add_named(Gtk.ScrolledWindow(child=self.textview), "text")

        img = Gtk.Box(css_classes=["imgframe"])
        self.picture = Gtk.Picture(content_fit=Gtk.ContentFit.CONTAIN, hexpand=True, vexpand=True)
        img.append(self.picture)
        self.stack.add_named(img, "image")

        link = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8, css_classes=["linkcard"],
                       valign=Gtk.Align.START)
        self.l_host = Gtk.Label(xalign=0, css_classes=["linkhost"], wrap=True)
        self.l_url = Gtk.Label(xalign=0, css_classes=["linkurl"], wrap=True,
                               wrap_mode=Pango.WrapMode.CHAR, selectable=False)
        link.append(self.l_host)
        link.append(self.l_url)
        self.stack.add_named(link, "link")

        color = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, valign=Gtk.Align.START)
        self.swatch = Gtk.Box(css_classes=["swatch"])
        self.swatch_css = Gtk.CssProvider()
        self.swatch.set_name("swatch")
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), self.swatch_css,
                                                  Gtk.STYLE_PROVIDER_PRIORITY_USER)
        self.c_hex = Gtk.Label(xalign=0, css_classes=["big"])
        self.c_rgb = Gtk.Label(xalign=0, css_classes=["pmeta"])
        for w in (self.swatch, self.c_hex, self.c_rgb):
            color.append(w)
        self.stack.add_named(color, "color")

        self.empty = Gtk.Label(css_classes=["empty"], wrap=True, justify=Gtk.Justification.CENTER)
        self.stack.add_named(self.empty, "empty")
        pane.append(self.stack)

        self.p_meta = Gtk.Label(xalign=0, css_classes=["pmeta"], ellipsize=Pango.EllipsizeMode.END)
        pane.append(self.p_meta)
        return pane

    # ---------- data ----------
    def reload(self):
        if not self.store.changed() and self.rows:
            return
        sel = self.selected()
        self.items = self.store.load()
        self.listbox.remove_all()
        self.rows = []
        for it in self.items:
            row = self.make_row(it)
            self.listbox.append(row)
            self.rows.append(row)
        self.refilter(keep=sel.key if sel else None)

    def make_row(self, it):
        row = Gtk.ListBoxRow()
        row.item = it
        row.thumb = None
        box = Gtk.Box(spacing=12)
        slot = Gtk.Box(width_request=20, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        if it.kind == "image":
            row.thumb = Gtk.Image(pixel_size=20, css_classes=["thumb"])
            row.thumb_loaded = False
            slot.append(row.thumb)
        else:
            slot.append(Gtk.Image(icon_name=ICONS[it.kind], pixel_size=16, css_classes=["kind"]))
        box.append(slot)
        if it.kind == "image":
            first = "Image" + (f" from {it.source}" if it.source else "")
        else:
            first = " ".join(it.text.split())[:200]
            if it.kind == "link":
                first = re.sub(r"^https?://(www\.)?", "", first)
        box.append(Gtk.Label(label=first, xalign=0, hexpand=True, css_classes=["line"],
                             ellipsize=Pango.EllipsizeMode.END, max_width_chars=30))
        if it.pinned:
            box.append(Gtk.Image(icon_name="view-pin-symbolic", pixel_size=12, css_classes=["pinmark"]))
        row.cap = keycap("")
        row.cap.set_visible(False)
        box.append(row.cap)
        box.append(Gtk.Label(label=ago(it.created), css_classes=["when"], width_chars=3, xalign=1))
        row.set_child(box)
        return row

    def texture(self, it):
        if it.key not in self.thumbs:
            try:
                self.thumbs[it.key] = Gdk.Texture.new_from_bytes(GLib.Bytes.new(self.store.png(it)))
            except GLib.Error:
                self.thumbs[it.key] = None
        return self.thumbs[it.key]

    def queue_thumbs(self, rows):
        todo = [r for r in rows if r.thumb is not None and not r.thumb_loaded]
        for r in todo:
            r.thumb_loaded = True
        if todo:
            threading.Thread(target=self._thumb_worker, args=(todo,), daemon=True).start()

    def _thumb_worker(self, rows):
        os.makedirs(THUMB_DIR, exist_ok=True)
        for r in rows:
            path = os.path.join(THUMB_DIR, r.item.key.split(":")[1] + ".png")
            try:
                if not os.path.exists(path):
                    loader = GdkPixbuf.PixbufLoader()
                    loader.write(self.store.png(r.item, cache=False))
                    loader.close()
                    pb = loader.get_pixbuf()
                    w, h = pb.get_width(), pb.get_height()
                    k = THUMB / min(w, h)
                    pb = pb.scale_simple(max(THUMB, int(w * k)), max(THUMB, int(h * k)),
                                         GdkPixbuf.InterpType.BILINEAR)
                    x, y = (pb.get_width() - THUMB) // 2, (pb.get_height() - THUMB) // 2
                    pb.new_subpixbuf(x, y, THUMB, THUMB).savev(path, "png", [], [])
                GLib.idle_add(self._set_thumb, r, path)
            except (GLib.Error, OSError):
                pass

    def _set_thumb(self, row, path):
        row.thumb.set_from_file(path)
        return False

    # ---------- filtering ----------
    def row_visible(self, row):
        it, f = row.item, self.filter
        if f == "pinned" and not it.pinned:
            return False
        if f == "text" and it.kind not in ("text", "color"):
            return False
        if f in ("link", "code", "image") and it.kind != f:
            return False
        return all(w in it.hay for w in self.search.get_text().lower().split())

    def row_header(self, row, before):
        g = group_of(row.item)
        if before is None or group_of(before.item) != g:
            row.set_header(Gtk.Label(label=g, xalign=0,
                                     css_classes=["group"] + (["first"] if before is None else [])))
        else:
            row.set_header(None)

    def set_filter(self, key, refilter=True):
        self.filter = key
        for k, b in self.chip_btns.items():
            (b.add_css_class if k == key else b.remove_css_class)("on")
        if refilter:
            self.refilter()

    def refilter(self, keep=None):
        self.listbox.invalidate_filter()
        self.listbox.invalidate_headers()
        visible = [r for r in self.rows if self.row_visible(r)]
        for r in self.rows:
            r.cap.set_visible(False)
        for i, r in enumerate(visible[:9]):
            r.cap.set_label(f"⌥{i + 1}")
            r.cap.set_visible(True)
        self.queue_thumbs(visible[:120])
        self.count.set_label(f"{len(visible)}")
        self.visible = visible
        target = next((r for r in visible if keep and r.item.key == keep), visible[0] if visible else None)
        if target:
            self.listbox.select_row(target)
            if target is not visible[0]:
                GLib.idle_add(self.scroll_to, target)
            else:
                self.listscroll.get_vadjustment().set_value(0)
        else:
            self.listbox.unselect_all()
        self.show_preview()

    def scroll_to(self, row):
        adj = self.listscroll.get_vadjustment()
        ok, rect = row.compute_bounds(self.listbox)
        if ok:
            y, h = rect.get_y(), rect.get_height()
            if y - 32 < adj.get_value():
                adj.set_value(max(0, y - 32))
            elif y + h > adj.get_value() + adj.get_page_size():
                adj.set_value(y + h - adj.get_page_size())
        return False

    def selected(self):
        r = self.listbox.get_selected_row()
        return r.item if r and r in self.visible else None

    def move(self, d):
        if not self.visible:
            return
        r = self.listbox.get_selected_row()
        i = self.visible.index(r) if r in self.visible else -1
        i = max(0, min(len(self.visible) - 1, i + d))
        self.listbox.select_row(self.visible[i])
        self.scroll_to(self.visible[i])

    # ---------- preview ----------
    def show_preview(self):
        it = self.selected()
        if not it:
            q = self.search.get_text().strip()
            self.empty.set_label(f"No matches for “{q}”" if q else "Nothing here yet")
            self.p_icon.set_from_icon_name(None)
            self.p_title.set_label("")
            self.p_meta.set_label("")
            self.stack.set_visible_child_name("empty")
            return
        self.p_icon.set_from_icon_name(ICONS[it.kind])
        title = KIND_NAME[it.kind] + (f" from {it.source}" if it.source else "")
        self.p_title.set_label(title + ("  ·  Pinned" if it.pinned else ""))
        meta = [time.strftime("Copied %a %d %b, %H:%M", time.localtime(it.created / 1000))]
        if it.kind == "image":
            tex = self.texture(it)
            self.picture.set_paintable(tex)
            if tex:
                meta.append(f"{tex.get_width()} × {tex.get_height()}")
            meta.append(f"{len(self.store.png(it)) / 1024:,.0f} KB")
            self.stack.set_visible_child_name("image")
        elif it.kind == "link":
            url = it.text.strip()
            host = re.sub(r"^https?://(www\.)?", "", url).split("/")[0]
            self.l_host.set_label(host)
            self.l_url.set_label(url[:600])
            self.stack.set_visible_child_name("link")
        elif it.kind == "color":
            hx = it.text.strip()
            self.swatch_css.load_from_data(f"#swatch {{ background: {hx}; }}".encode())
            h = hx.lstrip("#")
            h = "".join(c * 2 for c in h) if len(h) == 3 else h
            self.c_hex.set_label(hx.upper())
            self.c_rgb.set_label("rgb({}, {}, {})".format(*(int(h[i:i + 2], 16) for i in (0, 2, 4))))
            self.stack.set_visible_child_name("color")
        else:
            self.fill_text(it)
            lines = it.text.count("\n") + 1
            meta.append(f"{lines:,} line{'s' if lines > 1 else ''}")
            meta.append(f"{len(it.text):,} chars")
            self.stack.set_visible_child_name("text")
        self.p_meta.set_label("   ·   ".join(meta))

    def fill_text(self, it):
        buf = self.textview.get_buffer()
        text = it.text if len(it.text) <= MAX_PREVIEW else it.text[:MAX_PREVIEW] + "\n\n…"
        code = it.kind == "code"
        (self.textview.remove_css_class if code else self.textview.add_css_class)("prose")
        self.textview.set_wrap_mode(Gtk.WrapMode.NONE if code else Gtk.WrapMode.WORD_CHAR)
        buf.set_text("")
        if not code or not highlight(buf, text):
            buf.set_text(text)

    # ---------- actions ----------
    def copy_item(self, it):
        if not it:
            return
        if it.kind == "image":
            self.app.set_clipboard(self.store.png(it), "image/png")
        else:
            self.app.set_clipboard(it.text.encode(), "text")
        self.close_popup()

    def copy_selected(self):
        self.copy_item(self.selected())

    def open_link(self):
        it = self.selected()
        if it and it.kind == "link":
            subprocess.Popen(["xdg-open", it.text.strip()], start_new_session=True)
            self.close_popup()

    def toggle_pin(self):
        it = self.selected()
        if not it:
            return
        self.store.pin(it)
        self.flash("Pinned" if it.pinned else "Unpinned")
        self.store.stamp = None
        self.reload()

    def remove(self):
        it = self.selected()
        if not it:
            return
        r = self.listbox.get_selected_row()
        i = self.visible.index(r)
        self.store.hide(it)
        self.listbox.remove(r)
        self.rows.remove(r)
        self.items.remove(it)
        rest = [v for v in self.visible if v is not r]
        nxt = rest[min(i, len(rest) - 1)] if rest else None
        self.refilter(keep=nxt.item.key if nxt else None)
        self.flash("Removed")

    def flash(self, msg):
        self.toast.set_label(msg)
        GLib.timeout_add(1400, lambda: self.toast.set_label("") or False)

    def on_key(self, _c, keyval, _code, state):
        ctrl = state & Gdk.ModifierType.CONTROL_MASK
        alt = state & Gdk.ModifierType.ALT_MASK
        name = Gdk.keyval_name(keyval) or ""
        low = name.lower()
        if name == "Escape":
            if self.search.get_text():
                self.search.set_text("")
            else:
                self.close_popup()
            return True
        if name in ("Down", "Up") or (ctrl and low in ("n", "j", "k")):
            self.move(1 if name == "Down" or low in ("n", "j") else -1)
            return True
        if name in ("Page_Down", "Page_Up"):
            self.move(8 if name == "Page_Down" else -8)
            return True
        if name in ("Tab", "ISO_Left_Tab"):
            keys = [k for k, _ in FILTERS]
            d = -1 if name == "ISO_Left_Tab" or state & Gdk.ModifierType.SHIFT_MASK else 1
            self.set_filter(keys[(keys.index(self.filter) + d) % len(keys)])
            return True
        if ctrl and low == "p":
            self.toggle_pin(); return True
        if ctrl and low == "o":
            self.open_link(); return True
        if ctrl and name in ("BackSpace", "Delete"):
            self.remove(); return True
        if alt and name.isdigit() and name != "0":
            i = int(name) - 1
            if i < len(self.visible):
                self.copy_item(self.visible[i].item)
            return True
        return False

    # ---------- show / hide ----------
    def open_popup(self, token=None):
        self.app.capture_now()
        self.reload()
        self.search.set_text("")
        self.set_filter("all")
        if token:
            self.set_startup_id(token)
        self.shown_at = time.monotonic()
        self.present()
        self.search.grab_focus()
        GLib.timeout_add(60, self._top)

    def _top(self):
        self.listscroll.get_vadjustment().set_value(0)
        return False

    def close_popup(self):
        self.set_visible(False)

    def on_active(self, *_):
        if not self.is_active() and self.get_visible() and time.monotonic() - self.shown_at > 0.4:
            self.close_popup()


def highlight(buf, text):
    try:
        from pygments.lexers import guess_lexer
        from pygments.token import string_to_tokentype
        lexer = guess_lexer(text[:4000])
        if lexer.name == "Text only":
            return False
    except Exception:
        return False
    kinds = [(string_to_tokentype(n), n) for n, _ in SYNTAX]
    end = buf.get_end_iter()
    for ttype, value in lexer.get_tokens(text):
        tag = next((n for t, n in kinds if ttype in t), None)
        if tag:
            buf.insert_with_tags_by_name(end, value, tag)
        else:
            buf.insert(end, value)
    return True


class SatchelApp(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID, flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE)
        self.win = None

    def do_startup(self):
        Gtk.Application.do_startup(self)
        Gtk.Settings.get_default().set_property("gtk-application-prefer-dark-theme", True)
        css = Gtk.CssProvider()
        css.load_from_data(CSS)
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css,
                                                  Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
        self.store = Store()
        self.hold()  # stay resident so Super+V opens instantly
        self.watchers = []

    # ---------- clipboard backends ----------
    # wayland: wl-paste --watch (needs the data-control protocol: COSMIC, KDE Plasma,
    #          Hyprland, Sway, river, labwc, ...); copies go out through wl-copy
    # x11:     GTK watches the clipboard itself and serves copies
    # focus:   the desktop blocks watching (GNOME on Wayland): Satchel saves what is on
    #          the clipboard each time the popup opens, so nothing you paste is lost
    def backend_name(self):
        display = type(Gdk.Display.get_default()).__name__
        if "X11" in display:
            return "x11"
        return "wayland" if GLib.find_program_in_path("wl-paste") else "focus"

    def start_recorder(self):
        self.recording = True
        self.backend = self.backend_name()
        if self.backend == "x11":
            self.clipboard = Gdk.Display.get_default().get_clipboard()
            self.clipboard.connect("changed", lambda *_: self.capture_now(force=True))
            return
        if self.backend == "wayland":
            self.start_wl_watch()
            GLib.timeout_add(1500, self.check_wl_watch)

    def check_wl_watch(self):
        if self.watchers and all(p.poll() is not None for p in self.watchers):
            self.backend = "focus"
            print("satchel: this desktop does not let apps watch the clipboard; "
                  "Satchel will save what you copy each time you open it", file=sys.stderr)
        return False

    def capture_now(self, force=False):
        """Save what is on the clipboard now (x11 on change, focus mode on open)."""
        if not getattr(self, "recording", False) or (self.backend == "wayland" and not force):
            return
        cb = Gdk.Display.get_default().get_clipboard()
        formats = cb.get_formats()
        if formats.contain_mime_type("x-kde-passwordManagerHint") or cb.is_local():
            return
        if formats.contain_mime_type("image/png") or formats.contain_gtype(Gdk.Texture):
            cb.read_texture_async(None, self._got_texture)
        elif formats.contain_gtype(GObject.TYPE_STRING) or formats.contain_mime_type("text/plain"):
            cb.read_text_async(None, self._got_text)

    def _got_text(self, cb, res):
        try:
            text = cb.read_text_finish(res)
        except GLib.Error:
            return
        if text and self.store.add(text=text) and self.win and self.win.get_visible():
            self.win.reload()

    def _got_texture(self, cb, res):
        try:
            tex = cb.read_texture_finish(res)
        except GLib.Error:
            return
        if tex and self.store.add(png=tex.save_to_png_bytes().get_data()) and self.win \
                and self.win.get_visible():
            self.win.reload()

    def set_clipboard(self, data, kind):
        if self.backend_name() == "wayland" and GLib.find_program_in_path("wl-copy"):
            args = ["wl-copy", "--type", "image/png"] if kind == "image/png" else ["wl-copy"]
            p = subprocess.Popen(args, stdin=subprocess.PIPE, start_new_session=True)
            p.stdin.write(data)
            p.stdin.close()
            return
        # Satchel stays running, so GTK can keep serving the clipboard itself
        b = GLib.Bytes.new(data)
        if kind == "image/png":
            provider = Gdk.ContentProvider.new_for_bytes("image/png", b)
        else:
            provider = Gdk.ContentProvider.new_union([
                Gdk.ContentProvider.new_for_bytes("text/plain;charset=utf-8", b),
                Gdk.ContentProvider.new_for_bytes("text/plain", b)])
        Gdk.Display.get_default().get_clipboard().set_content(provider)

    def start_wl_watch(self):
        """Watch the clipboard with wl-paste; each copy lands as a file in INBOX."""
        os.makedirs(INBOX, exist_ok=True)
        for f in os.listdir(INBOX):
            self.ingest(os.path.join(INBOX, f))
        self.monitor = Gio.File.new_for_path(INBOX).monitor_directory(Gio.FileMonitorFlags.NONE, None)
        self.monitor.connect("changed", self.on_inbox)
        # skip anything a password manager marks as secret
        guard = ('case "$(wl-paste --list-types 2>/dev/null)" in '
                 '*x-kde-passwordManagerHint*) cat >/dev/null; exit 0;; esac; ')
        for typ, ext in (("text", "txt"), ("image/png", "png")):
            cmd = guard + f'f="{INBOX}/$(date +%s%N)"; cat > "$f.part" && mv "$f.part" "$f.{ext}"'
            try:
                self.watchers.append(subprocess.Popen(
                    ["wl-paste", "--type", typ, "--watch", "sh", "-c", cmd],
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))
            except FileNotFoundError:
                print("satchel: wl-paste not found, install wl-clipboard to record copies", file=sys.stderr)
                return

    def on_inbox(self, _m, f, _o, event):
        if event in (Gio.FileMonitorEvent.CREATED, Gio.FileMonitorEvent.MOVED_IN,
                     Gio.FileMonitorEvent.RENAMED, Gio.FileMonitorEvent.CHANGES_DONE_HINT):
            for name in os.listdir(INBOX):
                self.ingest(os.path.join(INBOX, name))

    def ingest(self, path):
        if path.endswith(".part") or not os.path.exists(path):
            return
        try:
            with open(path, "rb") as fh:
                data = fh.read()
            os.remove(path)
        except OSError:
            return
        if path.endswith(".png"):
            added = self.store.add(png=data)
        else:
            added = self.store.add(text=data.decode("utf-8", "replace"))
        if added and self.win and self.win.get_visible():
            self.win.reload()

    def do_shutdown(self):
        for p in self.watchers:
            p.terminate()
        Gtk.Application.do_shutdown(self)

    def do_command_line(self, cl):
        args = cl.get_arguments()[1:]
        if "--quit" in args:
            self.quit()
            return 0
        if self.win is None:
            if "--no-record" not in args and os.environ.get("SATCHEL_RECORD", "1") != "0":
                self.start_recorder()
            self.win = SatchelWindow(self)
            self.win.reload()
        if "--hidden" in args:
            return 0
        pd = cl.get_platform_data()
        token = (pd.unpack() if pd else {}).get("activation-token")
        if self.win.get_visible() and "--show" not in args:
            self.win.close_popup()
        else:
            self.win.open_popup(token)
            for a in args:  # e.g. `satchel --filter=code` opens on one filter
                if a.startswith("--filter="):
                    self.win.set_filter(a.split("=", 1)[1])
        return 0


if __name__ == "__main__":
    sys.exit(SatchelApp().run(sys.argv))

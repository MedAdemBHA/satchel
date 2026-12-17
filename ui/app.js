// Satchel window: list, search, filters, preview and keys.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const MAX_ROWS = 400; // rows drawn at once; search narrows the rest
const FILTERS = [["all", "All"], ["pinned", "Pinned"], ["text", "Text"], ["link", "Links"], ["code", "Code"], ["image", "Images"]];
const NAMES = { text: "Text", link: "Link", code: "Code", image: "Image", color: "Color" };
const svg = (d) => `<svg class="i" viewBox="0 0 24 24">${d}</svg>`;
const ICONS = {
  text: svg('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M9 13h6M9 17h4"/>'),
  link: svg('<path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7"/><path d="M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"/>'),
  code: svg('<path d="m8 9-4 3 4 3M16 9l4 3-4 3M13.5 6l-3 12"/>'),
  image: svg('<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-4.5-4.5L5 21"/>'),
  color: svg('<circle cx="12" cy="12" r="9"/><path d="M12 3v18M3 12h9"/>'),
  pin: '<svg class="i pin" viewBox="0 0 24 24"><path d="M12 17v5M9 10.8V5h6v5.8l2 3.2H7z"/></svg>',
};

const mac = navigator.userAgent.includes("Mac");
let settings = null;      // loaded from the backend at start
let pasteHelper = null;   // what can paste on this system, null when nothing can
let wayland = false;
const MOD = mac ? "⌘" : "Ctrl+";
const ALT = mac ? "⌥" : "Alt+";

const $ = (id) => document.getElementById(id);
const search = $("search"), list = $("list"), pbody = $("pbody");
let entries = [], visible = [], filter = "all", sel = 0, toastTimer;

function ago(ms) {
  const s = Math.max(0, (Date.now() - ms) / 1000);
  if (s >= 86400) return `${Math.floor(s / 86400)}d`;
  if (s >= 3600) return `${Math.floor(s / 3600)}h`;
  if (s >= 60) return `${Math.floor(s / 60)}m`;
  return "now";
}

function groupOf(e) {
  if (e.pinned) return "Pinned";
  const d0 = new Date(); d0.setHours(0, 0, 0, 0);
  const t = e.created;
  if (t >= d0) return "Today";
  if (t >= d0 - 864e5) return "Yesterday";
  if (t >= d0 - 6 * 864e5) return new Date(t).toLocaleDateString(undefined, { weekday: "long" });
  return "Earlier";
}

const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
const host = (u) => u.replace(/^https?:\/\/(www\.)?/, "").split("/")[0];

function matches(e, words) {
  if (filter === "pinned" && !e.pinned) return false;
  if (filter === "text" && e.kind !== "text" && e.kind !== "color") return false;
  if (["link", "code", "image"].includes(filter) && e.kind !== filter) return false;
  if (!words.length) return true;
  const hay = e._hay || (e._hay = (e.text + " " + e.source).toLowerCase());
  return words.every((w) => hay.includes(w));
}

function render(keepKey) {
  const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
  visible = entries.filter((e) => matches(e, words));
  $("count").textContent = visible.length;
  const shown = visible.slice(0, MAX_ROWS);
  const frag = document.createDocumentFragment();
  let last = null;
  shown.forEach((e, i) => {
    const g = groupOf(e);
    if (g !== last) {
      const h = document.createElement("li");
      h.className = "group"; h.textContent = g;
      frag.append(h); last = g;
    }
    const li = document.createElement("li");
    li.className = "row"; li.dataset.i = i;
    const label = e.kind === "image" ? `Image${e.source ? " from " + e.source : ""}`
      : e.kind === "link" ? e.text.trim().replace(/^https?:\/\/(www\.)?/, "")
      : e.text.replace(/\s+/g, " ").trim().slice(0, 200);
    const lead = e.kind === "image" ? `<img class="thumb" data-key="${e.key}" alt="">` : `<span class="kind">${ICONS[e.kind]}</span>`;
    li.innerHTML = `${lead}<span class="line">${esc(label)}</span>${e.pinned ? ICONS.pin : ""}` +
      (i < 9 ? `<span class="cap">${ALT}${i + 1}</span>` : "") + `<span class="when">${ago(e.created)}</span>` +
      `<button class="x" title="Delete">${svg('<path d="M6 6l12 12M18 6 6 18"/>')}</button>`;
    li.querySelector(".x").onclick = (ev) => { ev.stopPropagation(); select(i, false); remove(); };
    li.onmousemove = () => { if (sel !== i) select(i, false); };
    li.onclick = () => select(i, false);
    li.ondblclick = () => copy(i);
    frag.append(li);
  });
  list.replaceChildren(frag);
  list.querySelectorAll("img.thumb").forEach((img) => thumbs.observe(img));
  const k = keepKey ? visible.findIndex((e) => e.key === keepKey) : -1;
  select(k >= 0 ? k : 0, true);
}

const thumbs = new IntersectionObserver((items) => {
  for (const it of items) {
    if (!it.isIntersecting) continue;
    thumbs.unobserve(it.target);
    invoke("thumbnail", { key: it.target.dataset.key }).then((url) => (it.target.src = url)).catch(() => {});
  }
}, { root: list });

function select(i, scroll) {
  if (!visible.length) { sel = 0; preview(null); return; }
  sel = Math.max(0, Math.min(Math.min(visible.length, MAX_ROWS) - 1, i));
  list.querySelectorAll(".row.sel").forEach((r) => r.classList.remove("sel"));
  const row = list.querySelector(`.row[data-i="${sel}"]`);
  if (row) {
    row.classList.add("sel");
    if (scroll) {
      if (sel === 0) list.scrollTop = 0;
      else row.scrollIntoView({ block: "nearest" });
    }
  }
  preview(visible[sel]);
}

let previewToken = 0;
function preview(e) {
  const token = ++previewToken;
  if (!e) {
    const q = search.value.trim();
    $("picon").innerHTML = ""; $("ptitle").textContent = ""; $("pmeta").textContent = "";
    $("a-pin").style.display = $("a-del").style.display = "none";
    pbody.innerHTML = `<div class="empty">${q ? `No matches for “${esc(q)}”` : "Nothing here yet"}</div>`;
    return;
  }
  $("picon").innerHTML = ICONS[e.kind];
  $("a-pin").textContent = e.pinned ? "Unpin" : "Pin";
  $("a-pin").style.display = $("a-del").style.display = "";
  $("ptitle").textContent = NAMES[e.kind] + (e.source ? ` from ${e.source}` : "") + (e.pinned ? "  ·  Pinned" : "");
  const when = new Date(e.created).toLocaleString(undefined, { weekday: "short", day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
  const meta = [`Copied ${when}`];
  if (e.kind === "image") {
    pbody.innerHTML = `<div class="imgframe"></div>`;
    invoke("image", { key: e.key }).then((img) => {
      if (token !== previewToken) return;
      pbody.firstChild.innerHTML = `<img src="${img.url}" alt="">`;
      $("pmeta").textContent = [...meta, `${img.width} × ${img.height}`, `${Math.round(img.bytes / 1024).toLocaleString()} KB`].join("   ·   ");
    });
  } else if (e.kind === "link") {
    const u = e.text.trim();
    pbody.innerHTML = `<div class="linkcard"><div class="linkhost">${esc(host(u))}</div><div class="linkurl">${esc(u.slice(0, 600))}</div></div>`;
  } else if (e.kind === "color") {
    const hx = e.text.trim();
    let h = hx.slice(1); if (h.length === 3) h = [...h].map((c) => c + c).join("");
    const rgb = [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)).join(", ");
    pbody.innerHTML = `<div class="swatch" style="background:${esc(hx)}"></div><div class="big">${esc(hx.toUpperCase())}</div><div class="pmeta">rgb(${rgb})</div>`;
  } else if (e.kind === "code") {
    const pre = document.createElement("pre");
    pre.className = "code";
    const src = e.text.slice(0, 30000);
    try { pre.innerHTML = window.hljs ? hljs.highlightAuto(src).value : esc(src); } catch { pre.textContent = src; }
    pbody.replaceChildren(pre);
  } else {
    const d = document.createElement("div");
    d.className = "prose"; d.textContent = e.text.slice(0, 30000);
    pbody.replaceChildren(d);
  }
  if (e.kind !== "image") {
    if (e.lines) meta.push(`${e.lines.toLocaleString()} line${e.lines > 1 ? "s" : ""}`);
    if (e.chars) meta.push(`${e.chars.toLocaleString()} chars`);
    $("pmeta").textContent = meta.join("   ·   ");
  }
}

function setFilter(f) {
  filter = f;
  document.querySelectorAll(".chip").forEach((c) => c.classList.toggle("on", c.dataset.f === f));
  render();
}

function toast(msg) {
  $("toast").textContent = msg;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => ($("toast").textContent = ""), 1400);
}

async function reload(keepKey) {
  entries = await invoke("list");
  render(keepKey);
}

const current = () => visible[sel];
// paste: true pastes into the previous app when the setting is on and the system allows it
const copy = (i = sel, paste = true) => visible[i] && invoke("copy", { key: visible[i].key, paste });
const willPaste = () => settings && settings.pasteOnEnter && pasteHelper;

async function pin() {
  const e = current(); if (!e) return;
  const on = await invoke("pin", { key: e.key });
  toast(on ? "Pinned" : "Unpinned");
  reload(e.key);
}

async function remove() {
  const e = current(); if (!e) return;
  await invoke("remove", { key: e.key });
  const next = visible[sel + 1] || visible[sel - 1];
  entries = entries.filter((x) => x.key !== e.key);
  render(next && next.key);
  toast("Removed");
}

document.addEventListener("keydown", (ev) => {
  const mod = mac ? ev.metaKey : ev.ctrlKey;
  const k = ev.key;
  let handled = true;
  if (mod && k === ",") { openSettings(!settingsOpen()); ev.preventDefault(); return; }
  if (settingsOpen()) { if (k === "Escape") { openSettings(false); ev.preventDefault(); } return; }
  if (k === "Escape") { if (search.value) { search.value = ""; render(); } else invoke("close"); }
  else if (k === "ArrowDown" || (ev.ctrlKey && (k === "n" || k === "j"))) select(sel + 1, true);
  else if (k === "ArrowUp" || (ev.ctrlKey && k === "k")) select(sel - 1, true);
  else if (k === "PageDown") select(sel + 8, true);
  else if (k === "PageUp") select(sel - 8, true);
  else if (k === "Enter") copy(sel, !ev.shiftKey);
  else if (k === "Tab") {
    const keys = FILTERS.map((f) => f[0]);
    setFilter(keys[(keys.indexOf(filter) + (ev.shiftKey ? -1 : 1) + keys.length) % keys.length]);
  }
  else if (mod && k.toLowerCase() === "p") pin();
  else if (mod && k.toLowerCase() === "o") { const e = current(); if (e && e.kind === "link") invoke("open_link", { url: e.text.trim() }); }
  else if (mod && (k === "Backspace" || k === "Delete")) remove();
  else if (ev.altKey && /^Digit[1-9]$/.test(ev.code)) copy(Number(ev.code.slice(5)) - 1);
  else handled = false;
  if (handled) ev.preventDefault();
});

search.addEventListener("input", () => render());

// chips and footer
$("chips").innerHTML = FILTERS.map(([f, l]) => `<button class="chip" data-f="${f}">${l}</button>`).join("");
$("chips").onclick = (ev) => ev.target.dataset.f && setFilter(ev.target.dataset.f);
const keys = () => [["↵", willPaste() ? "Paste" : "Copy"], [`${MOD}P`, "Pin"], [`${MOD}O`, "Open link"], [`${MOD}⌫`, "Remove"], ["Tab", "Filter"], ["Esc", "Close"]];
const drawKeys = () => { $("keys").innerHTML = keys().map(([k, l]) => `<span class="cap">${k}</span><span class="l">${l}</span>`).join(""); };
$("foot").innerHTML = `<span id="keys" class="keys"></span>` +
  `<span id="toast"></span><button class="gear" id="gear" title="Settings (${MOD},)">` +
  svg('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>') +
  `</button>`;
$("gear").onclick = () => openSettings(true);
drawKeys();

// ---------- settings ----------
const THEMES = [
  ["ember", "Ember", "#151517", "#e8e6e1", "#f0b44c"],
  ["paper", "Paper", "#f6f4ef", "#24221e", "#c2561a"],
  ["tide", "Tide", "#0f151b", "#dbe6ee", "#5ec4b6"],
];
const ACCENTS = ["", "#f0b44c", "#e07a5f", "#e5689a", "#c8a6f0", "#8fb8f0", "#5ec4b6", "#9fd08c"];
const KEEPS = [[500, "500"], [2000, "2,000"], [10000, "10,000"]];
const UNLOADS = [[5, "After 5 minutes"], [60, "After 1 hour"], [0, "Never"]];
const DAYS = [[0, "Forever"], [90, "90 days"], [30, "30 days"], [7, "7 days"], [1, "1 day"]];

function applyTheme() {
  document.documentElement.dataset.theme = settings.theme;
  document.documentElement.style.removeProperty("--accent");
  if (settings.accent) document.documentElement.style.setProperty("--accent", settings.accent);
}

function drawSettings() {
  $("s-theme").innerHTML = THEMES.map(([id, name, bg, fg, ac]) =>
    `<button class="theme${settings.theme === id ? " on" : ""}" data-v="${id}">` +
    `<div class="mini" style="background:${bg}"><i class="s" style="background:${fg};opacity:.5"></i>` +
    `<i class="a" style="background:${settings.accent || ac}"></i><i class="b" style="background:${fg};opacity:.25"></i></div>${name}</button>`).join("");
  $("s-accent").innerHTML = ACCENTS.map((c) =>
    `<button class="dot${c ? "" : " auto"}${settings.accent === c ? " on" : ""}" data-v="${c}" title="${c || "Theme color"}" style="${c ? `background:${c}` : ""}"></button>`).join("");
  $("s-keep").innerHTML = KEEPS.map(([v, l]) => `<button class="${settings.keep === v ? "on" : ""}" data-v="${v}">${l}</button>`).join("");
  $("s-days").innerHTML = DAYS.map(([v, l]) => `<button class="${settings.keepDays === v ? "on" : ""}" data-v="${v}">${l}</button>`).join("");
  $("s-unload").innerHTML = UNLOADS.map(([v, l]) => `<button class="${settings.unloadMinutes === v ? "on" : ""}" data-v="${v}">${l}</button>`).join("");
  $("s-images").classList.toggle("on", settings.saveImages);
  $("s-login").classList.toggle("on", settings.startAtLogin);
  $("s-paste").classList.toggle("on", settings.pasteOnEnter);
  $("s-paste-hint").textContent = !pasteHelper
    ? (plat.xwayland ? "On Cinnamon Wayland, install and start ydotool to paste. Until then Enter only copies"
       : wayland ? "Install wtype or ydotool to paste on Wayland. Until then Enter only copies"
               : "Install xdotool to paste automatically. Until then Enter only copies")
    : mac ? "Shift+Enter only copies. macOS asks once for Accessibility access"
    : "Shift+Enter only copies";
  drawKeys();
}

async function saveSettings(patch) {
  Object.assign(settings, patch);
  applyTheme(); drawSettings();
  await invoke("set_settings", { settings });
  reload(current() && current().key);
}

function openSettings(on) {
  $("settings").classList.toggle("open", on);
  if (recording) stopRecording(null);
  if (on) {
    drawSettings(); drawShortcut();
    $("s-clear").classList.remove("armed"); $("s-clear").textContent = "Clear history";
    $("s-reset").classList.remove("armed"); $("s-reset").textContent = "Reset everything";
  }
  else search.focus();
}
const settingsOpen = () => $("settings").classList.contains("open");

$("s-theme").onclick = (e) => { const b = e.target.closest("[data-v]"); if (b) saveSettings({ theme: b.dataset.v }); };
$("s-accent").onclick = (e) => { const b = e.target.closest("[data-v]"); if (b) saveSettings({ accent: b.dataset.v }); };
$("s-keep").onclick = (e) => { const b = e.target.closest("[data-v]"); if (b) saveSettings({ keep: Number(b.dataset.v) }); };
$("s-days").onclick = (e) => { const b = e.target.closest("[data-v]"); if (b) saveSettings({ keepDays: Number(b.dataset.v) }); };
$("s-unload").onclick = (e) => { const b = e.target.closest("[data-v]"); if (b) saveSettings({ unloadMinutes: Number(b.dataset.v) }); };
$("s-images").onclick = () => saveSettings({ saveImages: !settings.saveImages });
$("s-login").onclick = () => saveSettings({ startAtLogin: !settings.startAtLogin });
$("s-paste").onclick = () => saveSettings({ pasteOnEnter: !settings.pasteOnEnter });
$("s-clear").onclick = async () => {
  const b = $("s-clear");
  if (!b.classList.contains("armed")) { b.classList.add("armed"); b.textContent = "Click again to clear everything but pins"; return; }
  await invoke("clear_history");
  b.classList.remove("armed"); b.textContent = "History cleared";
  reload();
};

$("a-pin").onclick = () => pin();
$("a-del").onclick = () => remove();
$("s-reset").onclick = async () => {
  const b = $("s-reset");
  if (!b.classList.contains("armed")) { b.classList.add("armed"); b.textContent = "Click again to delete everything"; return; }
  await invoke("reset_all");
  settings = await invoke("get_settings");
  plat = await invoke("platform");
  applyTheme(); drawSettings(); drawShortcut();
  b.classList.remove("armed"); b.textContent = "Everything was reset";
  reload();
};

invoke("get_settings").then((s) => { settings = s; applyTheme(); drawKeys(); });
// shortcut: shown as keycaps, recorded by pressing the new keys
let plat = {};
const DESKTOPS = { cosmic: "COSMIC", gnome: "GNOME", cinnamon: "Cinnamon" };
const prettyKeys = (k) => k.split("+").map((x) =>
  x === "Cmd" || x === "Super" && mac ? "⌘" : x === "Super" ? (plat.os === "windows" ? "Win" : "Super") : x === "Alt" && mac ? "⌥" : x);
let recording = false;
function drawShortcut(msg, err) {
  const b = $("s-key"), hint = $("s-shortcut");
  hint.classList.toggle("err", !!err);
  $("s-key-reset").style.display = (plat.shortcut || plat.via) && plat.shortcut !== plat.defaultShortcut && !recording ? "" : "none";
  if (!plat.shortcut && !plat.via) {
    b.classList.add("off"); b.innerHTML = "<span>Set in your desktop</span>";
    hint.textContent = "On Wayland, add a shortcut that runs the satchel command in your desktop's keyboard settings";
    return;
  }
  b.classList.remove("off"); b.classList.toggle("rec", recording);
  b.innerHTML = recording ? "Press the new keys…"
    : plat.shortcut ? prettyKeys(plat.shortcut).map((k) => `<span class="cap">${k}</span>`).join("") : "Not set";
  const where = plat.via ? ` Saved in ${DESKTOPS[plat.via]}'s keyboard settings` : "";
  hint.textContent = msg || (recording ? "Hold a modifier and press a key. Esc cancels"
    : plat.shortcut ? "Click to change the keys that open Satchel." + where : "Click to choose the keys that open Satchel");
}
// KeyboardEvent → "Ctrl+Shift+V"; null while only modifiers are down
function comboOf(ev) {
  const c = ev.code;
  if (/^(Shift|Control|Alt|Meta|OS)/.test(c) || !c) return null;
  const key = c.startsWith("Key") ? c.slice(3) : c.startsWith("Digit") ? c.slice(5) : c.replace(/^Arrow/, "");
  const mods = [ev.ctrlKey && "Ctrl", ev.altKey && "Alt", ev.shiftKey && "Shift", ev.metaKey && (mac ? "Cmd" : "Super")].filter(Boolean);
  return { keys: [...mods, key].join("+"), mods: mods.length, fkey: /^F\d+$/.test(key) };
}
async function stopRecording(keys) {
  recording = false;
  if (!keys) { await invoke("pause_shortcut", { paused: false }); drawShortcut(); return; }
  try {
    plat.shortcut = await invoke("set_shortcut", { keys });
    const where = plat.via ? ` (saved in ${DESKTOPS[plat.via]}'s keyboard settings)` : "";
    drawShortcut(`Saved. Press ${prettyKeys(plat.shortcut).join("+")} to open Satchel${where}`);
  }
  catch (e) { drawShortcut(String(e), true); }
  drawKeys();
}
$("s-key").onclick = () => {
  if ((!plat.shortcut && !plat.via) || recording) return;
  recording = true; invoke("pause_shortcut", { paused: true }); drawShortcut();
};
$("s-key-reset").onclick = () => stopRecording(plat.defaultShortcut);
document.addEventListener("keydown", (ev) => {
  if (!recording) return;
  ev.preventDefault(); ev.stopImmediatePropagation();
  if (ev.key === "Escape" && !ev.ctrlKey && !ev.altKey && !ev.metaKey && !ev.shiftKey) return stopRecording(null);
  const c = comboOf(ev);
  if (!c) return;
  if (!c.mods && !c.fkey) return drawShortcut("Add Ctrl, Alt, Shift or " + (mac ? "Cmd" : "Super") + " so normal typing still works", true);
  stopRecording(c.keys);
}, true);

invoke("platform").then((p) => {
  plat = p; pasteHelper = p.paste; wayland = p.wayland; drawKeys(); drawShortcut();
});

listen("opened", () => { openSettings(false); search.value = ""; filter = "all"; setFilter("all"); search.focus(); reload(); });
listen("history-changed", () => reload(current() && current().key));
document.querySelectorAll(".chip")[0].classList.add("on");
// the window is built on demand: draw the list first, then let the backend show it
Promise.resolve(reload()).finally(() => { search.focus(); invoke("ready"); });

#!/usr/bin/env python3
"""Fill a throwaway Satchel history with made-up entries, for screenshots.

    python3 tools/demo.py /tmp/satchel-demo
    SATCHEL_HOME=/tmp/satchel-demo SATCHEL_APPLET=0 SATCHEL_RECORD=0 python3 satchel.py --show
"""
import os, sys, time, sqlite3, hashlib, subprocess, importlib.util

home = sys.argv[1] if len(sys.argv) > 1 else "/tmp/satchel-demo"
os.makedirs(home, exist_ok=True)
os.environ["SATCHEL_HOME"] = home
spec = importlib.util.spec_from_file_location("satchel", os.path.join(os.path.dirname(__file__), "..", "satchel.py"))
clip = importlib.util.module_from_spec(spec)
spec.loader.exec_module(clip)

now = int(time.time() * 1000)
MIN, HOUR, DAY = 60_000, 3_600_000, 86_400_000

texts = [
    (2 * MIN, """async function fetchInvoices(customerId) {
  const res = await fetch(`/api/customers/${customerId}/invoices`);
  if (!res.ok) throw new Error(`Request failed: ${res.status}`);
  const { data } = await res.json();
  return data.filter((inv) => inv.status !== "void");
}"""),
    (6 * MIN, "https://github.com/pop-os/cosmic-epoch"),
    (11 * MIN, "#F0B44C"),
    (18 * MIN, "Thanks for the quick review. I pushed the fix for the date parsing bug and added a test for leap years."),
    (34 * MIN, "git rebase -i HEAD~3"),
    (52 * MIN, "https://docs.python.org/3/library/sqlite3.html"),
    (2 * HOUR, """SELECT customer_id, SUM(amount) AS total
FROM payments
WHERE paid_at >= date('now', '-30 days')
GROUP BY customer_id
ORDER BY total DESC
LIMIT 10;"""),
    (3 * HOUR, "Meeting moved to Thursday 14:00, same room."),
    (5 * HOUR, "docker compose up -d --build"),
    (DAY + 2 * HOUR, "https://wayland.app/protocols/ext-data-control-v1"),
    (DAY + 5 * HOUR, """def slugify(title: str) -> str:
    keep = [c.lower() if c.isalnum() else "-" for c in title.strip()]
    return "-".join(filter(None, "".join(keep).split("-")))"""),
    (DAY + 7 * HOUR, "Order #48213 ships tomorrow from the Lyon warehouse."),
    (2 * DAY, "#2B2D42"),
    (3 * DAY, "ssh deploy@staging.internal -p 2222"),
    (4 * DAY, "The quick brown fox jumps over the lazy dog."),
    (9 * DAY, "https://fonts.google.com/specimen/Fira+Sans"),
]

con = sqlite3.connect(os.path.join(home, "state.sqlite"))
clip.Store()  # creates the tables
for ago, text in texts:
    key = "txt:" + hashlib.sha1(text.encode()).hexdigest()
    con.execute("INSERT OR REPLACE INTO history VALUES(?,?,?,?,?)",
                (key, clip.classify(text), text, None, now - ago))

# two generated images
for ago, src in ((25 * MIN, "gradients=s=960x600:c0=0x1d2b53:c1=0xf0b44c:x0=0:y0=0:x1=960:y1=600:d=1"),
                 (DAY + 3 * HOUR, "mandelbrot=s=800x600:maxiter=200")):
    png = subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", src, "-frames:v", "1",
                          "-f", "image2pipe", "-vcodec", "png", "-"], capture_output=True).stdout
    key = "img:" + hashlib.sha1(png).hexdigest()
    con.execute("INSERT OR REPLACE INTO history VALUES(?,?,?,?,?)", (key, "image", "", png, now - ago))

# one pin
pin = texts[7][1]
con.execute("INSERT OR REPLACE INTO pins VALUES(?,?,?,?,?,?)",
            ("txt:" + hashlib.sha1(pin.encode()).hexdigest(), "text", pin, None, now - 3 * HOUR, now))
con.commit()
print("demo history in", home)

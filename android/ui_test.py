"""Jalankan APK di emulator seperti seorang pengguna. Hasil gambar dan catatannya ada di shots/."""
import functools
import http.server
import os
import re
import subprocess
import sys
import threading
import time
import xml.etree.ElementTree as ET

PKG = "io.github.vitalytz.madify"
os.makedirs("shots", exist_ok=True)
fails = []

PAGE = """<!doctype html><meta name=viewport content="width=device-width"><title>Page %s</title>
<style>body{font:20px sans-serif;margin:20px}a,button,p{display:block;margin:18px 0}
@media (prefers-color-scheme:dark){body{background:#222;color:#eee}}</style>
<h1>Page %s body</h1><script src="http://ad.doubleclick.net/x.js"></script>
<a href="b.html" target=_blank>Open B in new tab</a><a href="c.html">Go to C</a><button onclick="document.documentElement.requestFullscreen()">Go full</button><a href="file.zip">Get the file</a>
<p id=c></p><p id=k></p><script>
c.textContent='cookies['+document.cookie+']';document.cookie='seen=%s;path=/';
m=matchMedia('(prefers-color-scheme:dark)');(m.onchange=()=>k.textContent=m.matches?'scheme dark':'scheme light')()</script>
<div style="height:4000px;background:linear-gradient(#f80,#08f)"></div><p>The end</p>"""


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        m = re.match(r"/([abc])\.html", self.path)
        body = b"PK\x05\x06" + bytes(18) if "zip" in self.path else (PAGE.replace("%s", m[1].upper()).encode() if m else b"")
        self.send_response(200 if body else 404)
        self.send_header("Content-Type", "application/zip" if "zip" in self.path else "text/html")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *a):
        pass


threading.Thread(target=http.server.ThreadingHTTPServer(("", 8000), Site).serve_forever, daemon=True).start()


def adb(*a, raw=False):
    out = subprocess.run(["adb", *a], capture_output=True, timeout=90).stdout
    return out if raw else out.decode(errors="replace")


def sh(cmd):
    return adb("shell", cmd)


def nodes():
    for _ in range(4):
        sh("uiautomator dump --compressed /sdcard/ui.xml")
        x = adb("exec-out", "cat", "/sdcard/ui.xml")
        try:
            return list(ET.fromstring(x).iter("node"))
        except ET.ParseError:
            time.sleep(1)
    return []


def find(what, wait=12, last=False):
    end = time.time() + wait
    while True:
        all_ = nodes()
        for n in reversed(all_) if last else all_:
            if what in (n.get("text"), n.get("content-desc")):
                return [int(v) for v in re.findall(r"\d+", n.get("bounds"))]
        if time.time() > end:
            seen = [n.get("text") or n.get("content-desc") for n in all_]
            raise AssertionError(f"tidak ada '{what}' di {[s for s in seen if s]}")


def gone(what):
    if any(what in (n.get("text"), n.get("content-desc")) for n in nodes()):
        raise AssertionError(f"'{what}' masih ada")


def mid(b):
    return (b[0] + b[2]) // 2, (b[1] + b[3]) // 2


def tap(what):
    x, y = mid(find(what))
    sh(f"input tap {x} {y}")
    time.sleep(0.8)


def hold(what):
    x, y = mid(find(what))
    sh(f"input swipe {x} {y} {x} {y} 900")
    time.sleep(0.8)


def back():
    sh("input keyevent 4")
    time.sleep(0.8)


def shot(name):
    with open(f"shots/{name}.png", "wb") as f:
        f.write(adb("exec-out", "screencap", "-p", raw=True))


def visit(url, wait=None):
    x, y = mid(find("Search", last=True))  # yang terakhir: toolbar bawah, bukan isi halaman
    sh(f"input tap {x} {y}")
    time.sleep(0.8)
    sh(f"input text '{url}'")
    sh("input keyevent 66")
    if wait:
        find(wait, 30)


def step(f):
    @functools.wraps(f)
    def run():
        t = time.time()
        try:
            f()
            print(f"ok     {f.__name__} ({time.time() - t:.0f} s)", flush=True)
        except Exception as e:
            fails.append(f.__name__)
            print(f"GAGAL  {f.__name__}: {e}", flush=True)
            shot("gagal-" + f.__name__)
    run()


A, B = "http://10.0.2.2:8000/a.html", "http://10.0.2.2:8000/b.html"
W, H = 0, 0


def start(*extra):
    sh(" ".join(["am start -W", *extra, f"{PKG}/.MainActivity"]))
    time.sleep(2)


adb("install", "-r", "dist/Madify-android.apk")
W, H = map(int, re.findall(r"(\d+)x(\d+)", sh("wm size"))[-1])
sh("settings put secure immersive_mode_confirmations confirmed; settings put system screen_off_timeout 1800000; svc power stayon true")
adb("logcat", "-c")


@step
def home():
    start()
    find("Search the web or type an address", 30)
    time.sleep(3)
    shot("01-home")


@step
def address_and_blocker():
    tap("Search")
    sh("input text 10.0.2.2:8000/a.html")
    time.sleep(1)
    shot("02-address")
    sh("input keyevent 66")
    find("Page A body", 40)
    find("10.0.2.2")
    find("1")
    find("cookies[]")
    shot("03-page")


@step
def link_opens_tab_and_back_returns():
    tap("Open B in new tab")
    find("Page B body")
    tap("All tabs")
    find("Page A")
    find("Page B")
    shot("04-tabs")
    back()
    find("Page B body")
    back()
    find("Page A body")
    find("Undo")


@step
def link_menu_and_group():
    hold("Go to C")
    shot("05-link-menu")
    tap("Open in a new tab in group")
    tap("Page C")
    find("Page C body")
    shot("06-group-strip")
    tap("2 tabs")
    find("Page A")
    shot("07-group")
    tap("Back")
    find("2 tabs")
    shot("08-group-card")
    back()


@step
def full_screen_and_find():
    tap("Go full")
    time.sleep(2)
    shot("09-full")
    try:
        gone("All tabs")
    finally:
        back()
    find("All tabs")
    tap("Menu")
    tap("Find in page")
    sh("input text cookies")
    find("1/1")
    shot("09-find")
    tap("Close")


@step
def bars_hide_on_scroll():
    sh(f"input swipe {W // 2} {H * 2 // 3} {W // 2} {H // 4} 250")
    time.sleep(1.5)
    shot("09-scrolled")
    gone("All tabs")
    sh(f"input swipe {W // 2} {H // 3} {W // 2} {H * 2 // 3} 250")
    find("All tabs")


@step
def swipe_closes_and_undo():
    tap("All tabs")
    tap("New tab")
    visit("10.0.2.2:8000/b.html", "Page B body")
    tap("All tabs")
    find("Search your tabs")  # sebelum ini, "Page B" masih judul halamannya, bukan kartunya
    b = find("Page B")
    x, y = mid(b)
    sh(f"input swipe {x} {y + 200} {x - 500} {y + 200} 700")  # emulator lambat: geseran 150 ms hanya jadi satu gerakan
    tap("Undo")  # langsung: tawarannya hilang setelah 6 detik, dan satu dump saja makan 2-3 detik
    find("Page B")


@step
def drag_joins_group():
    x, y = mid(find("Page B"))
    u, v = mid(find("2 tabs"))
    y, v = y + 200, v + 200
    moves = [f"input motionevent DOWN {x} {y}", "sleep 1"]
    moves += [f"input motionevent MOVE {x + (u - x) * i // 12} {y + (v - y) * i // 12}" for i in range(1, 12)]
    sh("; ".join(moves + ["sleep 0.5"]))
    shot("11-drag")
    sh(f"input motionevent UP {x + (u - x) * 11 // 12} {y + (v - y) * 11 // 12}")
    find("3 tabs")
    shot("12-joined")


@step
def private_tab():
    tap("Private tabs")
    find("Private tabs keep no history. Their cookies are deleted once you close every private tab.")
    tap("New private tab")
    visit("10.0.2.2:8000/a.html", "Page A body")
    find("cookies[]")  # cookie tab biasa tidak terlihat di sini
    hold("All tabs")
    tap("Close tab")
    find("All tabs")
    tap("Menu")
    shot("13-menu")
    tap("New private tab")
    visit("10.0.2.2:8000/a.html", "Page A body")
    find("cookies[]")  # cookie privat sebelumnya sudah hangus
    hold("All tabs")
    tap("Close tab")


@step
def history_page():
    tap("Menu")
    tap("History")
    find("Page B")
    shot("14-history")
    tap("Back")


@step
def error_page():
    tap("Menu")
    tap("New tab")
    visit("http://tidak-ada.invalid/", "This address was not found")
    shot("15-error")


@step
def download():
    visit("10.0.2.2:8000/a.html", "Page A body")
    tap("Get the file")
    time.sleep(5)
    assert "file.zip" in sh("ls /sdcard/Download"), "berkas tidak ada"


@step
def light_mode():
    tap("Menu")
    tap("Settings")
    shot("16-settings")
    tap("Color mode")
    tap("Light")
    time.sleep(2)
    shot("17-light")
    back()
    find("scheme light")
    tap("Home page")
    time.sleep(1)
    shot("18-light-home")
    back()
    find("Page A body")
    tap("Menu")
    tap("Settings")
    tap("Color mode")
    tap("Dark")
    time.sleep(2)
    back()
    find("scheme dark")


@step
def restore_session():
    sh("input keyevent 3")
    time.sleep(2)
    sh(f"am force-stop {PKG}")
    start()
    find("Page A body", 30)
    tap("All tabs")
    find("3 tabs")
    shot("19-restored")
    back()


@step
def link_from_another_app():
    sh(f"am start -W -a android.intent.action.VIEW -d {B} {PKG}")
    find("Page B body", 20)
    back()
    time.sleep(1)
    top = sh("dumpsys activity activities | grep -m1 -i resumedActivity")
    assert PKG not in top, top
    start()
    find("Page A body")


@step
def rotate():
    sh("settings put system accelerometer_rotation 0; settings put system user_rotation 1")
    time.sleep(3)
    find("Page A body")
    tap("Home page")
    time.sleep(3)
    shot("20-landscape")
    sh("settings put system user_rotation 0")
    time.sleep(2)


@step
def real_sites():
    for name, url in (("wikipedia", "en.m.wikipedia.org/wiki/Rust"), ("youtube", "m.youtube.com"), ("badssl", "https://expired.badssl.com/")):
        visit(url)
        time.sleep(12)
        shot("21-" + name)
    find("The connection to this site is not secure")


log = adb("logcat", "-d", "-b", "crash,main,system")
bad = [l for l in log.splitlines() if f"Process: {PKG}" in l or "Fatal signal" in l]
i = log.find(f"Process: {PKG}")
if i > 0:
    print(log[max(0, i - 200):i + 4000])
if bad:
    fails.append("crash")
print("macet:", bad)
print(sh(f"dumpsys meminfo {PKG} | grep -E 'TOTAL PSS'"))
print("GAGAL:" if fails else "semua lolos", *fails)
sys.exit(bool(fails))

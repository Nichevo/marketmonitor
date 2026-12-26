"""Checks on a real Windows desktop that MarketMonitor can update itself: it is installed, offered a
"new version" by a stand-in for GitHub on this machine (the same installer), and told to install it.
Also that it can start with Windows, in the tray.

Usage: python scripts/windows-update-test.py path/to/MarketMonitor_x64-setup.exe   (needs Node 22 for its WebSocket)

Run as administrator, WebView2 ignores the debugging variable set below: build.yml sets its policy instead.
"""
import ctypes
import hashlib
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time
import winreg

PORT = "9333"
LIST = r"Software\Microsoft\Windows\CurrentVersion\Run"
KEY = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\MarketMonitor"
SETUP = os.path.abspath(sys.argv[1])
SITE = "http://127.0.0.1:8437"
failed = 0


def check(what, ok, seen=""):
    global failed
    failed += not ok
    print(("ok    " if ok else "FAIL  ") + what + (f"   [{seen}]" if seen != "" else ""), flush=True)


def until(fn, secs):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.2)
    return fn()


def installed(name):
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k:
        return winreg.QueryValueEx(k, name)[0].strip('"')


def at_sign_in():
    """What Windows opens for MarketMonitor when the person signs in."""
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, LIST) as k:
            return winreg.QueryValueEx(k, "MarketMonitor")[0]
    except OSError:
        return None


def window():
    """The main window: None when there is none, otherwise whether it can be seen."""
    u = ctypes.WinDLL("user32")
    u.FindWindowW.restype = ctypes.c_void_p
    w = u.FindWindowW(None, "MarketMonitor")
    return bool(u.IsWindowVisible(ctypes.c_void_p(w))) if w else None


def running():
    """The program's processes, by id."""
    out = subprocess.run(["tasklist", "/FI", "IMAGENAME eq marketmonitor.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout
    return {int(line.split('","')[1]) for line in out.splitlines() if line.startswith('"marketmonitor')}


# Calls one of the app's own commands from its main window, and prints what came back.
CALL = """
const [port, cmd, args] = process.argv.slice(1);
let page;
for (let i = 0; i < 100 && !page; i++) {
  const pages = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).catch(() => []);
  page = pages.find((p) => p.type === "page" && !p.url.includes("#"));
  if (!page) await new Promise((ok) => setTimeout(ok, 200));
}
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: `window.__TAURI_INTERNALS__.invoke("${cmd}", ${args}).then((v) => JSON.stringify({ ok: v }), (e) => JSON.stringify({ error: String(e) }))`, awaitPromise: true, returnByValue: true } }));
const said = await new Promise((ok) => { ws.onmessage = (m) => ok(m.data); ws.onclose = () => ok(""); });
console.log(said ? JSON.parse(said).result.result.value : JSON.stringify({ closed: true }));
process.exit(0);
"""


def call(cmd, **args):
    r = subprocess.run(["node", "--input-type=module", "-e", CALL, PORT, cmd, json.dumps(args)], capture_output=True, text=True, encoding="utf-8", timeout=120)
    if r.returncode:
        return {"error": r.stderr[-600:]}
    return json.loads(r.stdout)


body = open(SETUP, "rb").read()
sha = hashlib.sha256(body).hexdigest()
asked = []


class Site(http.server.BaseHTTPRequestHandler):
    """The two addresses the app asks GitHub for. `sha` is what the list says; the file never changes."""

    def do_GET(self):
        asked.append(self.path)
        if self.path == "/releases":
            digest = f"sha256:{sha}"
            asset = {"name": "MarketMonitor_x64-setup.exe", "browser_download_url": f"{SITE}/x64-setup.exe", "size": len(body), "digest": digest}
            out = json.dumps([{"tag_name": "v9.9.9", "draft": False, "prerelease": False, "body": "A made-up version", "published_at": "2031-01-01T00:00:00Z", "html_url": SITE, "assets": [asset]}]).encode()
        else:
            out = body
        self.send_response(200)
        self.send_header("Content-Length", str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def log_message(self, *a):
        pass


threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 8437), Site).serve_forever, daemon=True).start()
home = tempfile.mkdtemp(prefix="mm-update-")
# The installer opens the new version through the Windows desktop, which passes on the machine's
# own settings, not this script's: so its data folder is set there too.
subprocess.run(["setx", "MARKETMONITOR_HOME", home], check=True, stdout=subprocess.DEVNULL)
env = {**os.environ, "MARKETMONITOR_HOME": home, "MARKETMONITOR_VERSIONS": SITE, "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT} --remote-allow-origins=*"}

try:
    check("nothing is running to start with", not running(), running())
    subprocess.run([SETUP, "/S"], check=True, timeout=180)
    real = installed("DisplayVersion")
    exe = os.path.join(installed("InstallLocation"), "marketmonitor.exe")
    check("the installer installs", os.path.exists(exe), f"{exe} {real}")

    app = subprocess.Popen([exe], env=env)
    # Let the screens open.
    time.sleep(8)
    v = call("look_for_updates")
    check("the new version is offered", v.get("ok") and [r["version"] for r in v["ok"]["ready"]] == ["9.9.9"], v)
    check("it knows its own version", v.get("ok") and v["ok"]["ran"]["now"] == real, v.get("ok") and v["ok"]["ran"])

    print("-- starting with Windows")
    check("not unless asked", at_sign_in() is None and call("startup").get("ok") == {"can": True, "on": False}, at_sign_in())
    v = call("set_startup", on=True)
    check("it is in the list", at_sign_in() == f'"{exe}" --tray' and v.get("ok", {}).get("on"), f"{at_sign_in()} {v}")

    print("-- a file that isn't the published one")
    good, sha = sha, "0" * 64
    v = call("install_update")
    check("it is refused", "not the file that was published" in v.get("error", ""), v)
    check("nothing of it is kept", not os.listdir(os.path.join(home, "data", "updates")))
    check("the program carries on", app.poll() is None)

    print("-- the published one")
    sha = good
    # The installer writes the version again, so this shows whether it ran.
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY, 0, winreg.KEY_SET_VALUE) as k:
        winreg.SetValueEx(k, "DisplayVersion", 0, winreg.REG_SZ, "0.0.1")
    t = time.time()
    v = call("install_update")
    check("it closes to install", "error" not in v, v)
    try:
        app.wait(30)
    except subprocess.TimeoutExpired:
        pass
    check("the old one is gone", app.poll() is not None, f"{time.time() - t:.0f} s")
    check("the installer ran", bool(until(lambda: installed("DisplayVersion") == real, 90)), installed("DisplayVersion"))
    again = until(lambda: running() - {app.pid}, 60)
    check("the program is open again", bool(again), f"{time.time() - t:.0f} s")
    log = os.path.join(home, "data", "logs", "marketmonitor.log")
    check("with the same data", bool(until(lambda: open(log, encoding="utf-8").read().count(" started") >= 2, 30)), open(log, encoding="utf-8").read()[-900:])

    print("-- a program that is slow to close")
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY, 0, winreg.KEY_SET_VALUE) as k:
        winreg.SetValueEx(k, "DisplayVersion", 0, winreg.REG_SZ, "0.0.1")
    old = running()
    setup = subprocess.Popen([SETUP, "/P", "/R", "/UPDATE"])
    time.sleep(6)
    check("the installer waits for it", old and running() == old and setup.poll() is None and installed("DisplayVersion") == "0.0.1", f"{old} {running()} {setup.poll()}")
    call("quit_app")
    check("and installs once it is closed", bool(until(lambda: installed("DisplayVersion") == real, 60)), installed("DisplayVersion"))
    check("then opens it again", bool(until(lambda: running() - old, 60)), running())

    print("-- opened by Windows at sign-in")
    check("still in the list after the update", at_sign_in() == f'"{exe}" --tray', at_sign_in())
    check("its window is open until then", bool(until(window, 20)), window())
    call("quit_app")
    check("it quits", bool(until(lambda: not running(), 30)), running())
    time.sleep(3)
    subprocess.Popen(at_sign_in(), env=env)
    check("it runs", bool(until(running, 20)))
    time.sleep(8)
    check("in the tray, without its window", window() is False, window())
    subprocess.run([exe], env=env, timeout=30)
    check("opening it as usual shows the window", bool(until(window, 10)), window())
    v = call("set_startup", on=False)
    check("and out of the list again", at_sign_in() is None and v.get("ok", {}).get("on") is False, f"{at_sign_in()} {v}")
    if failed:
        print("asked for:", asked)
finally:
    for pid in running():
        subprocess.run(["taskkill", "/F", "/PID", str(pid)], capture_output=True)

print(f"{failed} failed" if failed else "all passed")
sys.exit(bool(failed))

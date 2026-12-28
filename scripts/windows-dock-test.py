"""Checks what MarketMonitor tells Window Dock on a real Windows desktop: its file of alerts, prices and views, starting
the program twice, and quitting. Uses empty folders of its own.

Usage: python scripts/windows-dock-test.py path/to/marketmonitor.exe   (needs Node 22 for its WebSocket)

Run as administrator, WebView2 ignores the debugging variable set below: build.yml sets its policy instead.
"""
import ctypes
import json
import os
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from ctypes import wintypes

u = ctypes.WinDLL("user32", use_last_error=True)
HWND = wintypes.HWND
for name, args, res in [
    ("FindWindowW", [wintypes.LPCWSTR, wintypes.LPCWSTR], HWND),
    ("ShowWindow", [HWND, ctypes.c_int], wintypes.BOOL),
    ("IsWindowVisible", [HWND], wintypes.BOOL),
    ("IsIconic", [HWND], wintypes.BOOL),
    ("PostMessageW", [HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM], wintypes.BOOL),
]:
    f = getattr(u, name)
    f.argtypes, f.restype = args, res

SW_MINIMIZE, WM_CLOSE = 6, 0x0010
PORT = "9333"
EXE = os.path.abspath(sys.argv[1])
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
        time.sleep(0.1)
    return fn()


# Calls one of the app's own commands from its main window, as a button there does.
CALL = """
const [port, cmd, args] = process.argv.slice(1);
const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const page = pages.find((p) => p.type === "page" && !p.url.includes("#"));
if (!page) throw new Error("no main window among " + pages.map((p) => p.url));
const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = no; });
ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: `window.__TAURI_INTERNALS__.invoke("${cmd}", ${args}).then(() => "done")`, awaitPromise: cmd !== "quit_app", returnByValue: true } }));
const said = await new Promise((ok) => { ws.onmessage = (m) => ok(m.data); ws.onclose = () => ok("closed"); });
console.log(said);
process.exit(0);
"""


def call(cmd, **args):
    r = subprocess.run(["node", "--input-type=module", "-e", CALL, PORT, cmd, json.dumps(args)], capture_output=True, text=True, timeout=30)
    if r.returncode or "exceptionDetails" in r.stdout:
        print("      ", cmd, r.stdout.strip(), r.stderr.strip()[-600:], flush=True)


local, home = tempfile.mkdtemp(prefix="mm-local-"), tempfile.mkdtemp(prefix="mm-test-")
feed = os.path.join(local, "WindowDock", "feeds", "marketmonitor.json")
# The app writes only where Window Dock is.
os.mkdir(os.path.join(local, "WindowDock"))
env = {
    **os.environ,
    "MARKETMONITOR_HOME": home,
    "LOCALAPPDATA": local,
    "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS": f"--remote-debugging-port={PORT} --remote-allow-origins=*",
}


def read():
    try:
        with open(feed, encoding="utf-8") as f:
            return json.load(f)
    except OSError:
        return None


def labels():
    return [n["label"] for n in (read() or {}).get("numbers", [])]


def seed(symbol, price, before):
    """Saves a made-up quote, so nothing here hangs on Yahoo answering."""
    c = sqlite3.connect(os.path.join(home, "data", "marketmonitor.db"), timeout=20)
    q = {"symbol": symbol, "name": "Example Company", "currency": "USD", "price": price, "prev_close": before, "market_time": int(time.time()), "updated_at": int(time.time())}
    c.execute("INSERT OR REPLACE INTO quotes(symbol, json) VALUES(?, ?)", (symbol, json.dumps({k: None for k in ("exchange", "day_high", "day_low", "volume", "error")} | q)))
    c.commit()
    c.close()


def seed_bars(symbol):
    """Saves made-up 5-minute prices of two trading days, 15 minutes apart. Returns the first day as a graph has it."""
    # 22:00 in London's winter is the next morning in New Zealand.
    ten = int(time.time()) // 86400 * 86400 - 2 * 3600
    c = sqlite3.connect(os.path.join(home, "data", "marketmonitor.db"), timeout=20)
    for t, p in [(ten - 86400, 100), (ten - 86400 + 900, 101), (ten, 102), (ten + 900, 103)]:
        c.execute("INSERT OR REPLACE INTO bars(symbol, interval, t, o, h, l, c, v) VALUES(?, '5m', ?, ?, ?, ?, ?, 1)", (symbol, t, p, p, p, p))
    c.commit()
    c.close()
    day = time.gmtime(ten)
    return f"{time.strftime('%a', day)} {day.tm_mday} {time.strftime('%b', day)}"


MAIN = {"NZX 50": "^NZ50", "ASX 200": "^AXJO", "Nikkei 225": "^N225", "Hang Seng": "^HSI", "DAX": "^GDAXI", "FTSE 100": "^FTSE", "S&P 500": "^GSPC", "Nasdaq": "^IXIC", "Dow Jones": "^DJI"}


def just_opened(row):
    """Whether a market's saved prices of today are all from one quarter of an hour. A small line
    has a price each quarter, so for the first minutes of trading there is nothing to draw."""
    c = sqlite3.connect(os.path.join(home, "data", "marketmonitor.db"), timeout=20)
    times = [t for (t,) in c.execute("SELECT t FROM bars WHERE symbol = ? AND interval = '5m' ORDER BY t DESC LIMIT 200", (MAIN.get(row["label"].rsplit(",", 1)[0]),))]
    c.close()
    # Back to where the market was shut: longer than any lunch break.
    today = times[:1]
    for t in times[1:]:
        if today[-1] - t > 3 * 3600:
            break
        today.append(t)
    return len({t // 900 for t in today}) == 1


def alerts():
    return (read() or {}).get("alerts", [])


def views():
    return (read() or {}).get("views", [])


def rows(view):
    return next((v["rows"] for v in views() if v["id"] == view), [])


# Reads the file all the time, as the dock might, and notes anything that isn't whole.
bad, reads, stop = [], 0, threading.Event()


def watch():
    global reads
    while not stop.is_set():
        try:
            with open(feed, "rb") as f:
                text = f.read()
            json.loads(text.decode("utf-8"))
            reads += 1
        except OSError:
            pass
        except ValueError as e:
            bad.append(f"{e}: {text[:80]!r}")
        time.sleep(0.02)


app = subprocess.Popen([EXE], env=env)
try:
    main = until(lambda: u.FindWindowW(None, "MarketMonitor"), 60)
    check("the main window opens", bool(main))
    d = until(read, 30)
    check("the file is there, in a folder it made", bool(d))
    check("it names the app and this process", bool(d) and (d["app"], d["pid"]) == ("MarketMonitor", app.pid), d)
    check("it gives the program's full path", bool(d) and os.path.samefile(d["open"], EXE), d and d["open"])
    check("no alerts to start with", bool(d) and d["alerts"] == [])
    threading.Thread(target=watch, daemon=True).start()
    # Let the screens finish opening.
    time.sleep(6)

    print("-- a test alert")
    u.ShowWindow(main, SW_MINIMIZE)
    time.sleep(1)
    t = time.time()
    call("test_alert")
    a = until(alerts, 5)
    check("a test alert is in the file within 5 seconds", bool(a), f"{time.time() - t:.1f} s {a}")
    check("it has an id, a title and a detail", bool(a) and sorted(a[0]) == ["detail", "id", "title"])

    print("-- the dock is reading the file")
    with open(feed, "rb"):
        call("test_alert")
        time.sleep(2.5)
    check("a second alert gets in once the file is free", bool(until(lambda: len(alerts()) == 2, 4)), len(alerts()))
    b = alerts()
    check("newest first, and the first keeps its id", len(b) == 2 and b[1] == a[0] and b[0]["id"] != a[0]["id"])
    was = os.stat(feed).st_mtime_ns
    check("it is written again within 20 seconds", bool(until(lambda: os.stat(feed).st_mtime_ns != was, 20)))

    # Closing the window puts it in the tray.
    print("-- prices")
    FOUR = ["NZ50", "ASX", "S&P", "NDQ"]
    live = until(lambda: labels() == FOUR, 30)
    print("       the four indexes came from " + ("Yahoo" if live else "made-up quotes, as Yahoo gave none"), flush=True)
    for s in [] if live else ["^NZ50", "^AXJO", "^GSPC", "^IXIC"]:
        seed(s, 101, 100)
    seed("ZZZQTEST.NZ", 105.2, 100)
    check("the four indexes are there, in order", bool(until(lambda: labels() == FOUR, 15)), labels())
    first = seed_bars("ZZZQTEST.NZ")
    call("dock_show", symbol="ZZZQTEST.NZ", on=True)
    check("one that is ticked comes within a few seconds", bool(until(lambda: labels() == FOUR + ["ZZZQ"], 8)), labels())
    n = ((read() or {}).get("numbers") or [{}])[-1]
    check("it reads as it should", (n.get("name"), n.get("value"), n.get("level")) == ("Example Company", "+5.2%", "up") and n.get("detail", "").startswith("105.20 USD, up 5.20"), n)
    g = (n.get("graph") or {}).get("values", [])
    check("its graph has the saved prices, a gap between days and the price at its end", g[:4] == [100, 101, None, 102] and g[-1] == 105.2, n.get("graph"))
    check("the graph starts on the day of its first price", (n.get("graph") or {}).get("from") == first, first)
    if live:
        graphs = until(lambda: (lambda x: x if all(x) else None)([m.get("graph") for m in read()["numbers"][:4]]), 60)
        check("the four indexes have a graph", bool(graphs))
        for m in read()["numbers"][:4]:
            v = (m.get("graph") or {}).get("values", [])
            check(f"{m['label']} has 5 days within 200 values", v.count(None) == 4 and 60 < len(v) <= 200, f"{len(v)} values, {(m.get('graph') or {}).get('from')} to {(m.get('graph') or {}).get('to')}")
    check("the whole file is small", os.path.getsize(feed) < 100_000, os.path.getsize(feed))
    check("the alerts are still there", len(alerts()) == 2, len(alerts()))
    call("dock_show", symbol="ZZZQTEST.NZ", on=False)
    check("unticked, it goes", bool(until(lambda: labels() == FOUR, 8)), labels())
    call("set_setting", key="dock_prices", value="^IXIC,^NZ50")
    check("they follow the order chosen", bool(until(lambda: labels() == ["NDQ", "NZ50"], 8)), labels())
    call("set_setting", key="dock_prices_on", value="0")
    check("the switch takes all of them off", bool(until(lambda: labels() == [], 8)), labels())
    call("set_setting", key="dock_prices_on", value="1")
    check("and brings them back", bool(until(lambda: labels() == ["NDQ", "NZ50"], 8)), labels())

    print("-- views")
    check("there is one card with everything", bool(until(lambda: [v["id"] for v in views()] == ["glance"], 15)) and len(rows("glance")) > 3, rows("glance"))
    if live:
        boards = lambda: [r for r in rows("glance") if r["label"].endswith((", open", ", closed"))]
        lined = lambda: len(boards()) == 3 and all(len(r.get("values", [])) > 1 or just_opened(r) for r in boards())
        check("the markets on it have a small line, unless they have only just opened", bool(until(lined, 30)), [(r["label"], len(r.get("values", [])), just_opened(r)) for r in boards()])
    for v in ["today", "levels", "next", "markets"]:
        call("set_setting", key=f"dock_view_{v}", value="1")
    call("set_setting", key="dock_view_glance", value="0")
    check("the four others can be turned on, best first", bool(until(lambda: [v["id"] for v in views()] == ["today", "levels", "next", "markets"], 15)), [v["id"] for v in views()])
    check("the levels say when none is set", rows("levels") == [{"label": "No price level is waiting"}], rows("levels"))
    check("the calendar has something coming", len(rows("next")) > 1, rows("next"))
    check("rate decisions are among it", any("rate decision" in r["label"] for r in rows("next")), len(rows("next")))
    u.ShowWindow(main, SW_MINIMIZE)
    until(lambda: u.IsIconic(main), 5)
    call("add_alert", text="ZZZQTEST.NZ > 110")
    check("with the window minimised, a new level is there within 10 seconds", bool(until(lambda: rows("levels") == [{"label": "ZZZQTEST.NZ above 110", "value": "4.6% to go", "share": 0.772}], 10)), rows("levels"))
    call("create_watchlist", name="Made up")
    c = sqlite3.connect(os.path.join(home, "data", "marketmonitor.db"), timeout=20)
    made = c.execute("SELECT id FROM watchlists WHERE name = 'Made up'").fetchone()[0]
    c.close()
    call("add_items", id=made, text="ZZZQTEST.NZ")
    want = {"label": "Example Company", "value": "+5.20%", "level": "up"}
    check("so is a share put on a watchlist", bool(until(lambda: any(want.items() <= r.items() for r in rows("today")), 10)), rows("today"))
    call("set_setting", key="dock_view_next", value="0")
    check("a switch takes its view out", bool(until(lambda: [v["id"] for v in views()] == ["today", "levels", "markets"], 8)), [v["id"] for v in views()])
    call("set_setting", key="dock_view_next", value="1")
    check("and brings it back in its place", bool(until(lambda: len(views()) == 4 and views()[2]["id"] == "next", 8)), [v["id"] for v in views()])
    check("still so once the calendar is downloaded", any("rate decision" in r["label"] for r in rows("next")), rows("next"))
    print("       " + json.dumps(views(), ensure_ascii=True), flush=True)

    for how, away in [("minimised", lambda: u.ShowWindow(main, SW_MINIMIZE)), ("in the tray", lambda: u.PostMessageW(main, WM_CLOSE, 0, 0))]:
        print(f"-- started again while {how}")
        away()
        check("the window is out of sight", bool(until(lambda: u.IsIconic(main) or not u.IsWindowVisible(main), 5)))
        time.sleep(1)
        call("test_alert")
        check("there is an alert to see", bool(until(alerts, 5)))
        second = subprocess.Popen([EXE], env=env)
        try:
            code = second.wait(20)
        except subprocess.TimeoutExpired:
            code = None
            second.kill()
        check("the second copy goes away by itself", code is not None, code)
        check("the first is still running", app.poll() is None)
        n = subprocess.run(["tasklist", "/FI", f"IMAGENAME eq {os.path.basename(EXE)}", "/FO", "CSV", "/NH"], capture_output=True, text=True).stdout.count(os.path.basename(EXE))
        check("one copy is running", n == 1, n)
        check("its main window is up", bool(until(lambda: u.IsWindowVisible(main) and not u.IsIconic(main), 5)))
        check("opening it clears the alerts", until(lambda: not alerts(), 5), len(alerts()))
        check("the file is still the first copy's", (read() or {}).get("pid") == app.pid)

    print("-- quitting")
    call("quit_app")
    try:
        app.wait(20)
    except subprocess.TimeoutExpired:
        pass
    check("it quits", app.poll() is not None)
    check("the file is gone", not os.path.exists(feed) and not os.path.exists(feed + ".tmp"), os.listdir(os.path.dirname(feed)))
    stop.set()
    check("every read was whole JSON", reads > 100 and not bad, f"{reads} reads, {len(bad)} bad {bad[:2]}")
finally:
    stop.set()
    if app.poll() is None:
        app.kill()

print(f"{failed} failed" if failed else "all passed")
sys.exit(bool(failed))

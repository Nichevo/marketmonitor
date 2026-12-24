"""Checks the ticker strip on a real Windows desktop, from outside, the way another program would
(SetWindowPos, hide, minimise). Uses an empty data folder of its own.

Usage: python scripts/windows-ticker-test.py path/to/marketmonitor.exe
"""
import ctypes
import os
import sqlite3
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

u = ctypes.WinDLL("user32", use_last_error=True)
HWND = wintypes.HWND
for name, args, res in [
    ("FindWindowW", [wintypes.LPCWSTR, wintypes.LPCWSTR], HWND),
    ("GetWindowRect", [HWND, ctypes.POINTER(wintypes.RECT)], wintypes.BOOL),
    ("SetWindowPos", [HWND, HWND, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT], wintypes.BOOL),
    ("ShowWindow", [HWND, ctypes.c_int], wintypes.BOOL),
    ("IsWindowVisible", [HWND], wintypes.BOOL),
    ("IsIconic", [HWND], wintypes.BOOL),
    ("GetWindowLongW", [HWND, ctypes.c_int], ctypes.c_long),
    ("SystemParametersInfoW", [wintypes.UINT, wintypes.UINT, ctypes.c_void_p, wintypes.UINT], wintypes.BOOL),
    ("SetProcessDpiAwarenessContext", [ctypes.c_void_p], wintypes.BOOL),
]:
    f = getattr(u, name)
    f.argtypes, f.restype = args, res
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))

MAIN, TICKER = "MarketMonitor", "MarketMonitor · ticker"
SW_HIDE, SW_SHOWNOACTIVATE, SW_MINIMIZE, SW_RESTORE = 0, 4, 6, 9
SWP = 0x0004 | 0x0010  # keep the z-order, don't activate
WS_THICKFRAME, WS_EX_TOPMOST = 0x00040000, 0x00000008
failed = 0


def check(what, ok, seen=""):
    global failed
    failed += not ok
    print(("ok    " if ok else "FAIL  ") + what + (f"   [{seen}]" if seen != "" else ""), flush=True)


def find(title):
    return u.FindWindowW(None, title)


def until(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.2)
    return fn()


def rect(w):
    r = wintypes.RECT()
    u.GetWindowRect(w, ctypes.byref(r))
    return (r.left, r.top, r.right - r.left, r.bottom - r.top)


def work_top():
    r = wintypes.RECT()
    u.SystemParametersInfoW(0x0030, 0, ctypes.byref(r), 0)
    return r.top


def shot(name):
    ps = (
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
        "$b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$i=New-Object System.Drawing.Bitmap $b.Width,$b.Height;"
        f"[System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);$i.Save('{os.getcwd()}\\ticker-{name}.png')"
    )
    subprocess.run(["powershell", "-NoProfile", "-Command", ps], check=False)


home = tempfile.mkdtemp(prefix="mm-test-")
db = os.path.join(home, "data", "marketmonitor.db")


def put(key, value):
    c = sqlite3.connect(db, timeout=20)
    c.execute("INSERT OR REPLACE INTO settings(key, value) VALUES(?, ?)", (key, value))
    c.commit()
    c.close()


app = subprocess.Popen([os.path.abspath(sys.argv[1])], env={**os.environ, "MARKETMONITOR_HOME": home})
try:
    # The window is there, hidden, before the program is ready to show it. Minimised in that time
    # it would be opened again, so wait until it can be seen.
    main = until(lambda: (w := find(MAIN)) and u.IsWindowVisible(w) and w, 60)
    check("the main window opens", bool(main))
    time.sleep(8)
    check("no ticker strip while the window is open", not find(TICKER))
    check("nothing reserved to start with", work_top() == 0, work_top())

    print("-- as it normally works")
    u.ShowWindow(main, SW_MINIMIZE)
    t = until(lambda: find(TICKER))
    check("minimising brings the strip", bool(t))
    time.sleep(3)
    shot("normal")
    top = rect(t)
    check("it runs along the top", top[:2] == (0, 0) and top[3] <= 60, top)
    check("other windows start below it", work_top() == top[3], work_top())
    check("it stays on top", bool(u.GetWindowLongW(t, -20) & WS_EX_TOPMOST))
    u.SetWindowPos(t, None, 100, 300, 700, 90, SWP)
    time.sleep(4)
    check("it goes back to its place", rect(t) == top, rect(t))

    print("-- Let Window Dock place it, turned on while the strip is up")
    put("float_dock", "1")
    # Restoring the main window makes the app look at its settings now.
    u.ShowWindow(main, SW_RESTORE)
    until(lambda: find(TICKER) and u.GetWindowLongW(find(TICKER), -16) & WS_THICKFRAME)
    time.sleep(3)
    t = find(TICKER)
    check("the ticker is there with the window open", bool(t) and bool(u.IsWindowVisible(t)))
    check("it can be resized (WS_THICKFRAME)", bool(u.GetWindowLongW(t, -16) & WS_THICKFRAME))
    check("it is not always on top", not u.GetWindowLongW(t, -20) & WS_EX_TOPMOST)
    check("the work area starts at the very top", work_top() == 0, work_top())
    for want in [(100, 200, 900, 60), (50, 300, 400, 40), (0, 120, 1000, 200)]:
        u.SetWindowPos(t, None, *want, SWP)
        time.sleep(5)
        check(f"still {want} five seconds later", rect(t) == want, rect(t))
        shot(f"dock-{want[2]}x{want[3]}")
    last = rect(t)
    check("the work area still starts at the very top", work_top() == 0, work_top())

    u.ShowWindow(t, SW_HIDE)
    u.ShowWindow(main, SW_MINIMIZE)
    time.sleep(5)
    check("hidden by another program, it stays hidden", find(TICKER) == t and not u.IsWindowVisible(t))
    u.ShowWindow(t, SW_SHOWNOACTIVATE)
    time.sleep(2)
    check("shown again, it is where it was", bool(u.IsWindowVisible(t)) and rect(t) == last, rect(t))
    u.ShowWindow(t, SW_MINIMIZE)
    u.ShowWindow(main, SW_RESTORE)
    time.sleep(5)
    check("minimised by another program, it stays minimised", bool(u.IsIconic(t)))
    u.ShowWindow(t, SW_RESTORE)
    time.sleep(2)
    check("restored, it is where it was", not u.IsIconic(t) and rect(t) == last, rect(t))
    u.ShowWindow(main, SW_HIDE)
    time.sleep(3)
    check("it stays open with the main window hidden, as in the tray", bool(u.IsWindowVisible(t)) and rect(t) == last, rect(t))
    u.ShowWindow(main, SW_SHOWNOACTIVATE)

    print("-- turned off again")
    put("float_dock", "0")
    u.ShowWindow(main, SW_MINIMIZE)
    t = until(lambda: (w := find(TICKER)) and u.GetWindowLongW(w, -20) & WS_EX_TOPMOST and w)
    time.sleep(3)
    check("the strip is back along the top", bool(t) and rect(t) == top, rect(t) if t else "none")
    check("other windows start below it again", work_top() == top[3], work_top())
    u.ShowWindow(main, SW_RESTORE)
    until(lambda: not find(TICKER), 10)
    time.sleep(1)
    check("restoring the window closes it", not find(TICKER))
    check("its space is given back", work_top() == 0, work_top())
    check("the app is still running", app.poll() is None)
finally:
    app.kill()

print(f"{failed} failed" if failed else "all passed")
sys.exit(bool(failed))

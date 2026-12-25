"""Run Corvio on a Windows desktop that nobody sees, and use its real windows.

    python tools/hidden_desktop.py path/to/corvio.exe [song] -- step step ...

The program is copied to a folder of its own with an empty library. Mouse
clicks don't arrive: Windows knows that the real mouse is elsewhere. Steps:
    wait:2                      seconds
    key:Corvio,32               a key by its Windows number, 32 is Space
    list                        titles and places of the windows
    cost:4                      processor time over so many seconds
    minimise:Corvio             the window with exactly this title
    close:Corvio Queue          the same, as Alt+F4 does
    crash                       end it without warning and start it again
    set:name=value              a setting, before the program starts
    again:song.wav              start it once more, with or without a song
    block:Voices                a file in place of this data folder, so it cannot be written
"""
import ctypes as c, os, shutil, sqlite3, subprocess, sys, tempfile, time
from ctypes import wintypes as w

user, kernel = c.WinDLL("user32", use_last_error=True), c.WinDLL("kernel32", use_last_error=True)
user.CreateDesktopW.restype = w.HANDLE
user.CreateDesktopW.argtypes = [w.LPCWSTR, c.c_void_p, c.c_void_p, w.DWORD, w.DWORD, c.c_void_p]
user.SetThreadDesktop.argtypes = [w.HANDLE]
user.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
Each = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
user.EnumDesktopWindows.argtypes = [w.HANDLE, Each, w.LPARAM]


class Startup(c.Structure):
    _fields_ = [("cb", w.DWORD), ("r", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR)] + [
        (n, w.DWORD) for n in "x y xs ys xc yc fill flags".split()] + [
        ("show", w.WORD), ("cb2", w.WORD), ("r2", c.c_void_p), ("i", w.HANDLE), ("o", w.HANDLE), ("e", w.HANDLE)]


class Info(c.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


def windows(desk):
    found = []

    def one(h, _):
        name = c.create_unicode_buffer(200)
        user.GetWindowTextW(h, name, 200)
        r = w.RECT()
        user.GetWindowRect(h, c.byref(r))
        if name.value.startswith("Corvio") and user.IsWindowVisible(h):
            found.append((name.value, h, (r.left, r.top, r.right - r.left, r.bottom - r.top)))
        return True

    user.EnumDesktopWindows(desk, Each(one), 0)
    return sorted(found)


def used(process):
    t = [w.FILETIME() for _ in range(4)]
    kernel.GetProcessTimes(process, *map(c.byref, t))
    return sum((x.dwHighDateTime << 32 | x.dwLowDateTime) for x in t[2:]) / 1e7


def main():
    at = sys.argv.index("--")
    exe, song, steps = sys.argv[1], sys.argv[2:at], sys.argv[at + 1:]
    home = tempfile.mkdtemp(prefix="corvio-hidden-")
    shutil.copy(exe, home)
    os.makedirs(os.path.join(home, "CorvioData"))
    sets = [s[4:].split("=", 1) for s in steps if s.startswith("set:")]
    for s in steps:
        if s.startswith("block:"):
            open(os.path.join(home, "CorvioData", s[6:]), "w").close()
    db = sqlite3.connect(os.path.join(home, "CorvioData", "corvio.db"))
    db.execute("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
    db.executemany("INSERT INTO settings VALUES (?, ?)", sets + [["auto_lyrics_online", "0"]])
    db.commit()
    db.close()
    os.environ.setdefault("CORVIO_TEST_MIC", "none")
    name = f"corvio-{os.getpid()}"
    desk = user.CreateDesktopW(name, None, None, 0, 0x10000000, None)
    assert desk, c.get_last_error()
    start, info = Startup(), Info()
    start.cb, start.desktop = c.sizeof(start), name
    line = subprocess.list2cmdline([os.path.join(home, os.path.basename(exe))] + song)

    def launch():
        ok = kernel.CreateProcessW(None, c.create_unicode_buffer(line), None, None, False,
                                   0x08000000, None, home, c.byref(start), c.byref(info))
        assert ok, c.get_last_error()

    launch()
    assert user.SetThreadDesktop(desk), c.get_last_error()
    try:
        end = time.time() + 30
        while not windows(desk) and time.time() < end:
            time.sleep(0.2)
        time.sleep(1.5)
        for s in steps:
            what, _, arg = s.partition(":")
            part = arg.split(",")
            if what == "key":
                h = next(x[1] for x in windows(desk) if x[0] == part[0])
                scan = user.MapVirtualKeyW(int(part[1]), 0) << 16 | 1
                user.PostMessageW(h, 0x100, int(part[1]), scan)
                time.sleep(0.1)
                user.PostMessageW(h, 0x101, int(part[1]), scan | 0xC0000000)
            elif what == "wait":
                time.sleep(float(arg))
            elif what == "list":
                print("  ".join(f"{n}{r}" for n, _, r in windows(desk)))
            elif what == "close":
                user.PostMessageW(next(x[1] for x in windows(desk) if x[0] == arg), 0x10, 0, 0)
            elif what == "minimise":
                user.ShowWindow(next(x[1] for x in windows(desk) if x[0] == arg), 6)
            elif what == "crash":
                kernel.TerminateProcess(info.process, 1)
                kernel.WaitForSingleObject(info.process, 5000)
                folder = os.path.join(home, "CorvioData", "Voices")
                print("after the crash:", *(f"{f[-4:]} {os.path.getsize(os.path.join(folder, f))}" for f in os.listdir(folder)))
                launch()
                end = time.time() + 30
                while not windows(desk) and time.time() < end:
                    time.sleep(0.2)
            elif what == "again":
                more, t = Info(), time.time()
                again = line if not arg else subprocess.list2cmdline([os.path.join(home, os.path.basename(exe)), arg])
                assert kernel.CreateProcessW(None, c.create_unicode_buffer(again), None, None, False,
                                             0x08000000, None, home, c.byref(start), c.byref(more))
                gone = kernel.WaitForSingleObject(more.process, 60000) == 0
                print(f"the second copy {'ended' if gone else 'is still there'} after {time.time() - t:.1f} s")
                if not gone:
                    kernel.TerminateProcess(more.process, 0)
                time.sleep(1.5)
                print("  ".join(f"{n} {'minimised' if user.IsIconic(h) else 'shown'}" for n, h, _ in windows(desk)))
            elif what == "cost":
                a, t = used(info.process), time.time()
                time.sleep(float(arg))
                print(f"{(used(info.process) - a) / (time.time() - t) * 100:.0f}% of a core")
            alive = kernel.WaitForSingleObject(info.process, 0)
            if alive == 0:
                print("the program ended by itself")
                return
    finally:
        kernel.TerminateProcess(info.process, 0)
        kernel.WaitForSingleObject(info.process, 5000)
        db = os.path.join(home, "CorvioData", "corvio.db")
        try:
            for row in sqlite3.connect(db).execute("SELECT key, value FROM settings WHERE key IN ('panes', 'last_song')"):
                print(*row)
            for row in sqlite3.connect(db).execute("SELECT file, name, start, stop FROM voices"):
                size = os.path.getsize(os.path.join(home, "CorvioData", "Voices", row[0]))
                print("voice", *row[1:], size, "bytes")
        except sqlite3.Error as e:
            print("settings:", e)
        voices = os.path.join(home, "CorvioData", "Voices")
        if os.path.isdir(voices):
            print(*(f"{f[-4:]} {os.path.getsize(os.path.join(voices, f))}" for f in os.listdir(voices)))
        shutil.rmtree(home, ignore_errors=True)


main()

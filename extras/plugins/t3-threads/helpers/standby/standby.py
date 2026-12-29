"""T3 Code's own server without its window, so the threads in Ardia work while the T3 app is closed.

Started on demand by the page server (gate/gate.py, POST /gate/wake) through the Windows task "Ardia T3 standby", so it belongs to
nobody's session. It uses the T3 app's own files and data, and only one server may do that at a time. So it
- does nothing while the T3 app or any other T3 server is running,
- steps aside the moment the T3 app is opened (the app waits about ten seconds for that). T3 carries working threads on by itself
  after such a change (Settings > Maintenance > Continue threads after restarts),
- stops when Ardia has been closed for ten minutes and no thread is working.
"""
import ctypes
import ctypes.wintypes as wt
import json
import os
import pathlib
import re
import subprocess
import sys
import time
import urllib.request

HOME = pathlib.Path(os.environ.get("STANDBY_HOME") or pathlib.Path.home() / ".t3")  # another folder only in tests
PORT = os.environ.get("STANDBY_PORT", "3773")
APP = os.environ.get("STANDBY_APP")  # tests: a program that plays the T3 app
BROWSER = os.environ.get("STANDBY_BROWSER", "Ardia.exe")
ALONE = float(os.environ.get("STANDBY_ALONE", "600"))  # seconds without Ardia
LOG = pathlib.Path(os.environ["LOCALAPPDATA"]) / "ardia-t3" / os.environ.get("STANDBY_LOG", "standby.log")
k = ctypes.windll.kernel32
k.CreateToolhelp32Snapshot.restype = k.OpenProcess.restype = wt.HANDLE


def note(text):
    with open(LOG, "a", encoding="utf8") as f:
        f.write(time.strftime("%m-%d %H:%M:%S ") + text + "\n")


class Entry(ctypes.Structure):
    _fields_ = [("size", wt.DWORD), ("usage", wt.DWORD), ("pid", wt.DWORD), ("heap", ctypes.c_size_t), ("module", wt.DWORD), ("threads", wt.DWORD),
                ("parent", wt.DWORD), ("base", ctypes.c_long), ("flags", wt.DWORD), ("name", ctypes.c_wchar * 260)]


def programs():
    """Every running program as pid -> name. Takes a few milliseconds and starts nothing."""
    snap, one, found = k.CreateToolhelp32Snapshot(2, 0), Entry(), {}
    one.size = ctypes.sizeof(Entry)
    more = k.Process32FirstW(wt.HANDLE(snap), ctypes.byref(one))
    while more:
        found[one.pid] = one.name
        more = k.Process32NextW(wt.HANDLE(snap), ctypes.byref(one))
    k.CloseHandle(wt.HANDLE(snap))
    return found


def command(pid):
    """The command line of a program, read from Windows ("" when it can't be read)."""
    h = k.OpenProcess(0x1000, False, pid)
    if not h:
        return ""
    try:
        size = wt.ULONG(0)
        ask = ctypes.windll.ntdll.NtQueryInformationProcess
        ask(wt.HANDLE(h), 60, None, 0, ctypes.byref(size))
        if not size.value:
            return ""
        room = ctypes.create_string_buffer(size.value)
        if ask(wt.HANDLE(h), 60, room, size, ctypes.byref(size)):
            return ""
        length = ctypes.cast(room, ctypes.POINTER(wt.USHORT))[0]
        at = ctypes.cast(room, ctypes.POINTER(ctypes.c_void_p))[1]
        return ctypes.wstring_at(at, length // 2)
    finally:
        k.CloseHandle(wt.HANDLE(h))


judged = {}


def app_open(running):
    """Is the T3 app itself open? Its helpers, its server and the t3 command are the same .exe, but always with something after it."""
    name = pathlib.Path(APP or program()[0]).name
    for pid in [p for p in judged if p not in running]:
        del judged[pid]
    for pid, called in running.items():
        if called == name and pid not in judged:
            rest = re.sub(r'^\s*("[^"]*"|\S+)', "", command(pid)).strip()
            judged[pid] = not re.search(r"--type=|\.m?js\b|\.cjs\b|--require|(^|\s)-e\s", rest)
    return any(judged.values())


def program():
    """T3's program and server script, from the t3 command the app itself keeps up to date."""
    return re.search(r'^"([^"]+)" "([^"]+)" %\*', (pathlib.Path.home() / ".t3/bin/t3.cmd").read_text(encoding="utf8"), re.M).groups()


def answers():
    try:
        return urllib.request.urlopen(f"http://127.0.0.1:{PORT}/.well-known/t3/environment", timeout=2).status == 200
    except OSError:
        return False


def working():
    """Is any thread working? Asked with the plugin's own token. If T3 can't say, yes, so nothing is ever cut off."""
    try:
        token = (LOG.parent / "token").read_text().strip()
        ask = urllib.request.Request(f"http://127.0.0.1:{PORT}/api/orchestration/shell", headers={"Authorization": f"Bearer {token}", "x-t3-orchestration-protocol": "2"})
        return any(t.get("activeRunId") for t in json.load(urllib.request.urlopen(ask, timeout=20))["threads"])
    except (OSError, ValueError, KeyError):
        return True


def stop(server):
    """The way the T3 app and T3's own service end it on Windows, where programs without a console can't be asked."""
    subprocess.run(["taskkill", "/F", "/T", "/PID", str(server.pid)], capture_output=True, creationflags=0x08000000)
    server.wait(10)


def main():
    if answers() or app_open(programs()):
        return note("not needed, T3 is running")
    exe, script = program()
    env = dict(os.environ, ELECTRON_RUN_AS_NODE="1", T3CODE_HOME=str(HOME))
    started = time.time()
    # Its words are thrown away: they hold a pairing code.
    server = subprocess.Popen([exe, script, "serve", "--mode", "desktop", "--host", "127.0.0.1", "--port", PORT, "--no-browser", str(pathlib.Path.home())],
                              env=env, cwd=pathlib.Path.home(), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=0x08000000)
    note(f"started, pid {server.pid}")
    ready, seen, checked = False, time.time(), 0.0
    while server.poll() is None:
        running = programs()
        if app_open(running):
            note("the T3 app was opened, stepping aside")
            then = time.time()
            stop(server)
            return note(f"stopped in {time.time() - then:.1f} s")
        if not ready and answers():
            ready = True
            note(f"ready after {time.time() - started:.1f} s")
        if BROWSER in running.values():
            seen = time.time()
        elif time.time() - seen > ALONE and time.time() - checked > 60:
            checked = time.time()
            if not working():
                note("Ardia is closed and nothing is working")
                return stop(server)
        time.sleep(0.5)
    note(f"T3's server ended by itself ({server.returncode})")


if __name__ == "__main__":
    LOG.parent.mkdir(exist_ok=True)
    try:
        main()
    except Exception as error:  # noqa: BLE001  (there is no window to see it in)
        note(f"failed: {type(error).__name__}: {error}")
        sys.exit(1)

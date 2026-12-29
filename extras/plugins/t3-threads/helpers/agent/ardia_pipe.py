"""One line to Ardia over its own control pipe. Used by the agents' tools (ardia_mcp.py) and the page server (gate/gate.py)."""
import ctypes
import json
import os
import pathlib
import threading
import time

DATA = pathlib.Path(os.environ.get("ARDIA_DATA_DIR") or pathlib.Path(os.environ["LOCALAPPDATA"]) / "Ardia")
CLOSED = "Ardia isn't open on this computer, so its tabs can't be used now. Don't start it yourself; use another way or tell the user."
READS = {"tabGroups.list", "tabs.snapshot", "tabs.list", "tabs.waitSettled", "tabs.screenshot", "tabs.hold"}
IDLE = 90  # seconds without a question before the line is given back. Ardia has only eight for everybody.


class Trouble(Exception):
    """Something to tell the agent in plain words."""


def exchange(pipe, line, number, out):
    try:
        pipe.write(line)
        got = b""
        while True:
            part = pipe.read(1 << 16)
            if not part:
                raise OSError("closed")
            got += part
            *whole, got = got.split(b"\n")
            for one in whole:
                answer = json.loads(one)
                if answer.get("id") == number:
                    out.append(answer)
                    return
    except (OSError, ValueError) as error:
        out.append(error)


def stop_reading(worker):
    """Ends a read that waits for an answer that isn't coming. Windows can't close the line while it is being read."""
    thread = ctypes.windll.kernel32.OpenThread(1, False, worker.native_id)
    if thread:
        ctypes.windll.kernel32.CancelSynchronousIo(thread)
        ctypes.windll.kernel32.CloseHandle(thread)
    worker.join(1)


class Ardia:
    def __init__(self):
        self.pipe, self.count, self.lock, self.idle = None, 0, threading.RLock(), None

    def connect(self):
        """Ardia keeps a few lines open, and each takes one program. Try them until one is free."""
        for _ in range(10):
            try:
                slots = [s for s in (DATA / "ardia.pipes").read_text().split() if len(s) == 32]
                names = [n for n in os.listdir("//./pipe/") if n.startswith("ardia-control-") and any(n.endswith(s) for s in slots)]
            except OSError:
                names = []
            if not names:
                raise Trouble(CLOSED)
            for name in names:
                try:
                    self.pipe = open("//./pipe/" + name, "r+b", buffering=0)
                    return
                except OSError:
                    continue
            time.sleep(0.2)
        raise Trouble("Every line to Ardia is taken right now. Try again in a moment.")

    def close(self):
        with self.lock:
            if self.idle:
                self.idle.cancel()
            pipe, self.pipe, self.idle = self.pipe, None, None
            if pipe:
                try:
                    pipe.close()
                except OSError:
                    pass

    def ask(self, method, wait=40, **params):
        with self.lock:
            if self.idle:
                self.idle.cancel()
            fresh = self.pipe is None
            if fresh:
                self.connect()
            self.count += 1
            out = []
            line = (json.dumps(dict(id=self.count, method=method, params=params)) + "\n").encode()
            worker = threading.Thread(target=exchange, args=(self.pipe, line, self.count, out), daemon=True)
            worker.start()
            worker.join(wait)
            late = worker.is_alive()
            if late:
                stop_reading(worker)
            if late or isinstance(out[0], Exception):
                self.close()  # never reuse a line that may still hold an old answer
                if not late and not fresh and method in READS:  # Ardia was restarted since: a look can safely be asked again
                    return self.ask(method, wait, **params)
                raise Trouble("Ardia didn't answer. It may have been closed; look at your tabs before you repeat an action.")
            self.idle = threading.Timer(IDLE, self.close)
            self.idle.daemon = True
            self.idle.start()
        answer = out[0]
        if "error" in answer:
            raise Trouble(str(answer["error"].get("message", answer["error"])))
        result = answer.get("result", answer)
        if isinstance(result, dict) and result.get("ok") is False:
            raise Trouble("Ardia couldn't do that: " + str(result.get("message") or result.get("error") or json.dumps(result))[:300])
        return result

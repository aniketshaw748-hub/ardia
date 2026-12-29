"""Serves a T3 Code web build of your choice to Ardia, on this computer only.

T3 Code gives browsers its stock page; a customised one is only loaded by the T3 app. So this hands out that build and passes
everything else (calls, live messages, attachments) on to T3 Code, which keeps doing its own sign-in. T3's sidebar is hidden,
because the threads are already in Ardia's.

Signing in: only the Ardia plugin knows the key in %LOCALAPPDATA%/ardia-t3/gate-key. It opens /gate/enter with it, and if that
browser isn't signed in to T3 Code yet, T3's own command makes it a one-time pass (then 30 days; it can use threads, files,
terminals and settings, but not manage devices). Label in T3's Settings > Sharing & access: "Ardia chat".

Who may use the rest: pages served from here. Any request that names another site as its origin is refused, and so is any request
that reached this address under another name (DNS rebinding).
"""
import asyncio
import hmac
import json
import os
import pathlib
import secrets
import subprocess
import sys
from urllib.parse import quote

import aiohttp
from aiohttp import web

sys.path.insert(0, str(pathlib.Path(__file__).parent.parent / "agent"))
from ardia_pipe import Ardia, Trouble  # noqa: E402

PORT = int(os.environ.get("GATE_PORT", "47824"))
ME = {f"127.0.0.1:{PORT}", f"localhost:{PORT}"}
HERE = pathlib.Path(__file__).parent
BUILD = pathlib.Path(os.environ.get("GATE_BUILD", str(HERE.parent / "chat")))
RUNTIME = pathlib.Path.home() / ".t3/userdata/server-runtime.json"
DEBUG = os.environ.get("GATE_DEBUG") == "1"
KEY = pathlib.Path(os.environ["LOCALAPPDATA"]) / "ardia-t3/gate-key"
T3 = pathlib.Path.home() / ".t3/bin/t3.cmd"
ARDIA = pathlib.Path(os.environ["LOCALAPPDATA"]) / "Programs/Ardia"
STANDBY = os.environ.get("GATE_STANDBY", "Ardia T3 standby")
SCOPES = ("orchestration:read", "orchestration:operate", "settings:write", "providers:manage", "preview:operate", "diagnostics:read",
          "terminal:read", "terminal:operate", "source-control:write", "filesystem:read", "filesystem:write")
FRESH = {"Cache-Control": "no-store", "X-Frame-Options": "DENY", "Referrer-Policy": "no-referrer"}
HOP = {"connection", "keep-alive", "transfer-encoding", "upgrade", "content-length", "host", "te", "trailer", "proxy-authorization", "proxy-authenticate"}
TYPES = {".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".html": "text/html", ".svg": "image/svg+xml", ".wasm": "application/wasm", ".json": "application/json", ".webmanifest": "application/manifest+json", ".woff2": "font/woff2"}


def upstream():
    """T3 Code's address now. It writes this file each time it starts, and the port can change."""
    try:
        return json.loads(RUNTIME.read_text(encoding="utf8"))["origin"]
    except (OSError, ValueError, KeyError):
        return "http://127.0.0.1:3773"


def allowed(request):
    if request.headers.get("Host") not in ME:
        return False
    origin = request.headers.get("Origin")
    if origin is not None and origin.removeprefix("http://") not in ME:
        return False
    return request.headers.get("Sec-Fetch-Site", "same-origin") in ("same-origin", "none") or request.headers.get("Sec-Fetch-Mode") == "navigate"


def passed_on(request, target):
    headers = {k: v for k, v in request.headers.items() if k.lower() not in HOP and not k.lower().startswith("sec-websocket")}
    if "Origin" in headers:
        headers["Origin"] = target
    if "Referer" in headers:
        headers["Referer"] = target + "/"
    return headers


def html(text):
    return web.Response(text=text, content_type="text/html", headers=FRESH)


def own_ardia():
    """Is the installed Ardia our own build? Its build numbers are Ardia's times 100 (scripts/own/release.py in the fork)."""
    try:
        return json.loads((ARDIA / "Ardia.build.json").read_text())["build"] >= 1_000_000 or int((ARDIA / "own-build.txt").read_text().split()[0]) == (ARDIA / "ArdiaApp.dll").stat().st_size
    except (OSError, ValueError, IndexError, KeyError):
        return False


def page():
    """The build's one page, with Ardia's few lines put in front."""
    ours = f"<style>{(HERE / 'ardia.css').read_text(encoding='utf8')}</style><script>const OWN_ARDIA = {json.dumps(own_ardia())}; const LOOK = {(HERE / 'look.json').read_text(encoding='utf8')};{(HERE / 'ardia.js').read_text(encoding='utf8')}</script>"
    return html((BUILD / "index.html").read_text(encoding="utf8").replace("<head>", "<head>" + ours, 1))


def note(text):
    return html("<!doctype html><meta charset=utf-8><title>T3 Code</title><meta http-equiv=refresh content=1>"
                f'<body style="margin:0;height:100vh;display:grid;place-items:center;background:#171717;color:#c9c9cd;font:15px system-ui">{text}')


def key():
    if not KEY.exists():
        KEY.parent.mkdir(parents=True, exist_ok=True)
        KEY.write_text(secrets.token_urlsafe(32))
    return KEY.read_text().strip()


def new_pass():
    """A one-time pass from T3's own command, good for ten minutes."""
    args = ["cmd", "/c", str(T3), "auth", "pairing", "create", "--ttl", "10m", "--label", "Ardia chat", "--json"]
    for scope in SCOPES:
        args += ["--scope", scope]
    out = subprocess.run(args, capture_output=True, text=True, timeout=40, creationflags=0x08000000).stdout
    return json.loads(out[out.index("{"):])["credential"]


async def enter(request, target):
    """The plugin's way in: signs this browser in if it has to, then goes to the thread."""
    to = request.query.get("to", "/")
    if not hmac.compare_digest(request.query.get("key", ""), key()) or not to.startswith("/") or to.startswith("//"):
        return web.Response(status=403, text="not allowed")
    try:
        async with request.app["http"].get(target + "/api/auth/session", headers={"Cookie": request.headers.get("Cookie", ""), "Accept-Encoding": "identity"}, timeout=aiohttp.ClientTimeout(total=10)) as got:
            known = (await got.json()).get("authenticated") is True
    except (aiohttp.ClientError, asyncio.TimeoutError):
        return note("Starting T3 Code")
    # The page is swapped, not redirected to, so the address with the key in it never stays in the history.
    go = to
    if not known:
        try:
            go = f"/pair#token={quote(await asyncio.to_thread(new_pass))}"
        except (ValueError, KeyError, OSError, subprocess.TimeoutExpired):
            return note("T3 Code didn't let this browser in. Trying again.")
    safe = [json.dumps(v).replace("<", chr(92) + "u003c") for v in (to, go)]
    return html(f"<!doctype html><script>sessionStorage.setItem('ardia-to', {safe[0]}); location.replace({safe[1]})</script>")


async def take(request):
    """A tab out of its agent's group and into the user's own. Ardia doesn't let a plugin move tabs, but it lets this."""
    if not hmac.compare_digest(request.query.get("key", ""), key()):
        return web.Response(status=403, text="not allowed")
    ardia = Ardia()
    try:
        await asyncio.to_thread(ardia.ask, "apply", wait=8, ops=[dict(op="tab.move", tabs=[request.query.get("tab", "")], group=None)])
    except Trouble as why:
        return web.Response(status=502, text=str(why))
    finally:
        ardia.close()
    return web.json_response({"ok": True})


async def wake(request):
    """T3 without its window (standby/standby.py), as a Windows task of its own so it outlives this server."""
    if not hmac.compare_digest(request.query.get("key", ""), key()):
        return web.Response(status=403, text="not allowed")
    done = await asyncio.to_thread(subprocess.run, ["schtasks", "/Run", "/TN", STANDBY], capture_output=True, text=True, creationflags=0x08000000)
    return web.json_response({"ok": done.returncode == 0}, status=200 if done.returncode == 0 else 502)


async def socket(request, target):
    down = web.WebSocketResponse(max_msg_size=0, heartbeat=30, compress=False)
    protocols = [p.strip() for p in request.headers.get("Sec-WebSocket-Protocol", "").split(",") if p.strip()]
    async with request.app["http"].ws_connect(target.replace("http", "ws", 1) + str(request.rel_url), headers=passed_on(request, target), protocols=protocols, max_msg_size=0, heartbeat=30) as up:
        await down.prepare(request)

        async def carry(source, to):
            async for m in source:
                if m.type == aiohttp.WSMsgType.TEXT:
                    await to.send_str(m.data)
                elif m.type == aiohttp.WSMsgType.BINARY:
                    await to.send_bytes(m.data)
            await to.close()

        done, rest = await asyncio.wait([asyncio.create_task(carry(down, up)), asyncio.create_task(carry(up, down))], return_when=asyncio.FIRST_COMPLETED)
        for task in rest:
            task.cancel()
    return down


async def handle(request):
    if not allowed(request):
        return web.Response(status=403, text="not allowed")
    path = request.path
    if path == "/gate/health":
        return web.json_response({"ok": (BUILD / "index.html").exists(), "t3": upstream().removeprefix("http://"), "own": own_ardia()})
    target = upstream()
    if path == "/gate/enter":
        return await enter(request, target)
    if path == "/gate/take" and request.method == "POST":
        return await take(request)
    if path == "/gate/wake" and request.method == "POST":
        return await wake(request)
    try:
        if request.headers.get("Upgrade", "").lower() == "websocket":
            return await socket(request, target)
        if request.method in ("GET", "HEAD") and not path.startswith(("/api/", "/ws", "/.well-known/")):
            file = (BUILD / path.lstrip("/")).resolve()
            if path != "/" and file.is_file() and file.is_relative_to(BUILD.resolve()) and file.name != "index.html":
                kind = TYPES.get(file.suffix)
                return web.FileResponse(file, headers={"Cache-Control": "public, max-age=31536000, immutable" if path.startswith("/assets/") else "no-cache", **({"Content-Type": kind} if kind else {})})
            if request.headers.get("Sec-Fetch-Mode") == "navigate" or "text/html" in request.headers.get("Accept", ""):
                return page()
        async with request.app["http"].request(request.method, target + str(request.rel_url), headers=passed_on(request, target), data=request.content if request.can_read_body else None, allow_redirects=False) as got:
            if DEBUG and got.status >= 400:
                print(got.status, request.method, path, flush=True)
            out = web.StreamResponse(status=got.status)
            for k, v in got.headers.items():
                if k.lower() not in HOP and not k.lower().startswith("access-control-"):
                    out.headers.add(k, v)
            await out.prepare(request)
            async for part in got.content.iter_chunked(65536):
                await out.write(part)
            await out.write_eof()
            return out
    except (aiohttp.ClientConnectorError, aiohttp.WSServerHandshakeError, asyncio.TimeoutError) as error:
        return web.Response(status=502, text=f"T3 Code isn't answering ({type(error).__name__})")


async def app():
    a = web.Application(client_max_size=0)
    a.router.add_route("*", "/{path:.*}", handle)

    async def client(a):
        a["http"] = aiohttp.ClientSession(auto_decompress=False, timeout=aiohttp.ClientTimeout(total=None, connect=10, sock_read=300))
        yield
        await a["http"].close()

    a.cleanup_ctx.append(client)
    return a


if __name__ == "__main__":
    if sys.stdout is None:  # started by pythonw
        sys.stdout = sys.stderr = open(os.devnull, "w")
    key()
    web.run_app(app(), host="127.0.0.1", port=PORT, print=None, access_log=None)

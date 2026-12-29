"""This fork's Windows releases: one setup file, and the signed file that installed copies read to update themselves.

  release.py make <number> --base DIR [--fast]   setup and update files in output/own-<version>-<number>, from the last `build_own.py final`
  release.py check <number>                      reads them back the way an installed copy does
  release.py publish <number> --notes FILE       tag, release and files on GitHub

DIR is an unpacked Ardia of the version in version.env (an installed one will do): engine and resources are Ardia's own, unchanged. Only
ArdiaApp.dll, the update key and the build number are ours. Build numbers are Ardia's times 100 plus ours, so they always grow.
The private key is in %LOCALAPPDATA%/ardia-own/update-key.pem and never leaves this computer."""
import argparse, getpass, hashlib, json, os, pathlib, re, shutil, subprocess, sys
from cryptography.hazmat.primitives import serialization
R = pathlib.Path(__file__).resolve().parents[2]; HERE = pathlib.Path(__file__).parent; REPO = "aniketshaw748-hub/ardia"
MAGIC = b"ardia-windows-update 1\n"; KEY = pathlib.Path(os.environ["LOCALAPPDATA"]) / "ardia-own/update-key.pem"; HIDDEN = 0x08000000
VERSION = re.search(r"ARDIA_VERSION=(\S+)", (R / "version.env").read_text())[1]
LEAVE = ("unins*", "*.stock.dll", "own-build.txt", "debug.log", "Ardia.test-build", "ardia-gpui-files.txt", "Ardia.ico")
def names(number): tag = f"own-{VERSION}-{number}"; return tag, R / "output" / tag, f"Ardia-{VERSION}-{tag.split('-')[0]}-{number}-windows-x64-setup.exe"
def app_dll():
    """Our build without the Windows user name. Rust writes the build computer's folders into it, for its error messages; the name is
    swapped for one of the same length, so nothing moves in the file."""
    data = (R / "target-final/x86_64-pc-windows-msvc/own/ardia_app_host.dll").read_bytes(); size = len(data); me = getpass.getuser(); other = "builder".ljust(len(me), "x")[: len(me)]
    for enc in ("utf8", "utf-16le"):
        for slash in ("\\", "/"): data = data.replace(f"Users{slash}{me}".encode(enc), f"Users{slash}{other}".encode(enc))
        if me.encode(enc) in data.replace(REPO.split("/")[0].encode(enc), b""): sys.exit("the user name is still in the DLL; look before it goes out")
    assert len(data) == size; return data
def make(number, base, fast):
    tag, out, setup = names(number); shutil.rmtree(out, ignore_errors=True); stage = out / "stage"; shutil.copytree(base, stage, ignore=shutil.ignore_patterns(*LEAVE))
    was = json.loads((stage / "Ardia.build.json").read_text())
    if was["version"] != VERSION or was["cpu"] != "x64" or was["build"] >= 1_000_000: sys.exit(f"{base} is not Ardia's own {VERSION} for x64: {was}")
    build = was["build"] * 100 + number; (stage / "Ardia.build.json").write_text(json.dumps(dict(was, build=build), separators=(",", ":")))
    (stage / "ArdiaApp.dll").write_bytes(app_dll()); shutil.copy2(HERE / "windows-update.pem", stage / "windows-update.pem")
    r = subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(R / "scripts/windows/make-installer.ps1"), "-Source", str(stage), "-Out", str(out), "-Cpu", "x64", "-Version", VERSION, *(["-FastCompression"] if fast else [])], creationflags=HIDDEN | 0x4000, capture_output=True, text=True); print(r.stdout[-600:], r.stderr[-900:])
    if r.returncode: sys.exit("no installer")
    (out / "Ardia-Setup-x64.exe").replace(out / setup); shutil.rmtree(stage); data = (out / setup).read_bytes()
    manifest = (json.dumps(dict(version=VERSION, build=build, x64=dict(url=f"https://github.com/{REPO}/releases/download/{tag}/{setup}", sha256=hashlib.sha256(data).hexdigest(), bytes=len(data)))) + "\n").encode()
    envelope = MAGIC + serialization.load_pem_private_key(KEY.read_bytes(), None).sign(manifest) + manifest
    for channel in ("stable", "nightly"): (out / f"windows-update-{channel}.feed").write_bytes(envelope)  # both of Ardia's channels get the same
    print(setup, round(len(data) / 1e6), "MB, build", build); check(number)
def check(number):
    tag, out, setup = names(number); public = serialization.load_pem_public_key((HERE / "windows-update.pem").read_bytes())
    for channel in ("stable", "nightly"):
        got = (out / f"windows-update-{channel}.feed").read_bytes(); assert got.startswith(MAGIC); sig, manifest = got[len(MAGIC):][:64], got[len(MAGIC) + 64:]; public.verify(sig, manifest); m = json.loads(manifest)["x64"]
        data = (out / setup).read_bytes(); assert m["bytes"] == len(data) and m["sha256"] == hashlib.sha256(data).hexdigest() and m["url"].endswith(f"/{tag}/{setup}")
    print("update files fit the setup and the key")
def publish(number, notes):
    tag, out, setup = names(number); check(number); run = lambda *a: subprocess.run(a, cwd=R, check=True, creationflags=HIDDEN)
    if subprocess.run(["git", "status", "--porcelain"], cwd=R, capture_output=True, text=True, creationflags=HIDDEN).stdout.strip(): sys.exit("commit first: the tag is the source of what goes out")
    run("git", "push", "-q", "fork", "own"); run("git", "tag", tag); run("git", "push", "-q", "fork", tag)
    run("gh", "release", "create", tag, str(out / setup), str(out / "windows-update-stable.feed"), str(out / "windows-update-nightly.feed"), "-R", REPO, "--verify-tag", "--latest", "--title", f"Ardia {VERSION}, my build {number} (Windows x64)", "--notes-file", notes)
if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("do", choices=("make", "check", "publish")); p.add_argument("number", type=int); p.add_argument("--base"); p.add_argument("--fast", action="store_true"); p.add_argument("--notes"); a = p.parse_args()
    make(a.number, a.base, a.fast) if a.do == "make" else check(a.number) if a.do == "check" else publish(a.number, a.notes)

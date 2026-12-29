"""Makes the release zip from the last `build_own.py final` build. scripts/own/pack.py <number> -> output/ardia-own-<version>-<number>-windows-x64.zip

Rust writes the build computer's folders into the DLL (for its error messages). The Windows user name in them is swapped for
one of the same length, so nothing moves in the file."""
import getpass, hashlib, pathlib, re, sys, zipfile
R = pathlib.Path(__file__).resolve().parents[2]; HERE = pathlib.Path(__file__).parent
version = re.search(r"ARDIA_VERSION=(\S+)", (R / "version.env").read_text())[1]; number = sys.argv[1]
data = (R / "target-final/x86_64-pc-windows-msvc/own/ardia_app_host.dll").read_bytes(); size = len(data); me = getpass.getuser(); other = "builder".ljust(len(me), "x")[: len(me)]
for enc in ("utf8", "utf-16le"):
    for slash in ("\\", "/"): data = data.replace(f"Users{slash}{me}".encode(enc), f"Users{slash}{other}".encode(enc))
assert len(data) == size
left = [e for e in ("utf8", "utf-16le") if me.encode(e) in data]
if left: sys.exit(f"the user name is still in the DLL ({left}); look before it goes out")
out = R / "output"; out.mkdir(exist_ok=True); name = f"ardia-own-{version}-{number}-windows-x64"; (out / "ArdiaApp.dll").write_bytes(data)
run = '@echo off\r\npowershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"{}\r\npause\r\n'
read = f"""Unofficial build of Ardia {version} for Windows x64, from https://github.com/aniketshaw748-hub/ardia (tag own-{version}-{number}).
Not made or supported by the Ardia team.

1. Install Ardia {version} from https://ardia.dev/downloads/ and close it.
2. Unpack this zip and run Install.cmd.
3. To go back to the original, close Ardia and run Remove.cmd.

An Ardia update puts the original back by itself.
Licence: GPLv3 (LICENSE), Ardia's own source files Apache 2.0. See NOTICE. No warranty.
""".replace("\n", "\r\n")
with zipfile.ZipFile(out / f"{name}.zip", "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    z.writestr("ArdiaApp.dll", data); z.write(HERE / "install.ps1", "install.ps1"); z.writestr("Install.cmd", run.format("")); z.writestr("Remove.cmd", run.format(" -Remove")); z.writestr("README.txt", read)
    for f in ("LICENSE", "LICENSE.Apache-2.0", "NOTICE"): z.write(R / f, f)
digest = hashlib.sha256((out / f"{name}.zip").read_bytes()).hexdigest(); (out / f"{name}.zip.sha256").write_text(f"{digest}  {name}.zip\n", newline="\n"); print(name, round((out / f"{name}.zip").stat().st_size / 1e6), "MB", digest)

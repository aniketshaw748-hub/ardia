"""Builds ArdiaApp.dll for this fork, out of the way: low priority, few jobs. build_own.py [quick|final] [jobs]
quick = no link-time optimisation, for trying things. final = the release build: small, with the drawing crates at opt-level 3, and AVX2 (any Intel or AMD chip from about 2015 on)."""
import os, pathlib, subprocess, sys, time
kind = sys.argv[1] if len(sys.argv) > 1 else "quick"
jobs = sys.argv[2] if len(sys.argv) > 2 else "5"
profile = {"quick": "ci-package", "final": "own"}[kind]
here = pathlib.Path(__file__).parent; VERSION = next(l.split("=")[1].strip() for l in (here / "version.env").read_text().splitlines() if l.startswith("ARDIA_VERSION="))
t = time.time()
with open(here / f"build_{kind}.log", "w", encoding="utf8") as log:
    code = subprocess.run(["cargo", "build", "--locked", "--profile", profile, "-p", "ardia-app-host", "--target", "x86_64-pc-windows-msvc", "-j", jobs, *(["--target-dir", "target-final"] if kind == "final" else [])], cwd=here,
                          env=dict(os.environ, **({"RUSTFLAGS": "-C target-cpu=x86-64-v3"} if kind == "final" else {}), ARDIA_RELEASE_VERSION=VERSION, CARGO_TERM_COLOR="never", CARGO_TERM_PROGRESS_WHEN="never"), stdout=log, stderr=subprocess.STDOUT,
                          creationflags=0x4000 | 0x08000000).returncode
dll = here / f"{'target-final' if kind == 'final' else 'target'}/x86_64-pc-windows-msvc/{profile}/ardia_app_host.dll"
print("exit", code, "|", round((time.time() - t) / 60, 1), "min |", f"{dll.stat().st_size / 1e6:.0f} MB" if dll.exists() else "no dll")
sys.exit(code)

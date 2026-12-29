<h1 align="center">Ardia, my build</h1>

<p align="center">
  An unofficial fork of <a href="https://github.com/ardia-browser/ardia">Ardia</a>, the open-source Chromium browser, for Windows.<br>
  Not made or supported by the Ardia team.
</p>

<p align="center"><strong><a href="https://github.com/aniketshaw748-hub/ardia/releases/latest">Download for Windows x64</a></strong></p>

![A search: the bar sends out a ripple in its own shape, glides to the top, and the results grow out of it](assets/own/ripple.png)

## What's different

- **Searches and links open in one move.** The search bar glides to where the results page has its own bar, sends out a dithered
  ripple in its shape, and the page grows out of it. Links do the same from where you clicked. No white flash in between.
- **Window buttons under the page.** Rest the pointer in the top right corner and the page peels back in its own colour, with
  minimise, maximise and close lying under it. Over something you can click, like a site's account button, it stays shut.
- **Touchpad and mouse gestures on Windows.** Two fingers left to right goes back, right to left goes forward; keep them down for a
  list of earlier pages. Hold the right mouse button and draw to go back, reload, close or open tabs.
- **Pinned tabs keep their site.** Another address typed over a pinned tab opens in a new tab.
- **A cross that clears the search bar.**
- **The app icon you pick reaches the taskbar**, and there are four new ones.
- **T3 Code threads in the sidebar**, as a [plugin](extras/plugins/t3-threads) (source only, set up by hand).

![The page peels back from the corner and shows the window buttons](assets/own/peel.png)

<p>
  <img width="55%" src="assets/own/icons.png" alt="The app icon picker with the new icons">
  <img width="43%" src="assets/own/cross.png" alt="The search bar with a cross to clear it">
</p>

## Install

1. Download the setup file from [Releases](https://github.com/aniketshaw748-hub/ardia/releases/latest) and run it. If you have Ardia
   already, close it first; your profile, tabs and passwords stay.
2. That's it. New builds from here arrive by themselves and go in when you close the browser.

To go back, install [the original](https://ardia.dev/downloads/) over it.

It is for Windows x64 and needs a processor with AVX2 (most from about 2015 on). The setup isn't signed, so Windows may ask before it
runs. Usage and crash reports are off in this build: they would go to the Ardia team, who didn't make it.

Something broken here? [Open an issue in this fork](https://github.com/aniketshaw748-hub/ardia/issues), not with the Ardia team.

## Build it

`python build_own.py final`, then `python scripts/own/release.py make 2 --base <an unpacked Ardia>`. The changes are the commits on top
of the tag `v0.2.53`.

---

*Ardia's own README follows.*

<p align="center">
  <img src="apps/site/src/assets/app-icon.png" width="96" height="96" alt="">
</p>

<h1 align="center">Ardia</h1>

<p align="center">
  Room to browse.<br>
  An open-source Chromium browser with a collapsible sidebar, split views and built-in uBlock Origin.
</p>

<p align="center">
  <strong><a href="https://ardia.dev/downloads/">Download Ardia</a></strong> ·
  <a href="https://ardia.dev/arc/">Move from Arc</a> ·
  <a href="https://ardia.dev/cli/">CLI</a> ·
  <a href="https://ardia.dev/benchmarks/">Benchmarks</a> ·
  <a href="https://ardia.dev/release-notes/">Release notes</a> ·
  <a href="https://discord.gg/TdhuXrbcA6">Discord</a>
</p>

![Ardia with pinned tabs in the sidebar and Wikipedia open to The Hay Wain](apps/site/src/assets/shots/window.webp)

## Install

| Platform | Downloads |
| --- | --- |
| macOS 14+ | [Download Ardia 0.2.52](https://github.com/ardia-browser/ardia/releases/download/v0.2.52/Ardia-0.2.52.dmg) (Apple Silicon, 196 MB DMG) · [Intel](https://ardia.dev/downloads/) · [Nightly](https://ardia.dev/nightly) |
| Windows | [x64 and Arm64 installers](https://ardia.dev/downloads/) |
| Linux | [Packages and install commands for x86-64 and Arm64](https://ardia.dev/docs/linux) · [NixOS](nix/README.md) |
| iPhone | [TestFlight](https://testflight.apple.com/join/yXHasDmr) |
| Android | [APK](https://ardia.dev/downloads/) |

## On desktop

Pin your everyday tabs, keep work and personal profiles separate, and drag a tab onto the page to open up to three panes.
Switch tabs during a video and it floats into the corner. Install extensions from the Chrome Web Store.

<p>
  <img width="49%" src="apps/site/src/assets/shots/split.webp" alt="MDN and Wikipedia open side by side">
  <img width="49%" src="apps/site/src/assets/shots/pip.webp" alt="A video playing over a Wikipedia article in Picture in Picture">
</p>

## Build it yourself

The desktop app uses Rust and GPUI. Builds fetch a matching [ArdiaCore engine](.agents/guides/engine.md). Engine changes build on Engine CI.
Install the [pinned Rust toolchain](rust-toolchain.toml) with rustup, plus Node 24 and pnpm 12.
For a local macOS build, install Xcode 26+ and run these commands from the repository root.

```sh
pnpm install
scripts/build-gpui-macos.sh --out build
open -g -n --env ARDIA_BACKGROUND=1 --env ARDIA_DATA_DIR="$(mktemp -d "$HOME/.ardia.XXXXXX")" build/Ardia.app
```

This starts a hidden instance with a fresh profile. Run `scripts/gpui-checks.sh` for desktop checks and
`pnpm typecheck` and `pnpm test` for the workspace.

[Contributing](CONTRIBUTING.md) · [Desktop UI preview](CONTRIBUTING.md#preview-a-rust-desktop-view) · [iPhone](apps/iphone/AGENTS.md) · [Android](apps/android/README.md) · [Website](apps/site/README.md)

## Sponsors

[Blacksmith](https://www.blacksmith.sh) runs our heaviest CI builds. Thanks to our [monthly donors](https://ardia.dev/#sponsors). [Support Ardia](https://ardia.dev/donate/)

<a href="https://www.greptile.com/?utm_source=oss_badge&utm_medium=readme&utm_campaign=greptile_for_open_source"><img src="https://www.greptile.com/badge.svg" alt="Greptile reviews pull requests"></a>

## License

Ardia ships under [GPLv3](LICENSE). Ardia’s own source files use [Apache 2.0](LICENSE.Apache-2.0).
See [NOTICE](NOTICE) for Chromium, uBlock Origin and other third-party licenses.

<p align="center">
  <a href="./README.md">简体中文</a> · <b>English</b>
</p>

<p align="center">
  <img src="./assets/readme/hero.en.svg" width="100%" alt="Jsonic: a low-memory, low-CPU JSON viewer and formatter for huge files, built with Rust and Tauri 2. It reads a layer only when you expand it.">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="License: Apache-2.0">
  <img src="https://img.shields.io/badge/version-0.5.0-orange" alt="Version 0.5.0">
  <img src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-blue" alt="Platforms: macOS, Windows and Linux">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%C2%B7%20Tauri%202-orange" alt="Built with Rust and Tauri 2">
</p>

![Jsonic interface preview (dark theme, sample data, English UI): request groups and Settings on the left sidebar; equal-width tabs and a single-row toolbar on top with Format, Unescape, Minify, Collapse, Expand, Copy, Send request, Save request and the search box; the input pane on the left and the expanded JSON tree on the right showing both match highlights and the bordered current match; the bottom status bar aligns with the sidebar footer and shows search progress, file name and size](./assets/readme/screenshot-dark.en.png)

## What it is

Jsonic is a desktop JSON viewer and formatter. Paste some JSON, drop in a file, or send a request, and it shows the result as a tree with search, folding, copying and minifying. The UI is available in English and Simplified Chinese.

It is built for **huge files**. Most tools parse the whole file into a tree and keep it in memory. Jsonic does not: the file stays on disk, and a layer is read only when you expand it.

## Measured results

Measured on macOS on an Apple M1 Pro (10 cores, 32 GB RAM) on 2026-11-29 with the current code, with the file already in the system cache. A different machine, or a file that is still on disk, will give different numbers.

| Scenario | Result |
| --- | --- |
| Open a 2 GB file (first screen, 200 rows) | 0.06 ms, 30 KB read |
| Memory for the whole app (UI included) | About 90 MB idle; about 111 MB after opening a 2 GB file and showing the first screen |
| Read through a 2 GB file | About 4.0 s |
| Format a 2 GB file to disk | About 5.3 s |
| macOS installer | 2.65 MB |

The extra 21 MB or so after opening a file is in the UI process and corresponds to the nodes that are expanded on screen. The Rust process stays at 31 MB and does not change after reading the whole file.

One thing is easy to misread: the resident memory (RSS) reported by tools such as `ps` will be close to the file size. Those are file pages mapped in by the system. The system reclaims them when memory is short, so they do not crowd out other programs. What the app actually holds is the physical footprint, which is what "memory for the whole app" in the table measures.

Memory is measured with `scripts/measure_app_memory.sh`. Throughput is measured with the benchmarks under `crates/jsonic-core/examples/`.

## Why it uses so little memory

<img src="./assets/readme/how-it-works.en.svg" width="100%" alt="Three steps: the file stays on disk and is never loaded whole; it is scanned as you expand, and a child container is located as soon as it opens; the UI fetches 200 rows per page and renders only what is visible.">

At the core is a read-only JSON scanner in [crates/jsonic-core](crates/jsonic-core). It works directly on a memory-mapped file, so the file never has to be read into memory first, and it does not build a full data structure for every node. As soon as a child container opens, the scanner can report where that container is, so walking from the root to a deeply nested layer does not require scanning the outer layers.

## Features

- **One input area**: paste JSON, escaped JSON, a curl command or an http(s) URL, all in the same place. "Format", "Unescape", "Send request" and "Save request" all work on the content of the input area.
- **Format**: expand the JSON in the input area into a tree. Multi-level escaped JSON wrapped in a string is unescaped automatically (up to 5 layers). In the single-line view, clicking it returns to the tree.
- **Unescape**: only peel the escaped JSON wrapped in a string out of the input area, and put the result back into the input area without expanding it. Click "Format" to expand it into a tree.
- **Send requests**: if the input area holds an http(s) URL it is sent as a GET; if it holds a curl command it is sent as the command says. Both use "Send request". Non-GET requests ask for confirmation first. The response is streamed to a file as it downloads, so it takes no memory. Redirects are always followed.
- **Save requests**: requests can be saved in groups. Click a saved request in the sidebar to put its URL or curl command back into the input area. Nothing is sent until you click "Send request".
- **Load on demand**: the tree fetches 200 rows per page and loads the next page when you scroll to the bottom. "Expand" opens one more level each time and stops with a notice once the total passes 200,000 nodes.
- **Fold**: click the plus or minus box in front of an object or array to expand or collapse it. "Collapse" folds everything and scrolls back to the top. For a container with more than one page of children, the closing bracket appears only after every page has been fetched.
- **Search**: search by literal, regex, or case-insensitively. Enter or "Next" jumps to the next match; Shift+Enter or "Previous" jumps to the previous one. Collapsed content is searchable too, and the path to the match expands automatically; the current match uses a soft tint and accent outline so syntax colors remain legible. After you change the query or the search options, "Previous" and "Next" run a new search with the new settings.
- **Minify**: switch the result area to a single-line view. Nothing goes to the clipboard. The single-line view previews only the first 64 KB.
- **Copy**: write the formatted JSON to the clipboard. In the single-line view it copies the complete single-line result instead. Results up to 50 MB go to the clipboard; larger ones are saved to a file only.
- **Copy one node**: rest the mouse on the row of an object or array for 1 second and a "Copy" button appears at the end of the row. Click it to copy that node's complete JSON. You do not need to expand it first.
- **UI**: English / Simplified Chinese switch, multiple tabs (with per-tab status messages, `⌘N` / `Ctrl+N` to open a new tab, `⌘W` / `Ctrl+W` to close the current tab, and a context menu to close tabs in bulk), dark / light / follow system (with native window title bar sync), 5 accent colors, a draggable splitter, and the last window size is remembered. On launch, it checks GitHub for newer releases and highlights updates in Settings, alongside the version number and project homepage.

## Install

Download the installer from [Releases](https://github.com/tangwan/Jsonic/releases/latest):

- **macOS**: `*_aarch64.dmg` for Apple Silicon, or `*_x64.dmg` for Intel Macs.
- **Windows**: the `.msi` or `.exe` installer.
- **Linux (x86_64)**: `.deb` (Debian / Ubuntu), `.rpm` (Fedora / RHEL), or `.AppImage` (universal; mark executable and run directly).

The macOS and Windows installers are not signed, so both systems block the first launch:

- macOS: after dragging Jsonic into Applications, run `xattr -dr com.apple.quarantine /Applications/Jsonic.app` in Terminal to clear the quarantine attribute, then open it normally.
- Windows: when "Windows protected your PC" appears, click "More info" and then "Run anyway".
- Linux AppImage: run `chmod +x Jsonic_*.AppImage` first, then launch it.

## Build from source

**Prerequisites**: install [Rust](https://rustup.rs/) and [Node.js](https://nodejs.org/) (npm is included). macOS needs the Xcode command line tools. Windows needs Visual Studio C++ build tools and WebView2. Linux (Debian / Ubuntu) needs Tauri 2 build dependencies such as `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`, `libxdo-dev`, and `libssl-dev`.

```bash
git clone https://github.com/tangwan/Jsonic.git
cd Jsonic

./build.sh
./start.sh
```

`build.sh` checks the toolchain, runs the tests, then builds and packages the app. `start.sh` starts it in development mode with automatic reload after code changes.

On Windows, double-click `build.bat` and `start.bat` instead. They do the same thing.

After packaging, installers are placed under `target/release/bundle/` by format (`dmg/` on macOS, `msi/` and `nsis/` on Windows, and `deb/`, `rpm/`, `appimage/` on Linux). Run the `.sh` scripts from a terminal; double-clicking opens them in an editor.

## Known limitations

Here is what you should know before using it:

- **View only, no editing.** After changing JSON you have to reopen it.
- **Search navigation is slow on huge files.** The search itself reads through the whole file, and then every jump to a match has to locate it again. The further down the target is, the slower it gets.
- **A match on a delimiter has no row to jump to.** A match on a bracket, comma or colon shows "no tree node" and you press "Next" to move on.
- **Some error messages are Chinese only in the English UI.** JSON syntax errors and request failures come from the lower layers, which currently have Chinese messages only.
- **Copy one node works for objects and arrays only.** Rows for strings, numbers, booleans and null have no copy button. If a single node formats to more than 50 MB, it fails instead of being saved to a file.
- **Loaded parts stay in memory.** Loading on demand avoids reading the whole file, but expanded nodes stay in the UI process until the tab is closed. The 200,000-node limit on "Expand" exists to keep a single tab from using too much memory.
- **Saved requests are stored in plain text.** Auth headers in a saved curl command are kept as-is in a local config file.
- **Not measured**: cold reads when the file is not in the system cache, and behavior on machines with fewer cores.

## Project layout

- `crates/jsonic-core/`: read-only scanning, formatting, search and unescaping. Pure Rust, no UI dependency
- `crates/jsonic-net/`: parsing curl commands and sending HTTP requests
- `src-tauri/`: the desktop app and the commands the UI calls
- `src/`: the Vue 3 UI
- `scripts/`: build scripts and the memory measurement script
- `assets/readme/`: images for the READMEs

Run the tests: `cargo test --workspace` covers the core library, and `npm test` covers the UI logic that does not depend on the window.

```bash
cargo test --workspace
npm test
```

## License

[Apache-2.0](LICENSE)

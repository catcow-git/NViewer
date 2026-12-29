# NViewer

*Lire en [Français](Readme.fr.md)*

Local photo viewer with catalog and Timeline. Designed to be simple, lightweight, and fast.  
No AI, no image editing, and no file deletion.  
Windows application built with Tauri 2 and Rust, available as a portable executable or installer.  
Supported formats: JPEG, PNG, GIF, WebP, BMP (no RAW or HEIC).

<img width="1905" height="708" alt="cap4" src="https://github.com/user-attachments/assets/5e2aa1e9-2f15-4b71-aa9f-ac4f31ccdcae" />

## Features

- **Catalog:** Photos are neither copied nor modified; the catalog only stores the paths of tracked folders and re-reads files at each launch.
- **Gallery View:** One tile per folder with a cover thumbnail, folder-to-folder navigation via double-click.
- **Full Directory Tree:** Complete subfolder hierarchy in the sidebar with file counters.
- **Timeline View:** All photos grouped by year, month, and day, featuring a quick-jump month summary column.
- **Viewer:** Scroll-wheel zoom centered on cursor (1× to 800%), double-click to toggle fit-to-screen ↔ actual size (100%), pan zoomed images with drag, percentage indicator, keyboard arrow navigation, fullscreen (`F` key).
- **Details bar** (camera, lens, ISO, focal length, exposure).
- **EXIF Dates:** Reads capture dates directly from photo metadata.
- **Toggleable Details:** Show or hide file details (filename, folder, capture date).
- **Search:** Instant filtering by filename.
- **Multi-language:** English and French included.

## Usage

1. **Add a folder:** Select a parent folder (e.g., "Holidays") — subfolders are detected automatically and the hierarchy is preserved.
2. **"Tracked folders" / "All":** View all added parent folders or browse the entire tree structure.
3. **Navigation:** Single-click in the sidebar, double-click to open a folder or a photo.
4. **Refresh:** Re-scan only the currently displayed folder (or the entire catalog if in "Gallery" view).
5. **Remove:** Click the "X" next to a tracked folder to remove it from the catalog (no files are deleted from your PC).
6. **Details:** Click the "Details" button to show or hide file metadata.
7. **Timeline Navigation:** Use the right-hand column in Timeline view to jump quickly between dates.
8. **Language:** Switch between French and English using the selector on the right.

## Project Structure

```
NViewer/
├─ src/
│  ├─ index.html              ← Full UI (HTML/CSS/JS)
│  └─ lang/                   ← One file per language (fr.js, en.js…)
└─ src-tauri/
   ├─ Cargo.toml              ← Rust dependencies
   ├─ build.rs                ← Tauri build script
   ├─ tauri.conf.json         ← Window and bundle configuration
   ├─ capabilities/
   │  └─ default.json         ← Tauri permissions (core:default)
   ├─ icons/                  ← App icons (generated via `cargo tauri icon`)
   └─ src/
      └─ main.rs              ← Rust backend engine (Tauri commands)
```

## Technical Details

### `src-tauri/src/main.rs` 
All system logic is exposed to the frontend via Tauri commands:

| Command | Role |
| :--- | :--- |
| `pick_folder` | Native folder selection dialog |
| `scan_root` | Recursive folder scan: returns pointers (path, subfolder, size, EXIF date) — no copying |
| `ensure_thumbs` | 320px disk-cached thumbnails, parallel generation (`rayon`) across all CPU cores |
| `load_image` | On-demand photo reading via direct binary stream |
| `show_in_folder` | Reveals the file in the system file explorer |
| `get_catalog` / `save_catalog` | Reads/writes the catalog (simple JSON listing tracked folders) |
| `get_entries_cache / save_entries_cache` | Hide scan results by folder: instant start, no re-scanning |  

**Notable Technical Features:**
- **Built-in EXIF Parser:** ~120 lines of Rust with zero external dependencies; reads `DateTimeOriginal` from JPEG/TIFF headers (only reads the first 256 KB).
- **Smart Thumbnail Cache:** Identified by hash (path + size + date); the cache automatically regenerates if a photo changes.
- **Asynchronous Commands:** Uses `spawn_blocking` + `rayon` so the UI stays responsive during indexing.

### `src/index.html` — The Interface
A single self-contained file (HTML + CSS + JavaScript, zero frameworks, no build step). Communicates with the Rust backend via `window.__TAURI__.core.invoke`. Includes the tile grid, sidebar tree, timeline with summary, viewer (zoom/pan, fullscreen), and persistent settings (`localStorage`). The right-click context menu is disabled.

### Configuration Files
- **`Cargo.toml`:** Minimal dependencies — `tauri`, `serde`/`serde_json`, `walkdir` (scanning), `rfd` (file dialogs), `image` (thumbnails), `base64`, `rayon` (parallelism).
- **`tauri.conf.json`:** 1280×820 window, identifier `Nviewer`, NSIS bundle (Windows installer).

### Stored Data

| Data | Location | Content |
| :--- | :--- | :--- |
| Catalog | `%APPDATA%\catcow.nviewer\catalog.json` | List of tracked folders (a few bytes) |
| Thumbnails | `%APPDATA%\catcow.nviewer\thumbs\` | Regenerable JPEG cache, safe to delete anytime |
| Cache du scan | `%APPDATA%\fr.catcow.nviewer\cache.json` | Results of the latest scan (instant start-up) |  

> **Your photos stay in their original location; they are never copied or modified.**

## Building from Source

**Prerequisites:** Install [Rust](https://rustup.rs), then run the following command in your terminal to install the Tauri CLI:
```bash
cargo install tauri-cli --version "^2"
```

**Commands:**
```bash
cargo tauri icon image.png   # Generate app icons from any square PNG
cargo tauri dev              # Run the app in development mode
cargo tauri build            # Build executable + installer in "src-tauri/target/release/"
```

**Runtime Requirement:** WebView2 (pre-installed on Windows 10/11).

## Known Limitations

- Double-click "actual size" matches raw image pixels without DPI scaling correction.
- Initial thumbnail generation may take a moment on very large folders.
- The code is in French (comments), I'll change it in English in a future release if needed.

**I'm not a developer, the app was built with the help of Mistral Vibe.**

## License

GPL-3.0

# Changelog

All notable changes to **Rust Notes** follow [Semantic Versioning](https://semver.org/) (`MAJOR.MINOR.PATCH`):

- **MAJOR** (`x.0.0`) — Breaking vault/encryption format changes
- **MINOR** (`1.x.0`) — New features (backwards-compatible with existing cloud vaults)
- **PATCH** (`1.0.x`) — Bug fixes, UI polish, and performance improvements

## v1.6.2 — 2027-01-01

### Improved
- **Visible Android Download Folder (`Download/Rust Notes/`)**: APKs now download directly into **`Internal Storage/Download/Rust Notes/`** with immediate `MediaScanner` indexing so every Android File Manager shows them right away — plus an **Open Downloads** button and visible path label inside `Settings → Updates` (and `WRITE_EXTERNAL_STORAGE` `maxSdkVersion=28` for Android 7–9).
- **Prevented Hidden Android Cache Fallbacks**: Guarded `download_update` in Rust on Android so APKs can never be saved into the inaccessible internal app cache directory.

## v1.6.1 — 2026-12-31

### Fixed
- **Windows Taskbar & Desktop Shortcut Logo (`icon.ico`)**: Rebuilt `icon.ico` using proper Windows-standard **32-bit BGRA BMP/DIB** frames (`planes=1`, `bpp=32`) for `16px`–`128px` + PNG for `256px` (previously all frames were PNG with `planes=0`, which Windows Shell / shortcuts can reject or cache awkwardly).
- **Android CI Signing Verification**: Fixed the `apksigner verify` step in GitHub Actions (removed the silent `grep` pipe under `pipefail` and enabled explicit V1 + V2 signing on `signingConfigs.release`).

### Improved
- **Interactive README Downloads**: Added the **Rust Notes** logo, live release & download badges, and direct clickable download buttons for **Windows (`.exe` / `.msi`)** and **Android (`.apk`)**.

## v1.6.0 — 2026-12-31

### Fixed
- **No More Empty Ghost Notes**: Clicking **+ New Note** now opens an in-memory **draft** instead of saving immediately. If you tap Back, switch notes, or lock without typing anything, the empty draft is discarded automatically — nothing saved locally, nothing in Trash, nothing synced.
- **Permanent Android APK Signing (Fixes "package conflicts with an existing package")**: Configured a dedicated permanent signing keystore in GitHub Actions Secrets, wired Gradle `signingConfigs.release` + ProGuard keep rules (`RustNotesBridge`), and verified the signed APK certificate SHA-256 in CI. *(Install tip: uninstall the old random-key `v1.5.0` APK once after syncing your notes; every update from `v1.6.0` onward installs in-place seamlessly!)*

### Added
- **Permanent Delete & Empty Trash**: Delete trashed notes forever (individually or all at once via **Empty Trash** with 2-step confirmation). Removes local `.rnote` files, encrypted snapshot history, and deletes remote cloud copies on the next sync so they never come back.
- **Live 60fps UX Animations**: Added smooth GPU-accelerated note transitions, card hover glide, springy button/FAB press feedback, animated dropdowns/filters/modals, bouncy toasts, and pulsing live sync indicator (respects `prefers-reduced-motion`).

## v1.5.0 — 2026-12-31

### Added
- **Merged Custom Windows Title Bar**: Replaced the default Windows OS top bar with a frameless, theme-matched title bar featuring drag/double-click maximize, custom logo, and crisp Minimize / Maximize / Close controls (desktop only).
- **6 Paired Light & Dark Themes + Independent Mode**: Added a dedicated **Appearance** tab in Settings with **Paper**, **Rust**, **Sepia**, **Forest**, **Slate**, and **Ocean** palettes, each carefully tuned for both **Light** and **Dark** modes. Switching **Light / Dark / System** never changes your chosen theme palette — plus an optional **OLED Pure Black** switch for Dark mode!

### Fixed
- **Direct In-App Updates (Desktop & Android)**:
  - **Windows**: Downloads now stream chunk-by-chunk with a live MB/% progress bar, launch cleanly via Windows ShellExecute (fixes UAC elevation errors), close Rust Notes automatically so the installer overwrites cleanly, and include a **Show in Folder** button.
  - **Android**: Added a native `DownloadManager` bridge (`RustNotesAndroid`) that saves APKs directly to your real public **Downloads** folder with a live notification bar and auto-launches the install prompt — plus **Open Releases** opens directly in your browser.
- **Clean Android APK Filename**: Renamed GitHub Release APKs from `app-universal-debug.apk` to **`Rust-Notes-v1.5.0-android.apk`**.
- **Explicit Windows Installer Icon**: Configured NSIS `installerIcon` and expanded `bundle.icon` sizes in `tauri.conf.json` so setup executables carry the updated rounded logo.

## v1.4.1 — 2026-12-31

### Changed
- **Custom Rust Notes Logo Everywhere**: Applied the new rust-gradient **Rust notes** logo across Windows (`.exe` / `.msi` / taskbar with smooth rounded corners), Android (adaptive launcher icon with seamless edge-to-edge gradient & circular safe-zone framing), web favicon, lock screen, and sidebar brand mark.

## v1.4.0 — 2026-12-31

### Added & Improved
- **Cleaner Editor Toolbar (`⋯` More Menu)**: Consolidated History, Duplicate, Print/PDF, Export `.md`, Export `.html`, and Delete into one responsive menu on both desktop and mobile.
- **Unified `Aa` Appearance Popover**: Single control panel for **5 Themes** (`Paper`, `Sepia`, `Slate`, `Dark`, `OLED`), **4 Accent Colors** (`Teal`, `Terracotta`, `Indigo`, `Amber`), **Reading Font**, **Text Size**, and **Roomy / Compact** list density.
- **Collapsible Filters Drawer & Sync Status**: Tucked Smart Views, Folders, and Tags behind a single filter toggle with count badge, plus a live Sync Status dot (`Synced X ago` / `Unsynced local edits`) in the footer.
- **Document Outline, Copy Code & Image Lightbox**: Toggle heading outline (`# / ## / ###`) to jump fast, one-click `Copy` button on fenced code blocks, and tap-to-zoom lightbox on attached images.
- **Thumb-Friendly Android Layout**: Bottom-right floating `+` button and bottom formatting bar right above the keyboard (reusing the same DOM via CSS flex order — zero duplication).
- **Rich Reading Polish**: Strikethrough completed tasks, zebra-striped tables, tinted blockquotes, and `prefers-reduced-motion` support.

## v1.3.0 — 2026-12-31

### Fixed
- **In-App Desktop Update Downloader**: Fixed downloading `.exe` / `.msi` updates inside Windows WebView2 (which previously ignored `<a target="_blank">`). Updates now download natively in Rust directly to your `Downloads` folder with a one-click **Run Installer** button, plus native **Open Releases** and **Copy Link** buttons.
- **Auto-Trim Cloud Inputs**: Stray spaces/newlines pasted into Koofr or Backblaze B2 fields are now trimmed automatically.

### Added
- **QR Code Device Pairing (Zero Typing on Android)**: PC generates a compact, PIN-encrypted **QR code** under `Settings → Cloud Sync → Link another device` (omits unused provider fields for faster scanning). Android decodes a camera photo or screenshot **100% offline** via **Scan QR Photo / Screenshot** — no Koofr/B2 typing, no central server, and no changes to your cloud storage!

## v1.2.0 — 2026-12-31

### Added
- **One-Tap Device Pairing (`RNP1:` / `.rnlink`)**: Export your Koofr or Backblaze B2 setup locked with a temporary PIN (Argon2id + AES-256-GCM) under `Settings → Cloud Sync → Link another device`, then auto-fill your phone in one tap on the Cloud Login screen — no manual URLs, buckets, or app passwords to re-type.
- **Encrypted Local Version History**: Automatic encrypted snapshots (latest 10 per note) with preview & one-tap restore via the **History** button.
- **Duplicate Note & Standalone HTML Export**: Clone any note with `(Copy)` suffix preserving folder & tags, and export any note as a clean styled `.html` file.
- **Much Smaller Android APK**: Strips debug symbols and enables `opt-level = "s"` on CI debug APK builds (keeps the same debug signature so existing installs update smoothly).

## v1.1.0 — 2026-12-31

### Added
- **Public Repository & Zero-Config Updates**: `Yogesh9502/rust-notes` is now public, so `.exe` and `.apk` check GitHub Releases automatically with no token needed.
- **Command Palette / Quick Switcher** (`Ctrl+K` / `Ctrl+O` / `Ctrl+Shift+P`): Instantly jump to any note, create from templates, sync, toggle theme/Focus Mode, or open Settings/Updates.
- **Smart Views & Sort Order**: Filter by **Open Tasks**, **Has Files**, or **Untagged** (with live counts) and sort by `Newest`, `Oldest`, or `A → Z`.
- **Reader Font & Size Switcher (`Aa`)**: Choose `Serif` / `Sans` / `Mono` and `Small` / `Normal` / `Large`, saved per device.
- **Simplified README**: Short, highlights-only overview.

## v1.0.0 — 2026-12-31

First stable cross-platform release for **Windows** (`.exe` / `.msi`) and **Android** (`.apk`).

### Added
- **In-app Update Checker**: Rust-backed GitHub Releases checker (`Settings → Updates`) with strict SemVer comparison, startup check toggle, optional read-only GitHub token (for private repos), release notes preview, and direct `.exe` / `.apk` download links.
- **Automated GitHub Releases**: Pushing any `v*` tag automatically publishes a GitHub Release with Windows and Android installers attached.
- **Tabbed Settings Hub**: Clean `Cloud Sync` / `Security` / `Updates` tabs for both desktop and mobile.
- **Focus / Zen Mode**: Collapse the sidebar (`Ctrl+\` or toolbar icon) for distraction-free writing on desktop.
- **Live Checklist Progress Bar**: Displays completed vs. total tasks (`done/total`) inside the editor status bar.
- **Quick-Start Empty State**: 3 starter cards (`Blank Note`, `Daily Journal`, `Meeting Notes`).
- **Clear Filters Chip & 2-Line Note Snippets**: Easier scanning in the sidebar with inline pin icons and tabular numeric badges.

### Included from Earlier Builds
- **Organization & Linking**: Encrypted Folders/Notebooks, `[[Wiki Links]]` + backlinks, Starter Templates, Interactive Read-mode checklists, Print / Export PDF (`@media print`).
- **Android Passphrase Re-sync Fix**: Safe staged `Re-sync` tab on the lock screen (pre-filled with saved cloud settings), show/hide password toggles, and mobile-safe keyboard attributes (`autocapitalize="none"`, `autocorrect="off"`).
- **Cloud Sync & Security**: Zero-knowledge Argon2id + AES-256-GCM encryption with optional secret salt/pepper, Koofr WebDAV (10 GB free), Backblaze B2 S3v4 (10 GB free), dual-cloud mirroring, encrypted attachments (5 MB max), passphrase/salt rotation, and ETag delta sync skip.

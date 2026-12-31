# Rust Notes `v1.0.0`

Account-protected, zero-knowledge, local-first notes app for **Windows** (`.exe` / `.msi`) and **Android** (`.apk`), built with **Rust + Tauri v2 + Svelte 5** and synced over lifetime-free cloud storage (**Koofr WebDAV** & **Backblaze B2 S3**).

## Versioning & Releases

Starting with **`v1.0.0`**, Rust Notes uses [Semantic Versioning](https://semver.org/) (`MAJOR.MINOR.PATCH`) instead of phase numbers. See [CHANGELOG.md](CHANGELOG.md) for release notes.

- Push a version tag (e.g., `git tag v1.0.1 && git push origin v1.0.1`) to automatically build **Windows** (`.msi` / `.exe`) and **Android** (`.apk`) installers and publish a **GitHub Release**.
- Both `.exe` and `.apk` include a built-in **Update Checker** (`Settings → Updates`) that compares versions against GitHub Releases and shows release notes + a direct download button when a newer version is available.
  - **Public repo**: works automatically with zero setup.
  - **Private repo**: paste an optional fine-grained read-only GitHub token (`Contents: Read`) under `Settings → Updates`.

## Highlights

- **Zero-Knowledge Security**: Every note (`.rnote`), attachment (`.rbin`, max 5 MB), folder, and tag is encrypted locally with **Argon2id + AES-256-GCM** using a random 16-byte salt plus optional secret salt/pepper. In-memory SQLite FTS5 search wipes on lock.
- **Lifetime-Free Cloud Sync**: Two-way conflict-safe sync with **Koofr WebDAV** (10 GB free) and **Backblaze B2 S3v4** (10 GB free), **one-click Dual-Cloud Mirroring**, and **ETag delta sync skip**.
- **Safe Cross-Device Passphrase Rotation & Android Re-sync**: Rotating credentials re-encrypts everything atomically and bumps `key_version`. Other devices safely verify the new passphrase via the lock screen **Re-sync** tab before replacing stale local data.
- **Writing & Organization**: Folders/Notebooks, `#tags`, Pinned notes, Trash & Restore, `[[Wiki Links]]` + backlinks, Starter Templates, Interactive Read-mode checklists with live progress bar, **Focus Mode** (`Ctrl+\`), Print/Export PDF (`Ctrl+P`), and Export `.md`.

## Quick Start

### Run Tests (Core Engine & CLI)
```bash
cargo test --workspace
```

### Run Desktop App Locally
```powershell
cd apps\tauri-app
npm install
npm run tauri dev
```

### Guides
- [docs/SETUP_GUIDE.md](docs/SETUP_GUIDE.md) — Windows, Koofr, and Backblaze B2 setup
- [docs/ANDROID_GUIDE.md](docs/ANDROID_GUIDE.md) — Installing the `.apk` on Android
- [CHANGELOG.md](CHANGELOG.md) — Version history

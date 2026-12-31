# Rust Notes (Phase 1: Core Engine & CLI)

Account-protected, zero-knowledge, local-first notes engine built in Rust. Designed to power both **Windows** and **Android** via **Tauri v2 + Svelte 5** with lifetime-free cloud sync (**Koofr WebDAV** & **Backblaze B2 S3**).

## Workspace Structure

```text
rust-notes/
├── Cargo.toml
└── crates/
    ├── notes-core/   # Pure Rust: Account Vault, Argon2id + AES-256-GCM, encrypted store, SQLite FTS5
    └── notes-cli/    # Small CLI to learn and test notes-core
```

## Security Model (Account + Salt)

- Every vault is tied to an **account label/email** with an isolated cloud folder prefix: `rust-notes/<account_hash>/`.
- `vault.meta.json` stores a **random 16-byte Argon2id salt** and an encrypted **key verifier sentinel** (never your password, secret salt, or derived key).
- Optional extra **secret salt/pepper** is supported at account creation using domain-separated SHA-256 framing before Argon2id.
- Notes are stored locally and remotely as `<uuid>.rnote` blobs encrypted with **AES-256-GCM** and a fresh random 12-byte nonce per write.
- Full-text search runs on an **in-memory SQLite FTS5 index** rebuilt on unlock so plaintext notes never sit on disk.

## Quick Start

```bash
# Run all unit tests
cargo test

# Create an account-protected vault (prompts for passphrase + optional secret salt)
cargo run -p notes-cli -- init --account "you@example.com"

# Inspect public account metadata (no password needed)
cargo run -p notes-cli -- info

# Create, list, search, and export notes
cargo run -p notes-cli -- new --title "My First Note" --body "Learning Rust ownership!" --tags rust,notes
cargo run -p notes-cli -- list
cargo run -p notes-cli -- search "ownership"
cargo run -p notes-cli -- export <NOTE_UUID> ./backup.md
```

> For quick scripting, you can also pass `NOTES_PASSPHRASE` and `NOTES_USER_SALT` environment variables instead of interactive prompts.

## Cloud Sync & Multi-Device Login

Supports both **Koofr (WebDAV, 10 GB free)** and **Backblaze B2 (S3, 10 GB free)** with zero-knowledge client-side encryption:

```powershell
# Koofr WebDAV (set once in your terminal)
$env:KOOFR_EMAIL="you@example.com"
$env:KOOFR_APP_PASSWORD="your-webdav-app-password"

# Sync existing vault to Koofr (or use --provider b2 for Backblaze B2)
cargo run -p notes-cli -- sync --provider koofr

# Sign into an existing account on a second device (downloads vault.meta.json + all notes)
cargo run -p notes-cli -- --vault ./vault-device2 login --account "you@example.com" --provider koofr
```

## Phase 2 — Desktop App (Tauri v2 + Svelte 5)

Requires **Node.js 22 LTS** (https://nodejs.org/) alongside Rust:

```powershell
cd apps\tauri-app
npm install

# Run in dev mode (opens the native Windows app window)
npm run tauri dev

# Build a real Windows installer (.msi / .exe)
npm run tauri build
```

Features included:
- **Account Vault Gate**: Unlock local vault, create a new salted vault, or **Cloud Login** from Koofr / Backblaze B2
- **Notes Workspace**: Instant in-memory SQLite FTS5 search, tags, Markdown Edit / Split / Read views, encrypted autosave, Export `.md`, Lock, and Light/Dark theme
- **Cloud Settings**: Switch between **Koofr (WebDAV)** and **Backblaze B2 (S3)** with one-click sync
- **Mobile-ready layout**: Responsive sidebar/editor + `#[cfg_attr(mobile, tauri::mobile_entry_point)]` ready for Phase 4 Android

## Phase 4 & 5 — Android App (.apk), Attachments, Mirroring & Automated Builds

- **Encrypted Attachments** (`.rbin`, max 5 MB) with inline image preview and cloud sync
- **Mirror to Both Clouds** (Koofr WebDAV + Backblaze B2 S3 in one click)
- **Passphrase / Salt Rotation** with atomic re-encryption and `key_version` sync protection
- **Cached GitHub Actions CI** (`Swatinem/rust-cache@v2` + Gradle cache + `concurrency` cancel-in-progress)

See [docs/ANDROID_GUIDE.md](docs/ANDROID_GUIDE.md) for installing the `.apk` on your Android phone and [docs/PHASE_6_NOTES.md](docs/PHASE_6_NOTES.md) for planned future ideas.

## Phase 6 — Organization, Linking, Templates & Android Re-sync

- **Safe Android / Cross-Device Passphrase Re-sync**: `Re-sync` tab on the lock screen (pre-filled with saved cloud settings) safely verifies a rotated passphrase against the cloud in a staging directory before replacing the stale local vault — plus show/hide password toggles and mobile-safe keyboard attributes (`autocapitalize="none"`, `autocorrect="off"`).
- **Folders / Notebooks**: Encrypted optional `folder` field with sidebar filter chips and editor autocomplete.
- **`[[Wiki Links]]` & Backlinks**: Clickable links across notes (creates missing notes on click) and a **Linked from** footer.
- **Starter Templates**: Blank Note, Daily Journal, Meeting Notes, and To-Do Checklist.
- **Interactive Checklists**: Tap checkboxes directly in Read/Split preview to toggle and auto-save encrypted Markdown.
- **Print / Export PDF**: Clean `@media print` stylesheet (`Ctrl+P` or Print button).
- **ETag Delta Sync**: Skips downloading unchanged remote `.rnote` blobs when cloud ETags match.

## Device & Cloud Setup

See [docs/SETUP_GUIDE.md](docs/SETUP_GUIDE.md) for step-by-step instructions covering:
- GitHub repo setup
- Windows PC setup (and when to install Android tools)
- Creating lifetime-free, no-card **Koofr (WebDAV)** and **Backblaze B2 (S3)** accounts

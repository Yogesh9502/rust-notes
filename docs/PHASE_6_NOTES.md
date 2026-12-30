# Phase 6 Ideas — Future Roadmap Notes

Everything from **Phase 0 through Phase 5** is now implemented:
- Zero-knowledge salted account vault (`Argon2id` + `AES-256-GCM` + `ZeroizeOnDrop`)
- In-memory SQLite **FTS5** full-text search
- Dual lifetime-free cloud sync (**Koofr WebDAV** + **Backblaze B2 S3v4**) with conflict copies & tombstones
- Encrypted image/file attachments (`.rbin`, max 5 MB, inline image preview)
- One-click **Mirror to Both Clouds** & atomic **Passphrase / Salt Rotation** (`key_version`)
- Studio Svelte 5 UI with vector icons, toasts, pinned notes, Trash/restore, tag pills, Markdown toolbar, reading time, auto-sync, idle auto-lock, and Export All `.md`
- Automated **GitHub Actions CI** with Rust & Gradle caching building Windows `.msi`/`.exe` and Android `.apk`

Below are clean, practical ideas for **Phase 6** — review them whenever you're ready and pick the ones you actually want!

---

## 1. Organization & Writing Power
- **Folders / Notebooks**: Group notes hierarchically (e.g., *Work*, *Personal*, *Study*) on top of tags. Stored as an optional `folder` string in `Note` (100% backwards-compatible).
- **Note Linking (`[[Wiki Links]]`) & Backlinks**: Type `[[Other Note]]` to jump between related notes and see a *"Linked from"* list at the bottom — turns your notes into a personal knowledge base.
- **Note History / Snapshots**: Save lightweight local encrypted revisions before big edits so you can roll back yesterday's version even without a cloud conflict.
- **Export to PDF / Print View**: Use the WebView print dialog or clean HTML export for sharing polished notes.

## 2. Productivity & Platform Integration
- **Windows System Tray & Global Quick-Capture Hotkey**: Press e.g. `Ctrl+Alt+N` anywhere in Windows to pop open a tiny note capture window without switching apps.
- **Android Share Target**: Share text or images straight from WhatsApp/Chrome/Gallery into **Rust Notes** using Android's native Share sheet.
- **Templates**: One-click starter notes (e.g., *Daily Journal*, *Meeting Notes*, *To-Do Checklist*).
- **Interactive Checkboxes in Read Mode**: Click `- [ ]` checkboxes directly inside the rendered Markdown preview to toggle them completed without opening Edit mode.

## 3. Security & Privacy Hardening
- **OS Keychain / Biometric Unlock**: Store the Koofr/Backblaze B2 credentials (and optionally a biometric-gated vault key on Android fingerprint/Windows Hello) using the OS secure keystore instead of plain JSON on disk (`cloud_settings.json`).
- **Recovery Key (Paper Backup)**: Generate a printable 24-word recovery code that can unlock your vault if you ever forget your passphrase — optional, zero-knowledge!
- **Auto-Purge Old Trash**: Option to permanently erase tombstones/deleted notes older than 30 days (while keeping sync safe).

## 4. Reliability & Sync Scale
- **Delta / ETag-Based Sync**: Skip downloading unchanged remote `.rnote` files during sync by comparing cloud `ETag` headers against `sync_state.json` (makes syncing 500+ notes instantaneous on mobile data!).
- **Automatic Conflict Diff Viewer**: When an offline conflict happens, show a clean side-by-side comparison (*Keep Local* / *Keep Remote* / *Keep Both*).
- **GitHub Private Repo / Syncthing Adapter**: Plug a third optional backend (Git or LAN folder sync) into the existing `CloudSync` trait.

## 5. Build Speed & Releases
- **Release-Tagged Builds**: Only run the slow Windows + Android installer jobs when you push a version tag (e.g. `v0.2.0`) or click *Run workflow* manually — while keeping the fast ~30s `Core Rust Tests` check on every push!
- **GitHub Releases Auto-Publish**: Attach the signed `.msi`, `.exe`, and `.apk` directly to a GitHub Release page for one-tap downloads on any phone or PC.

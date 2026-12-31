# Rust Notes

Private, encrypted notes app for **Windows** and **Android** — synced with free cloud storage (**Koofr** & **Backblaze B2**).

## Download

Get the latest **`.exe` / `.msi`** (Windows) or **`.apk`** (Android) from [GitHub Releases](https://github.com/Yogesh9502/rust-notes/releases/latest).

- Updates are checked **automatically inside the app** (`Settings → Updates`).

## Key Highlights

- **Zero-Knowledge Encryption** — Notes, folders, and attachments (up to 5 MB) are encrypted on your device with **Argon2id + AES-256-GCM** + optional secret salt. Cloud providers never see your text.
- **100% Free Cloud Sync** — Works with **Koofr WebDAV** (10 GB free) and **Backblaze B2 S3** (10 GB free), no credit card needed. Mirror to both clouds in one click.
- **Cross-Device Sync & QR Pairing** — Link Android in seconds by scanning the PIN-encrypted **QR code** from your PC (or loading a `.rnlink` file) — zero cloud password typing. Changed your passphrase? Open **Re-sync** on the lock screen.
- **Smart Organization** — Folders, `#tags`, Pinned notes, Trash & Restore, Sort (`Newest` / `Oldest` / `A → Z`), and Smart Views (`Tasks` / `Files` / `Untagged`).
- **Fast Writing Tools** — Markdown Edit/Split/Read, `[[Wiki Links]]` + backlinks, Outline, Copy Code, Image Zoom Lightbox, Templates, clickable checklists, **Version History**, **Focus Mode** (`Ctrl+\`), **Command Palette** (`Ctrl+K` / `Ctrl+O`), and Export (`.md` / `.html` / PDF).
- **Themes & Mobile Polish** — 5 themes (`Paper`, `Sepia`, `Slate`, `Dark`, `OLED`), 4 accent colors, Roomy/Compact density, collapsible filters, floating `+` button & bottom toolbar on Android.

## Quick Shortcuts (Desktop)

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` / `Ctrl+O` | Command Palette (jump to any note or action) |
| `Ctrl+N` | New note |
| `Ctrl+S` | Save & encrypt now |
| `Ctrl+\` | Toggle Focus Mode |
| `Ctrl+P` | Print / Save as PDF |

## Good to Know

- **No password reset:** Remember your vault passphrase (and secret salt if you turned it on).
- **Koofr login:** Use a **WebDAV App Password** from Koofr Preferences, not your regular login password.
- **Version history:** See [CHANGELOG.md](CHANGELOG.md).
- **Setup guides:** [Windows & Cloud Setup](docs/SETUP_GUIDE.md) · [Android Install](docs/ANDROID_GUIDE.md)

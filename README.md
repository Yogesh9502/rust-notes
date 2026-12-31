<div align="center">

<img src="apps/tauri-app/src/assets/logo.png" alt="Rust Notes Logo" width="96" height="96" />

# Rust Notes

Private, encrypted notes app for **Windows** and **Android** — synced with lifetime-free cloud storage (**Koofr** & **Backblaze B2**).

[![Latest Release](https://img.shields.io/github/v/release/Yogesh9502/rust-notes?style=for-the-badge&color=9f4637&label=Latest)](https://github.com/Yogesh9502/rust-notes/releases/latest)
[![Total Downloads](https://img.shields.io/github/downloads/Yogesh9502/rust-notes/total?style=for-the-badge&color=2a594c)](https://github.com/Yogesh9502/rust-notes/releases)
[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/Yogesh9502/rust-notes/releases/download/v1.6.1/Rust.Notes_1.6.1_x64-setup.exe)
[![Android](https://img.shields.io/badge/Android-ARM64%20APK-3DDC84?style=for-the-badge&logo=android&logoColor=white)](https://github.com/Yogesh9502/rust-notes/releases/download/v1.6.1/Rust-Notes-v1.6.1-android.apk)

---

### Download Latest (`v1.6.1`)

| Platform | Direct Download | Alternative |
| :--- | :---: | :---: |
| **Windows (PC)** | [![Download Windows EXE](https://img.shields.io/badge/Download-.exe%20Installer-9f4637?style=flat-square&logo=windows&logoColor=white)](https://github.com/Yogesh9502/rust-notes/releases/download/v1.6.1/Rust.Notes_1.6.1_x64-setup.exe) | [`.msi` Installer](https://github.com/Yogesh9502/rust-notes/releases/download/v1.6.1/Rust.Notes_1.6.1_x64_en-US.msi) |
| **Android (Phone)** | [![Download Android APK](https://img.shields.io/badge/Download-.apk%20(12%20MB)-2a594c?style=flat-square&logo=android&logoColor=white)](https://github.com/Yogesh9502/rust-notes/releases/download/v1.6.1/Rust-Notes-v1.6.1-android.apk) | [All Releases](https://github.com/Yogesh9502/rust-notes/releases/latest) |

<sub>Updates are also checked **automatically inside the app** (`Settings → Updates`).</sub>

</div>

---

## Key Highlights

- **Zero-Knowledge Encryption** — Notes, folders, and attachments (up to 5 MB) are encrypted on your device with **Argon2id + AES-256-GCM** + optional secret salt. Cloud storage never sees your text.
- **100% Free Cloud Sync** — Works with **Koofr WebDAV** (10 GB free) and **Backblaze B2 S3** (10 GB free), no credit card needed. Mirror to both clouds in one click.
- **QR Code Pairing** — Link Android in seconds by scanning a PIN-encrypted **QR code** from your PC (or `.rnlink` file) — zero cloud password typing.
- **6 Paired Light & Dark Themes** — `Paper`, `Rust`, `Sepia`, `Forest`, `Slate`, and `Ocean` — each tuned for both **Light** and **Dark** modes (switch `Light / Dark / System` without changing your theme!) + optional **OLED Pure Black**.
- **Clean Studio Experience** — Merged custom Windows title bar, draft-first new notes (zero empty ghost notes), **Permanent Delete & Empty Trash**, live 60fps animations, and **Smart Views** (`Tasks` / `Files` / `Untagged`).
- **Fast Writing Tools** — Markdown Edit/Split/Read, `[[Wiki Links]]` + backlinks, Outline, Copy Code, Image Lightbox, Templates, Checklists, **Version History**, **Focus Mode** (`Ctrl+\`), **Command Palette** (`Ctrl+K`), and Export (`.md` / `.html` / PDF).

## Quick Shortcuts (Desktop)

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+K` / `Ctrl+O` | Command Palette (jump to any note or action) |
| `Ctrl+N` | New note draft |
| `Ctrl+S` | Save & encrypt now |
| `Ctrl+\` | Toggle Focus Mode |
| `Ctrl+P` | Print / Save as PDF |

## Good to Know

- **No password reset:** Remember your vault passphrase (and secret salt if enabled).
- **Koofr login:** Use a **WebDAV App Password** from Koofr Preferences, not your regular password.
- **Upgrading Android from `v1.5.0` → `v1.6.1+`:** Sync notes first, uninstall the old random-key APK once, then install `Rust-Notes-v1.6.1-android.apk`. All future updates install cleanly in-place!
- **Changelog & Guides:** [CHANGELOG.md](CHANGELOG.md) · [Windows & Cloud Setup](docs/SETUP_GUIDE.md) · [Android Install](docs/ANDROID_GUIDE.md)

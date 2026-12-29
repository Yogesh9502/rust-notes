# Rust Notes — Device & Cloud Setup Guide

Follow these steps in order — **no need to rush**. Only set up what you need for the current phase.

---

## 1. GitHub Repository Setup (Source Code Sync)

Keep your repo **Private** if you prefer, and never commit your local `vault/` folder, passwords, secret salts, or cloud keys (`.gitignore` already excludes `/vault` and `/target`).

- **Recommended repo name:** `rust-notes`
- **Visibility:** Private (free unlimited private repos on GitHub)
- **What stays out of Git:** Your local encrypted vault, Koofr app password, Backblaze B2 keys, and build output (`target/`).

Once connected and pushed, syncing updates on any PC is just:

```bash
git clone https://github.com/<your-username>/rust-notes.git
# Later, whenever updates are pushed:
git pull
```

---

## 2. Windows PC Setup (Phase 1 — Today)

### Required Tools
1. **Git for Windows** — download from https://git-scm.com/download/win (defaults are fine).
2. **Visual Studio Build Tools** *(required by Rust on Windows)*
   - Download **Build Tools for Visual Studio** from https://visualstudio.microsoft.com/downloads/
   - Check **"Desktop development with C++"** and install.
3. **Rust toolchain (`rustup`)**
   - Download `rustup-init.exe` from https://rustup.rs/
   - Choose default installation (`stable-x86_64-pc-windows-msvc`).
   - Restart PowerShell / Windows Terminal and verify:
     ```powershell
     rustc --version
     cargo --version
     ```
4. **VS Code** (recommended editor)
   - Install the **`rust-analyzer`** extension for inline types, autocomplete, and error hints.
   - *(Optional later for Phase 2 UI)*: Install **Node.js 22 LTS** from https://nodejs.org/.

### Verify Everything Works on Windows
```powershell
git clone https://github.com/<your-username>/rust-notes.git
cd rust-notes
cargo test --workspace
```

Try the CLI:
```powershell
cargo run -p notes-cli -- init --account "you@example.com"
cargo run -p notes-cli -- info
cargo run -p notes-cli -- new --title "First Note" --body "Encrypted on Windows!" --tags rust,test
cargo run -p notes-cli -- list
cargo run -p notes-cli -- search "encrypted"
```

---

## 3. Android Setup (Wait Until Phase 4!)

> **Tip:** Skip installing Android Studio right now — the SDK + NDK take ~5–10 GB on disk. Wait until we build the Tauri v2 app in Phase 2/4.

When we reach Phase 4, you will install:
1. **Android Studio** (includes Android SDK Manager)
2. Inside Android Studio **SDK Manager → SDK Tools**, check:
   - **Android SDK Build-Tools**
   - **Android SDK Platform-Tools**
   - **NDK (Side by side)**
   - **Android SDK Command-line Tools**
3. Rust Android targets:
   ```powershell
   rustup target add aarch64-linux-android armv7-linux-androideabi
   ```
4. Enable **Developer Options → USB Debugging** on your Android phone to sideload and test the `.apk`.

---

## 4. Lifetime-Free Cloud Account Setup (No Credit Card Required)

Do **not** store any password or key inside Git. Save these safely in your password manager until Phase 3 (Cloud Sync) is ready.

### Option A (Build First): Koofr — 10 GB Free Forever (WebDAV)

1. Go to https://koofr.eu and create a free account (**no credit card required** — 10 GB is granted immediately).
2. Verify your email address.
3. Generate a **WebDAV application-specific password** *(your regular Koofr login password will NOT work with WebDAV)*:
   - Click your **Profile icon** (top right) → **Preferences**
   - Select **Password** in the left menu
   - Scroll to **App passwords**
   - Type a name (e.g., `rust-notes-windows`) and click **Generate**
   - **Copy the generated password immediately** — Koofr only shows it once.
   - *(Tip: Generate a separate app password per device later, e.g., `rust-notes-android`, so you can revoke one device safely.)*
4. Save these 3 values in your password manager:
   - **WebDAV URL:** `https://app.koofr.net/dav/Koofr` *(case-sensitive!)*
   - **Username:** your Koofr email address
   - **Password:** the generated app password
5. **Maintenance reminder:** Koofr removes free accounts after **2 years of no login** (EU GDPR rule, with warning emails first). Sign in on the web once a year to keep it alive forever.

---

### Option B (Build Second): Backblaze B2 — 10 GB Always Free (S3-Compatible)

1. Go to https://www.backblaze.com/cloud-storage and sign up for a free account (**no credit card required**).
2. Verify your email address.
3. **Create a Private Bucket:**
   - In the left menu under **B2 Cloud Storage**, click **Buckets** → **Create a Bucket**
   - **Bucket Name:** pick a globally unique name (e.g., `yourname-rust-notes-vault`)
   - **Files in Bucket are:** select **Private** *(never select Public — Public buckets aren't needed and require payment history)*
   - Leave encryption default (we already encrypt client-side with Argon2id + AES-256-GCM before upload!)
   - Click **Create a Bucket**
   - Copy the bucket's **Endpoint** URL (e.g., `https://s3.us-west-004.backblazeb2.com`). The region is the middle part (e.g., `us-west-004`).
4. **Create a Scoped Application Key:**
   - In the left menu under **B2 Cloud Storage**, click **Application Keys** → **Add a New Application Key**
   - **Name of Key:** `rust-notes-app`
   - **Allow access to Bucket(s):** pick **only your new notes bucket** (least privilege!)
   - **Type of Access:** **Read and Write**
   - Click **Create New Key**
   - **Copy both values immediately** (`applicationKey` is shown only once!):
     - `keyID` → **Access Key ID**
     - `applicationKey` → **Secret Access Key**
5. Save these 4 values in your password manager:
   - **Bucket Name**
   - **Endpoint URL** (and Region)
   - **Key ID**
   - **Application Key**
6. **Zero-bill guarantee:** Without a card on file, Backblaze hard-stops uploads if you ever hit 10 GB, so you cannot receive surprise charges. Check **Caps & Alerts** in the left menu for extra peace of mind.

---

## 5. Planned Environment Variables (for Phase 3 Testing)

When we add the `CloudSync` code in Phase 3, you will pass credentials via local environment variables (or `.env` ignored by Git) — never hardcoded in source code:

```powershell
# Koofr (WebDAV)
$env:KOOFR_WEBDAV_URL="https://app.koofr.net/dav/Koofr"
$env:KOOFR_EMAIL="you@example.com"
$env:KOOFR_APP_PASSWORD="your-generated-app-password"

# Backblaze B2 (S3)
$env:B2_BUCKET="yourname-rust-notes-vault"
$env:B2_ENDPOINT="https://s3.us-west-004.backblazeb2.com"
$env:B2_REGION="us-west-004"
$env:B2_KEY_ID="your-key-id"
$env:B2_APPLICATION_KEY="your-application-key"
```

*(In the Phase 2/4 Tauri app, you'll enter these once inside the app's Settings screen and they'll be stored securely on each device — no terminal needed!)*

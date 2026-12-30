# Rust Notes — Android Setup & Sync Guide (Phase 4)

You do **not** need to install 8 GB of Android Studio on your Windows PC just to get the `.apk`! Use **Option A (GitHub Actions)** for zero local Android setup, or **Option B** if you want to build on your PC.

---

## Option A — Download the APK From GitHub Actions (Recommended & Free)

1. Open your repository on GitHub → click the **Actions** tab.
2. Click the latest green **`Build Windows & Android`** run.
3. Under **Artifacts**, download **`rust-notes-android-apk`** (a `.zip` containing the `.apk`).
4. Transfer the `.apk` to your Android phone (USB, Google Drive, or download straight from GitHub on your phone browser).
5. Tap the `.apk` to install (Android will ask once to **"Allow from this source"** for your browser/file manager).

---

## Sign In & Sync on Android

1. Open **Rust Notes** on your phone.
2. Tap the **Cloud Login** tab.
3. Enter the **exact same**:
   - **Account email or label** used on Windows
   - **Vault passphrase**
   - **Secret salt / pepper** *(only if you enabled it on Windows)*
   - **Koofr** email + a **new WebDAV app password** *(recommended: generate a separate app password named `rust-notes-android` in Koofr → Preferences → Password → App passwords so you can revoke one device anytime!)* — or your **Backblaze B2** bucket credentials.
4. Tap **Sign In & Pull Notes**. Your phone downloads `vault.meta.json`, verifies your key, and pulls/decrypts all notes from the cloud!

> **Good to know:** Sync runs when you tap **Sync** inside the app (Android kills aggressive background services anyway). Remember to **save/sync** before switching devices.

---

## Option B — Build the APK Locally (Optional)

If you later want to compile locally on Windows/Linux:
1. Install **Android Studio** + **SDK Platform 35** + **Build Tools 35.0.0** + **NDK `28.2.13676358`**.
2. Set `ANDROID_HOME` and `NDK_HOME`.
3. Add the ARM64 Rust target:
   ```powershell
   rustup target add aarch64-linux-android
   ```
4. Build inside `apps\tauri-app`:
   ```powershell
   npm run tauri -- android build --apk --debug --target aarch64
   ```
5. Find the APK at:
   `apps\tauri-app\src-tauri\gen\android\app\build\outputs\apk\universal\debug\` (or `arm64/debug/`).

*(Optional)* For a Play-Store-style, **much smaller (~10–15 MB) release-signed APK** that upgrades cleanly in place without uninstalling:

1. Generate your keystore **once** on your PC (keep it strictly **outside** Git and back it up safely!):
   ```powershell
   keytool -genkey -v -keystore rust-notes-release.keystore -alias rustnotes -keyalg RSA -keysize 2048 -validity 10000
   ```
2. Base64-encode it on Windows:
   ```powershell
   [Convert]::ToBase64String([IO.File]::ReadAllBytes("rust-notes-release.keystore")) | Set-Clipboard
   ```
3. In your GitHub repo → **Settings → Secrets and variables → Actions → New repository secret**, add:
   - `ANDROID_KEYSTORE_BASE64` (pasted from clipboard)
   - `ANDROID_KEYSTORE_PASSWORD`
   - `ANDROID_KEY_ALIAS` (`rustnotes`)
   - `ANDROID_KEY_PASSWORD`
4. The next **Build Windows & Android** run automatically produces a shrunk, release-signed ARM64 `.apk`! *(Without those secrets, CI still builds a working debug `.apk` automatically.)*

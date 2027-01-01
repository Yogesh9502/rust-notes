use std::{fs, path::PathBuf};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use notes_core::{
    check_github_release, clone_vault_from_cloud, decode_pairing_code, download_release_asset,
    encode_pairing_code, is_allowed_github_url, mirror_vault, replace_vault_from_cloud,
    sanitize_asset_filename, sync_vault, AttachmentMeta, CloudSync, Note, NoteSummary, S3Config,
    S3Sync, SnapshotMeta, SyncReport, UpdateCheckResult, VaultAccount, VaultSession, WebDavConfig,
    WebDavSync, DEFAULT_GITHUB_REPO,
};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager, State};
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

const CLOUD_SETTINGS_FILE: &str = "cloud_settings.json";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Shared application state managed by Tauri.
///
/// The unlocked `VaultSession` (including the derived `MasterKey` and in-memory SQLite FTS5
/// search index) exists **only in RAM** and is wiped the moment the user clicks Lock or closes the app.
pub struct AppState {
    session: Mutex<Option<VaultSession>>,
    vault_dir: PathBuf,
    settings_path: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppInfoDto {
    pub version: String,
    pub platform: String,
    pub repo: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VaultStatusDto {
    pub exists: bool,
    pub unlocked: bool,
    pub vault_dir: String,
    pub account_label: Option<String>,
    pub account_id: Option<String>,
    pub cloud_prefix: Option<String>,
    pub has_user_salt: bool,
    pub key_version: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct AttachmentPayloadDto {
    pub meta: AttachmentMeta,
    pub data_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct KoofrSettings {
    #[serde(default = "default_koofr_url")]
    pub base_url: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub app_password: String,
}

fn default_koofr_url() -> String {
    "https://app.koofr.net/dav/Koofr".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub struct B2Settings {
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub bucket: String,
    #[serde(default)]
    pub key_id: String,
    #[serde(default)]
    pub application_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct CloudSettings {
    /// Active provider: `"koofr"` or `"b2"`.
    #[serde(default = "default_provider")]
    pub active_provider: String,
    #[serde(default)]
    pub auto_sync_on_unlock: bool,
    #[serde(default)]
    pub auto_sync_on_save: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub github_update_token: String,
    #[serde(default)]
    pub koofr: KoofrSettings,
    #[serde(default)]
    pub b2: B2Settings,
}

fn default_provider() -> String {
    "koofr".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for CloudSettings {
    fn default() -> Self {
        Self {
            active_provider: default_provider(),
            auto_sync_on_unlock: false,
            auto_sync_on_save: false,
            auto_check_updates: true,
            github_update_token: String::new(),
            koofr: KoofrSettings::default(),
            b2: B2Settings::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SyncReportDto {
    pub provider: String,
    pub uploaded: usize,
    pub downloaded: usize,
    pub conflicts: usize,
    pub unchanged: usize,
    pub attachments_uploaded: usize,
    pub attachments_downloaded: usize,
    pub meta_uploaded: bool,
}

impl From<SyncReport> for SyncReportDto {
    fn from(r: SyncReport) -> Self {
        Self {
            provider: r.provider,
            uploaded: r.uploaded,
            downloaded: r.downloaded,
            conflicts: r.conflicts,
            unchanged: r.unchanged,
            attachments_uploaded: r.attachments_uploaded,
            attachments_downloaded: r.attachments_downloaded,
            meta_uploaded: r.meta_uploaded,
        }
    }
}

fn err_str(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn clean_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn load_settings(path: &PathBuf) -> Result<CloudSettings, String> {
    if !path.exists() {
        return Ok(CloudSettings::default());
    }
    let raw = fs::read_to_string(path).map_err(err_str)?;
    serde_json::from_str(&raw).map_err(err_str)
}

fn write_settings(path: &PathBuf, settings: &CloudSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(err_str)?;
    }
    let raw = serde_json::to_string_pretty(settings).map_err(err_str)?;
    fs::write(path, raw).map_err(err_str)
}

fn build_backend(settings: &CloudSettings, provider_override: Option<&str>) -> Result<Box<dyn CloudSync>, String> {
    let provider = provider_override.unwrap_or(&settings.active_provider);
    match provider {
        "koofr" => {
            if settings.koofr.email.trim().is_empty() || settings.koofr.app_password.trim().is_empty() {
                return Err("Please enter your Koofr email and WebDAV app password in Cloud Settings.".into());
            }
            let backend = WebDavSync::new(WebDavConfig {
                base_url: if settings.koofr.base_url.trim().is_empty() {
                    default_koofr_url()
                } else {
                    settings.koofr.base_url.trim().to_string()
                },
                username: settings.koofr.email.trim().to_string(),
                password: Zeroizing::new(settings.koofr.app_password.trim().to_string()),
            })
            .map_err(err_str)?;
            Ok(Box::new(backend))
        }
        "b2" => {
            let b2 = &settings.b2;
            if b2.endpoint.trim().is_empty()
                || b2.region.trim().is_empty()
                || b2.bucket.trim().is_empty()
                || b2.key_id.trim().is_empty()
                || b2.application_key.trim().is_empty()
            {
                return Err("Please fill in all Backblaze B2 fields (endpoint, region, bucket, keyID, applicationKey).".into());
            }
            let backend = S3Sync::new(S3Config {
                endpoint: b2.endpoint.trim().to_string(),
                region: b2.region.trim().to_string(),
                bucket: b2.bucket.trim().to_string(),
                access_key_id: b2.key_id.trim().to_string(),
                secret_access_key: Zeroizing::new(b2.application_key.trim().to_string()),
            })
            .map_err(err_str)?;
            Ok(Box::new(backend))
        }
        other => Err(format!("Unsupported cloud provider: {other}")),
    }
}

fn build_status(vault_dir: &PathBuf, unlocked: bool) -> VaultStatusDto {
    let vault_dir_str = vault_dir.display().to_string();
    match VaultAccount::read_meta(vault_dir) {
        Ok(meta) => {
            let cloud_prefix = meta.cloud_prefix();
            VaultStatusDto {
                exists: true,
                unlocked,
                vault_dir: vault_dir_str,
                account_label: Some(meta.account_label),
                account_id: Some(meta.account_id.to_string()),
                cloud_prefix: Some(cloud_prefix),
                has_user_salt: meta.has_user_salt,
                key_version: meta.key_version,
            }
        }
        Err(_) => VaultStatusDto {
            exists: false,
            unlocked: false,
            vault_dir: vault_dir_str,
            account_label: None,
            account_id: None,
            cloud_prefix: None,
            has_user_salt: false,
            key_version: 0,
        },
    }
}

fn current_platform() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

#[tauri::command]
async fn app_info() -> Result<AppInfoDto, String> {
    Ok(AppInfoDto {
        version: APP_VERSION.to_string(),
        platform: current_platform().to_string(),
        repo: DEFAULT_GITHUB_REPO.to_string(),
    })
}

#[tauri::command]
async fn check_for_updates(
    state: State<'_, AppState>,
    token: Option<String>,
) -> Result<UpdateCheckResult, String> {
    let saved_token = load_settings(&state.settings_path)
        .map(|s| s.github_update_token)
        .unwrap_or_default();
    let effective_token = clean_opt(token).or_else(|| {
        let trimmed = saved_token.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    });
    let tok_zero = effective_token.map(Zeroizing::new);
    Ok(check_github_release(
        DEFAULT_GITHUB_REPO,
        APP_VERSION,
        tok_zero.as_deref().map(String::as_str),
        current_platform(),
    )
    .await)
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgressDto {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadResultDto {
    pub path: String,
    pub size_bytes: u64,
}

#[tauri::command]
async fn download_update(
    app: tauri::AppHandle,
    url: String,
    asset_name: String,
) -> Result<DownloadResultDto, String> {
    let safe_name = sanitize_asset_filename(&asset_name)
        .ok_or_else(|| "Unsupported installer filename.".to_string())?;
    #[cfg(target_os = "android")]
    {
        let _ = (app, url, safe_name);
        return Err("Use Download APK in Settings → Updates (saves to Download/Rust Notes/).".into());
    }
    #[cfg(not(target_os = "android"))]
    {
        let download_dir = app
            .path()
            .download_dir()
            .or_else(|_| app.path().app_cache_dir())
            .map_err(err_str)?;
        let dest = download_dir.join(&safe_name);
        let app_handle = app.clone();
        let size_bytes =
            download_release_asset(&url, DEFAULT_GITHUB_REPO, &dest, APP_VERSION, move |dl, total| {
                let _ = app_handle.emit(
                    "update-download-progress",
                    DownloadProgressDto {
                        downloaded_bytes: dl,
                        total_bytes: total,
                    },
                );
            })
            .await?;
        Ok(DownloadResultDto {
            path: dest.display().to_string(),
            size_bytes,
        })
    }
}

fn validate_downloaded_path(app: &tauri::AppHandle, path: &str) -> Result<PathBuf, String> {
    let target = PathBuf::from(path.trim());
    if !target.exists() {
        return Err("Downloaded installer file was not found.".into());
    }
    let allowed_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().app_cache_dir())
        .map_err(err_str)?;
    if !target.starts_with(&allowed_dir) {
        return Err("Refusing to access file outside Downloads directory.".into());
    }
    Ok(target)
}

#[tauri::command]
async fn launch_downloaded_update(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let target = validate_downloaded_path(&app, &path)?;
    let ext = target
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    #[cfg(target_os = "windows")]
    {
        if ext != "exe" && ext != "msi" {
            return Err("Unsupported installer format.".into());
        }
        // Use ShellExecute via cmd start / rundll32 so Windows UAC elevation prompts cleanly
        // (direct Command::new fails with OS error 740 if the installer needs elevation).
        if ext == "msi" {
            std::process::Command::new("msiexec")
                .args(["/i", target.to_string_lossy().as_ref()])
                .spawn()
                .map_err(err_str)?;
        } else {
            std::process::Command::new("rundll32")
                .args([
                    "url.dll,FileProtocolHandler",
                    target.to_string_lossy().as_ref(),
                ])
                .spawn()
                .map_err(err_str)?;
        }
        // Close the running app after a short delay so the installer can replace Rust Notes.exe cleanly.
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(900));
            handle.exit(0);
        });
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = ext;
        #[cfg(target_os = "macos")]
        {
            std::process::Command::new("open")
                .arg(&target)
                .spawn()
                .map_err(err_str)?;
            return Ok(());
        }
        #[cfg(all(unix, not(target_os = "android"), not(target_os = "macos")))]
        {
            std::process::Command::new("xdg-open")
                .arg(&target)
                .spawn()
                .map_err(err_str)?;
            return Ok(());
        }
        #[cfg(target_os = "android")]
        {
            Err("APK download uses Android's Downloads notification — tap it to install.".into())
        }
    }
}

#[tauri::command]
async fn reveal_downloaded_update(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let target = validate_downloaded_path(&app, &path)?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .args([format!("/select,{}", target.to_string_lossy())])
            .spawn()
            .map_err(err_str)?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", target.to_string_lossy().as_ref()])
            .spawn()
            .map_err(err_str)?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "android"), not(target_os = "macos")))]
    {
        if let Some(parent) = target.parent() {
            std::process::Command::new("xdg-open")
                .arg(parent)
                .spawn()
                .map_err(err_str)?;
        }
        return Ok(());
    }
    #[cfg(target_os = "android")]
    {
        let _ = target;
        Err("Open your Android Downloads app to view the APK.".into())
    }
}

#[tauri::command]
async fn open_release_url(url: String) -> Result<(), String> {
    if !is_allowed_github_url(&url, DEFAULT_GITHUB_REPO) {
        return Err("Only official GitHub release links can be opened.".into());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url.trim()])
            .spawn()
            .map_err(err_str)?;
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url.trim())
            .spawn()
            .map_err(err_str)?;
        return Ok(());
    }
    #[cfg(all(unix, not(target_os = "android"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url.trim())
            .spawn()
            .map_err(err_str)?;
        return Ok(());
    }
    #[cfg(target_os = "android")]
    {
        Err("Tap Copy Link and open in Chrome to download on Android.".into())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairingPayloadDto {
    pub account_label: String,
    pub has_user_salt: bool,
    pub settings: CloudSettings,
}

#[tauri::command]
async fn export_pairing_code(
    state: State<'_, AppState>,
    pin: String,
    settings: Option<CloudSettings>,
) -> Result<String, String> {
    let meta = VaultAccount::read_meta(&state.vault_dir).map_err(err_str)?;
    let mut cfg = match settings {
        Some(s) => s,
        None => load_settings(&state.settings_path)?,
    };
    // Keep pairing code compact for crisp, fast-scanning QR codes by omitting unused provider fields.
    cfg.github_update_token.clear();
    if cfg.active_provider == "koofr" {
        cfg.b2 = B2Settings::default();
    } else if cfg.active_provider == "b2" {
        cfg.koofr = KoofrSettings::default();
    }
    let payload = PairingPayloadDto {
        account_label: meta.account_label,
        has_user_salt: meta.has_user_salt,
        settings: cfg,
    };
    let json = Zeroizing::new(serde_json::to_vec(&payload).map_err(err_str)?);
    let pin_zero = Zeroizing::new(pin);
    encode_pairing_code(&json, pin_zero.as_str()).map_err(err_str)
}

#[tauri::command]
async fn import_pairing_code(code: String, pin: String) -> Result<PairingPayloadDto, String> {
    let pin_zero = Zeroizing::new(pin);
    let plain = Zeroizing::new(decode_pairing_code(&code, pin_zero.as_str()).map_err(err_str)?);
    serde_json::from_slice(&plain).map_err(err_str)
}

#[tauri::command]
async fn vault_status(state: State<'_, AppState>) -> Result<VaultStatusDto, String> {
    let unlocked = state.session.lock().await.is_some();
    Ok(build_status(&state.vault_dir, unlocked))
}

#[tauri::command]
async fn create_vault(
    state: State<'_, AppState>,
    account_label: String,
    passphrase: String,
    user_salt: Option<String>,
) -> Result<VaultStatusDto, String> {
    let pass = Zeroizing::new(passphrase);
    let salt = clean_opt(user_salt).map(Zeroizing::new);
    let session = VaultSession::create(
        &state.vault_dir,
        &account_label,
        pass.as_str(),
        salt.as_deref().map(String::as_str),
    )
    .map_err(err_str)?;

    *state.session.lock().await = Some(session);
    Ok(build_status(&state.vault_dir, true))
}

#[tauri::command]
async fn unlock_vault(
    state: State<'_, AppState>,
    passphrase: String,
    user_salt: Option<String>,
) -> Result<VaultStatusDto, String> {
    let pass = Zeroizing::new(passphrase);
    let salt = clean_opt(user_salt).map(Zeroizing::new);
    let session = VaultSession::unlock(
        &state.vault_dir,
        pass.as_str(),
        salt.as_deref().map(String::as_str),
    )
    .map_err(err_str)?;

    *state.session.lock().await = Some(session);
    Ok(build_status(&state.vault_dir, true))
}

#[tauri::command]
async fn login_from_cloud(
    state: State<'_, AppState>,
    account_label: String,
    passphrase: String,
    user_salt: Option<String>,
    settings: CloudSettings,
    replace_existing: Option<bool>,
) -> Result<(VaultStatusDto, SyncReportDto), String> {
    let backend = build_backend(&settings, None)?;
    let pass = Zeroizing::new(passphrase);
    let salt = clean_opt(user_salt).map(Zeroizing::new);
    let should_replace = replace_existing.unwrap_or(false) && state.vault_dir.exists();

    let (session, report) = if should_replace {
        replace_vault_from_cloud(
            backend.as_ref(),
            &state.vault_dir,
            &account_label,
            pass.as_str(),
            salt.as_deref().map(String::as_str),
        )
        .await
        .map_err(err_str)?
    } else {
        clone_vault_from_cloud(
            backend.as_ref(),
            &state.vault_dir,
            &account_label,
            pass.as_str(),
            salt.as_deref().map(String::as_str),
        )
        .await
        .map_err(err_str)?
    };

    write_settings(&state.settings_path, &settings)?;
    *state.session.lock().await = Some(session);

    Ok((build_status(&state.vault_dir, true), SyncReportDto::from(report)))
}

#[tauri::command]
async fn lock_vault(state: State<'_, AppState>) -> Result<VaultStatusDto, String> {
    *state.session.lock().await = None;
    Ok(build_status(&state.vault_dir, false))
}

#[tauri::command]
async fn list_notes(state: State<'_, AppState>) -> Result<Vec<NoteSummary>, String> {
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.list_notes().map_err(err_str)
}

#[tauri::command]
async fn search_notes(state: State<'_, AppState>, query: String) -> Result<Vec<NoteSummary>, String> {
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    if query.trim().is_empty() {
        return session.list_notes().map_err(err_str);
    }
    session.search_notes(&query).map_err(err_str)
}

#[tauri::command]
async fn get_note(state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.get_note(uuid).map_err(err_str)
}

#[tauri::command]
async fn create_note(
    state: State<'_, AppState>,
    title: String,
    body: String,
    tags: Vec<String>,
) -> Result<Note, String> {
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.create_note(title, body, tags).map_err(err_str)
}

#[tauri::command]
async fn duplicate_note(state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.duplicate_note(uuid).map_err(err_str)
}

#[tauri::command]
async fn list_note_history(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SnapshotMeta>, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.list_note_history(uuid).map_err(err_str)
}

#[tauri::command]
async fn load_note_snapshot(
    state: State<'_, AppState>,
    note_id: String,
    snapshot_id: String,
) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&note_id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.load_note_snapshot(uuid, &snapshot_id).map_err(err_str)
}

#[tauri::command]
async fn restore_note_snapshot(
    state: State<'_, AppState>,
    note_id: String,
    snapshot_id: String,
) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&note_id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session
        .restore_note_snapshot(uuid, &snapshot_id)
        .map_err(err_str)
}

#[tauri::command]
async fn update_note(
    state: State<'_, AppState>,
    id: String,
    title: Option<String>,
    body: Option<String>,
    tags: Option<Vec<String>>,
) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.update_note(uuid, title, body, tags).map_err(err_str)
}

#[tauri::command]
async fn set_note_pinned(
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.set_pinned(uuid, pinned).map_err(err_str)
}

#[tauri::command]
async fn set_note_folder(
    state: State<'_, AppState>,
    id: String,
    folder: Option<String>,
) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.set_folder(uuid, folder).map_err(err_str)
}

#[tauri::command]
async fn get_backlinks(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<NoteSummary>, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.get_backlinks(uuid).map_err(err_str)
}

#[tauri::command]
async fn delete_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.delete_note(uuid).map_err(err_str)
}

#[tauri::command]
async fn list_trash(state: State<'_, AppState>) -> Result<Vec<NoteSummary>, String> {
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.list_trash().map_err(err_str)
}

#[tauri::command]
async fn restore_note(state: State<'_, AppState>, id: String) -> Result<Note, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.restore_note(uuid).map_err(err_str)
}

#[tauri::command]
async fn purge_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.purge_note(uuid).map_err(err_str)
}

#[tauri::command]
async fn empty_trash(state: State<'_, AppState>) -> Result<usize, String> {
    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session.empty_trash().map_err(err_str)
}

#[tauri::command]
async fn export_note_markdown(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    let note = session.get_note(uuid).map_err(err_str)?;
    Ok(note.to_markdown())
}

#[tauri::command]
async fn export_all_markdown(state: State<'_, AppState>) -> Result<String, String> {
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.export_all_markdown().map_err(err_str)
}

#[tauri::command]
async fn get_cloud_settings(state: State<'_, AppState>) -> Result<CloudSettings, String> {
    load_settings(&state.settings_path)
}

#[tauri::command]
async fn save_cloud_settings(
    state: State<'_, AppState>,
    settings: CloudSettings,
) -> Result<(), String> {
    write_settings(&state.settings_path, &settings)
}

#[tauri::command]
async fn save_attachment(
    state: State<'_, AppState>,
    filename: String,
    mime_type: String,
    data_b64: String,
) -> Result<AttachmentMeta, String> {
    let bytes = Zeroizing::new(BASE64.decode(data_b64.trim()).map_err(err_str)?);
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session
        .save_attachment(&filename, &mime_type, &bytes)
        .map_err(err_str)
}

#[tauri::command]
async fn load_attachment(
    state: State<'_, AppState>,
    id: String,
) -> Result<AttachmentPayloadDto, String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    let (meta, bytes) = session.load_attachment(uuid).map_err(err_str)?;
    Ok(AttachmentPayloadDto {
        meta,
        data_b64: BASE64.encode(bytes.as_slice()),
    })
}

#[tauri::command]
async fn list_attachments(state: State<'_, AppState>) -> Result<Vec<AttachmentMeta>, String> {
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.list_attachments().map_err(err_str)
}

#[tauri::command]
async fn delete_attachment(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let uuid = Uuid::parse_str(&id).map_err(err_str)?;
    let guard = state.session.lock().await;
    let session = guard.as_ref().ok_or("Vault is locked.")?;
    session.delete_attachment(uuid).map_err(err_str)
}

#[tauri::command]
async fn rotate_credentials(
    state: State<'_, AppState>,
    current_passphrase: String,
    current_user_salt: Option<String>,
    new_passphrase: String,
    new_user_salt: Option<String>,
) -> Result<VaultStatusDto, String> {
    let cur_pass = Zeroizing::new(current_passphrase);
    let cur_salt = clean_opt(current_user_salt).map(Zeroizing::new);
    let new_pass = Zeroizing::new(new_passphrase);
    let new_salt = clean_opt(new_user_salt).map(Zeroizing::new);

    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    session
        .rotate_credentials(
            cur_pass.as_str(),
            cur_salt.as_deref().map(String::as_str),
            new_pass.as_str(),
            new_salt.as_deref().map(String::as_str),
        )
        .map_err(err_str)?;
    drop(guard);

    Ok(build_status(&state.vault_dir, true))
}

#[tauri::command]
async fn sync_now(
    state: State<'_, AppState>,
    provider: Option<String>,
) -> Result<SyncReportDto, String> {
    let settings = load_settings(&state.settings_path)?;
    let backend = build_backend(&settings, provider.as_deref())?;

    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    let report = sync_vault(session, backend.as_ref()).await.map_err(err_str)?;

    Ok(SyncReportDto::from(report))
}

#[tauri::command]
async fn mirror_clouds(state: State<'_, AppState>) -> Result<(SyncReportDto, SyncReportDto), String> {
    let settings = load_settings(&state.settings_path)?;
    let primary = build_backend(&settings, Some("koofr"))?;
    let backup = build_backend(&settings, Some("b2"))?;

    let mut guard = state.session.lock().await;
    let session = guard.as_mut().ok_or("Vault is locked.")?;
    let (r1, r2) = mirror_vault(session, primary.as_ref(), backup.as_ref())
        .await
        .map_err(err_str)?;

    Ok((SyncReportDto::from(r1), SyncReportDto::from(r2)))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve platform app_data_dir");
            let vault_dir = data_dir.join("vault");
            let settings_path = data_dir.join(CLOUD_SETTINGS_FILE);

            app.manage(AppState {
                session: Mutex::new(None),
                vault_dir,
                settings_path,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            check_for_updates,
            download_update,
            launch_downloaded_update,
            reveal_downloaded_update,
            open_release_url,
            export_pairing_code,
            import_pairing_code,
            vault_status,
            create_vault,
            unlock_vault,
            login_from_cloud,
            lock_vault,
            list_notes,
            list_trash,
            search_notes,
            get_note,
            create_note,
            duplicate_note,
            list_note_history,
            load_note_snapshot,
            restore_note_snapshot,
            update_note,
            set_note_pinned,
            set_note_folder,
            get_backlinks,
            delete_note,
            restore_note,
            purge_note,
            empty_trash,
            export_note_markdown,
            export_all_markdown,
            save_attachment,
            load_attachment,
            list_attachments,
            delete_attachment,
            rotate_credentials,
            get_cloud_settings,
            save_cloud_settings,
            sync_now,
            mirror_clouds,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Rust Notes");
}

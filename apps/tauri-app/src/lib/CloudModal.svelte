<script lang="ts">
  import QRCode from "qrcode";
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import PasswordInput from "./PasswordInput.svelte";
  import {
    defaultCloudSettings,
    type AppInfo,
    type CloudSettings,
    type UpdateCheckResult,
    type VaultStatus,
  } from "./types";

  type SettingsTab = "cloud" | "security" | "updates";

  let {
    cloudPrefix,
    hasUserSalt,
    keyVersion,
    autoLockMinutes,
    appInfo,
    updateResult,
    initialTab = "cloud",
    onClose,
    onSaved,
    onRotated,
    onMirrored,
    onUpdateResult,
    onToast,
  }: {
    cloudPrefix: string | null;
    hasUserSalt: boolean;
    keyVersion: number;
    autoLockMinutes: number;
    appInfo: AppInfo | null;
    updateResult: UpdateCheckResult | null;
    initialTab?: SettingsTab;
    onClose: () => void;
    onSaved: (settings: CloudSettings, autoLockMins: number) => void;
    onRotated: (nextStatus: VaultStatus) => void;
    onMirrored: () => void;
    onUpdateResult: (res: UpdateCheckResult) => void;
    onToast: (message: string, isError?: boolean) => void;
  } = $props();

  let tab = $state<SettingsTab>("cloud");
  let tabInitialized = $state(false);

  let settings = $state<CloudSettings>(defaultCloudSettings());
  let localAutoLock = $state(0);
  let loading = $state(true);
  let saving = $state(false);
  let mirroring = $state(false);
  let checkingUpdate = $state(false);
  let downloadingUpdate = $state(false);
  let downloadedPath = $state("");
  let downloadedSize = $state(0);
  let error = $state("");
  let copied = $state(false);

  // Passphrase / salt rotation state
  let showRotate = $state(false);
  let rotating = $state(false);
  let curPass = $state("");
  let curSalt = $state("");
  let newPass = $state("");
  let newSalt = $state("");

  // Device pairing export state
  let showPairing = $state(false);
  let pairPin = $state("");
  let pairBusy = $state(false);
  let generatedCode = $state("");
  let pairQrDataUrl = $state("");
  let pairCopied = $state(false);

  $effect(() => {
    if (!tabInitialized) {
      tab = initialTab;
      tabInitialized = true;
    }
  });

  $effect(() => {
    localAutoLock = autoLockMinutes;
  });

  $effect(() => {
    api
      .getCloudSettings()
      .then((s) => {
        settings = s;
      })
      .catch((err) => {
        error = String(err);
      })
      .finally(() => {
        loading = false;
      });
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    error = "";
    try {
      await api.saveCloudSettings(settings);
      onSaved(settings, localAutoLock);
      onClose();
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  async function runMirror() {
    mirroring = true;
    error = "";
    try {
      await api.saveCloudSettings(settings);
      onSaved(settings, localAutoLock);
      const [r1, r2] = await api.mirrorClouds();
      onMirrored();
      onToast(
        `Mirrored · Koofr (↑${r1.uploaded + r1.attachments_uploaded} ↓${r1.downloaded + r1.attachments_downloaded}) & B2 (↑${r2.uploaded + r2.attachments_uploaded} ↓${r2.downloaded + r2.attachments_downloaded})`,
      );
      onClose();
    } catch (err) {
      error = String(err);
    } finally {
      mirroring = false;
    }
  }

  async function runRotation() {
    if (newPass.length < 8) {
      error = "New passphrase must be at least 8 characters.";
      return;
    }
    rotating = true;
    error = "";
    try {
      const next = await api.rotateCredentials(
        curPass,
        hasUserSalt ? curSalt : undefined,
        newPass,
        newSalt || undefined,
      );
      curPass = "";
      curSalt = "";
      newPass = "";
      newSalt = "";
      showRotate = false;
      onRotated(next);
      onToast("Passphrase rotated! Click Sync now to update your cloud vault.");
    } catch (err) {
      error = String(err);
    } finally {
      rotating = false;
    }
  }

  async function runUpdateCheck() {
    checkingUpdate = true;
    error = "";
    try {
      await api.saveCloudSettings(settings);
      const res = await api.checkForUpdates(settings.github_update_token);
      onUpdateResult(res);
      if (res.status === "update_available") {
        onToast(`Update available: v${res.latest_version}`);
      } else if (res.status === "up_to_date") {
        onToast(`You're up to date (v${res.current_version}).`);
      }
    } catch (err) {
      error = String(err);
    } finally {
      checkingUpdate = false;
    }
  }

  async function exportAllBackup() {
    error = "";
    try {
      const md = await api.exportAllMarkdown();
      const blob = new Blob([md], { type: "text/markdown;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      const stamp = new Date().toISOString().slice(0, 10);
      a.href = url;
      a.download = `rust-notes-backup-${stamp}.md`;
      a.click();
      URL.revokeObjectURL(url);
      onToast("Exported full Markdown backup.");
    } catch (err) {
      error = String(err);
    }
  }

  async function copyPrefix() {
    if (!cloudPrefix) return;
    await navigator.clipboard.writeText(cloudPrefix);
    copied = true;
    onToast("Cloud folder prefix copied.");
    setTimeout(() => (copied = false), 1500);
  }

  async function generatePairing() {
    if (pairPin.trim().length < 6) {
      error = "Choose a pairing PIN of at least 6 characters.";
      return;
    }
    pairBusy = true;
    error = "";
    try {
      const code = await api.exportPairingCode(pairPin, settings);
      generatedCode = code;
      pairQrDataUrl = await QRCode.toDataURL(code, {
        errorCorrectionLevel: "M",
        margin: 2,
        width: 260,
        color: {
          dark: "#1b1a17",
          light: "#ffffff",
        },
      });
      onToast("Encrypted QR code & pairing link ready!");
    } catch (err) {
      error = String(err);
    } finally {
      pairBusy = false;
    }
  }

  async function downloadInstaller() {
    if (!updateResult?.download_url || !updateResult?.asset_name) return;
    downloadingUpdate = true;
    error = "";
    try {
      const res = await api.downloadUpdate(
        updateResult.download_url,
        updateResult.asset_name,
      );
      downloadedPath = res.path;
      downloadedSize = res.size_bytes;
      onToast(`Saved ${updateResult.asset_name} to Downloads.`);
    } catch (err) {
      error = String(err);
    } finally {
      downloadingUpdate = false;
    }
  }

  async function launchInstaller() {
    if (!downloadedPath) return;
    error = "";
    try {
      await api.launchDownloadedUpdate(downloadedPath);
      onToast("Launching installer…");
    } catch (err) {
      error = String(err);
    }
  }

  async function openReleases(url: string) {
    error = "";
    try {
      await api.openReleaseUrl(url);
    } catch {
      await navigator.clipboard.writeText(url);
      onToast("Link copied — paste in your browser.");
    }
  }

  async function copyUrl(url: string) {
    await navigator.clipboard.writeText(url);
    onToast("Download link copied.");
  }

  function formatMb(bytes: number): string {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  async function copyPairing() {
    if (!generatedCode) return;
    await navigator.clipboard.writeText(generatedCode);
    pairCopied = true;
    onToast("Pairing code copied.");
    setTimeout(() => (pairCopied = false), 1500);
  }

  function downloadPairingFile() {
    if (!generatedCode) return;
    const blob = new Blob([generatedCode], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "rust-notes-device.rnlink";
    a.click();
    URL.revokeObjectURL(url);
    onToast("Saved rust-notes-device.rnlink");
  }

  function platformLabel(p?: string): string {
    if (p === "android") return "Android (.apk)";
    if (p === "windows") return "Windows (.exe / .msi)";
    if (p === "macos") return "macOS";
    return "Linux";
  }
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(e) => e.target === e.currentTarget && onClose()}
>
  <div class="modal-card settings-modal" role="dialog" aria-modal="true" aria-labelledby="cloud-modal-title">
    <div class="modal-header">
      <div class="modal-title-group">
        <h2 id="cloud-modal-title">Settings</h2>
        {#if appInfo}
          <span class="version-pill">v{appInfo.version}</span>
        {/if}
      </div>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onClose}>
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="segmented" role="tablist" aria-label="Settings section">
      <button
        type="button"
        role="tab"
        aria-selected={tab === "cloud"}
        class={{ active: tab === "cloud" }}
        onclick={() => {
          tab = "cloud";
          error = "";
        }}
      >
        Cloud Sync
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={tab === "security"}
        class={{ active: tab === "security" }}
        onclick={() => {
          tab = "security";
          error = "";
        }}
      >
        Security
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={tab === "updates"}
        class={{ active: tab === "updates" }}
        onclick={() => {
          tab = "updates";
          error = "";
        }}
      >
        Updates
        {#if updateResult?.status === "update_available"}
          <span class="tab-dot" aria-hidden="true"></span>
        {/if}
      </button>
    </div>

    {#if error}
      <div class="alert alert-error">{error}</div>
    {/if}

    {#if loading}
      <p style="font-size:13px;color:var(--ink-muted);margin:8px 0;">Loading settings…</p>
    {:else}
      <form class="form-stack" onsubmit={save}>
        {#if tab === "cloud"}
          <div class="segmented two" role="tablist" aria-label="Active cloud provider">
            <button
              type="button"
              class={{ active: settings.active_provider === "koofr" }}
              onclick={() => (settings.active_provider = "koofr")}
            >
              Koofr (10 GB Free)
            </button>
            <button
              type="button"
              class={{ active: settings.active_provider === "b2" }}
              onclick={() => (settings.active_provider = "b2")}
            >
              Backblaze B2 (10 GB)
            </button>
          </div>

          {#if settings.active_provider === "koofr"}
            <div class="field">
              <label for="cfg-koofr-url">WebDAV URL</label>
              <input
                id="cfg-koofr-url"
                class="input"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                bind:value={settings.koofr.base_url}
              />
            </div>
            <div class="field">
              <label for="cfg-koofr-email">Koofr account email</label>
              <input
                id="cfg-koofr-email"
                class="input"
                type="email"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                placeholder="you@example.com"
                bind:value={settings.koofr.email}
              />
            </div>
            <div class="field">
              <label for="cfg-koofr-pw">WebDAV App Password (not your login password)</label>
              <PasswordInput
                id="cfg-koofr-pw"
                placeholder="Koofr → Preferences → Password → App passwords"
                bind:value={settings.koofr.app_password}
              />
            </div>
          {:else}
            <div class="field-row">
              <div class="field">
                <label for="cfg-b2-bucket">Private bucket name</label>
                <input
                  id="cfg-b2-bucket"
                  class="input"
                  autocapitalize="none"
                  autocorrect="off"
                  spellcheck="false"
                  bind:value={settings.b2.bucket}
                />
              </div>
              <div class="field">
                <label for="cfg-b2-region">Region</label>
                <input
                  id="cfg-b2-region"
                  class="input"
                  autocapitalize="none"
                  autocorrect="off"
                  spellcheck="false"
                  placeholder="us-west-004"
                  bind:value={settings.b2.region}
                />
              </div>
            </div>
            <div class="field">
              <label for="cfg-b2-endpoint">S3 Endpoint URL</label>
              <input
                id="cfg-b2-endpoint"
                class="input"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                placeholder="https://s3.us-west-004.backblazeb2.com"
                bind:value={settings.b2.endpoint}
              />
            </div>
            <div class="field-row">
              <div class="field">
                <label for="cfg-b2-keyid">Application Key ID</label>
                <input
                  id="cfg-b2-keyid"
                  class="input"
                  autocapitalize="none"
                  autocorrect="off"
                  spellcheck="false"
                  bind:value={settings.b2.key_id}
                />
              </div>
              <div class="field">
                <label for="cfg-b2-secret">Application Key</label>
                <PasswordInput
                  id="cfg-b2-secret"
                  bind:value={settings.b2.application_key}
                />
              </div>
            </div>
          {/if}

          <div class="meta-box" style="gap:9px;">
            <strong class="box-heading">Automation</strong>
            <label class="checkbox-row">
              <input type="checkbox" bind:checked={settings.auto_sync_on_unlock} />
              <span>Sync automatically when unlocking vault</span>
            </label>
            <label class="checkbox-row">
              <input type="checkbox" bind:checked={settings.auto_sync_on_save} />
              <span>Auto-sync 4s after saving edits</span>
            </label>
            <hr class="section-divider" />
            <button type="button" class="btn btn-secondary" disabled={mirroring} onclick={runMirror}>
              <Icon name="sync" size={14} className={mirroring ? "spin" : ""} />
              {mirroring ? "Mirroring both clouds…" : "Mirror to Both Clouds (Koofr + B2)"}
            </button>
            <hr class="section-divider" />
            <button
              type="button"
              class="collapse-btn"
              onclick={() => (showPairing = !showPairing)}
            >
              <Icon name="smartphone" size={14} />
              <span>{showPairing ? "Hide device pairing link" : "Link another device (no re-typing)"}</span>
            </button>
            {#if showPairing}
              <div class="form-stack" style="gap:8px;margin-top:2px;">
                <p class="rotate-tip">
                  Packs your Koofr / B2 setup into an <strong>Argon2id + AES-256-GCM</strong> encrypted code so your phone auto-fills everything in one tap.
                </p>
                <div style="display:flex;gap:8px;align-items:flex-end;">
                  <div class="field" style="flex:1;">
                    <label for="exp-pair-pin">Temporary pairing PIN (6+ chars)</label>
                    <PasswordInput id="exp-pair-pin" placeholder="e.g. 482910" bind:value={pairPin} />
                  </div>
                  <button
                    type="button"
                    class="btn btn-primary"
                    disabled={pairBusy}
                    onclick={generatePairing}
                  >
                    {pairBusy ? "Encrypting…" : "Generate"}
                  </button>
                </div>
                {#if generatedCode}
                  {#if pairQrDataUrl}
                    <div class="qr-frame">
                      <img src={pairQrDataUrl} alt="Encrypted pairing QR code" width="220" height="220" />
                      <span class="qr-caption">
                        On Android: <strong>Cloud Login → Scan QR from PC</strong>, then enter your PIN
                      </span>
                    </div>
                  {/if}
                  <textarea
                    class="input mono"
                    rows="2"
                    readonly
                    value={generatedCode}
                  ></textarea>
                  <div style="display:flex;gap:8px;flex-wrap:wrap;">
                    <button type="button" class="btn btn-secondary" onclick={copyPairing}>
                      <Icon name={pairCopied ? "check" : "copy"} size={14} />
                      {pairCopied ? "Copied" : "Copy Code"}
                    </button>
                    <button type="button" class="btn btn-secondary" onclick={downloadPairingFile}>
                      <Icon name="download" size={14} />
                      Save .rnlink File
                    </button>
                  </div>
                {/if}
              </div>
            {/if}
          </div>
        {:else if tab === "security"}
          {#if cloudPrefix}
            <div class="meta-box">
              <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
                <strong class="box-heading">Encrypted Cloud Prefix</strong>
                <span class="vault-pill">key v{keyVersion}</span>
              </div>
              <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-top:2px;">
                <span class="mono" style="color:var(--ink-primary);">{cloudPrefix}</span>
                <button type="button" class="btn btn-ghost" onclick={copyPrefix}>
                  <Icon name={copied ? "check" : "copy"} size={14} />
                  {copied ? "Copied" : "Copy"}
                </button>
              </div>
            </div>
          {/if}

          <div class="meta-box" style="gap:10px;">
            <div class="setting-row">
              <label for="cfg-autolock">Auto-lock when idle</label>
              <select id="cfg-autolock" class="select" bind:value={localAutoLock}>
                <option value={0}>Off</option>
                <option value={5}>5 min</option>
                <option value={15}>15 min</option>
                <option value={30}>30 min</option>
              </select>
            </div>

            <hr class="section-divider" />

            <button
              type="button"
              class="collapse-btn"
              onclick={() => (showRotate = !showRotate)}
            >
              <Icon name="key" size={14} />
              <span>{showRotate ? "Hide passphrase rotation" : "Change passphrase or secret salt"}</span>
            </button>

            {#if showRotate}
              <div class="form-stack" style="margin-top:4px;gap:9px;">
                <div class="field-row">
                  <div class="field">
                    <label for="rot-cur-pass">Current passphrase</label>
                    <PasswordInput id="rot-cur-pass" autocomplete="current-password" bind:value={curPass} />
                  </div>
                  {#if hasUserSalt}
                    <div class="field">
                      <label for="rot-cur-salt">Current salt</label>
                      <PasswordInput id="rot-cur-salt" bind:value={curSalt} />
                    </div>
                  {/if}
                </div>
                <div class="field-row">
                  <div class="field">
                    <label for="rot-new-pass">New passphrase (8+ chars)</label>
                    <PasswordInput id="rot-new-pass" autocomplete="new-password" bind:value={newPass} />
                  </div>
                  <div class="field">
                    <label for="rot-new-salt">New secret salt (opt.)</label>
                    <PasswordInput id="rot-new-salt" placeholder="Optional" bind:value={newSalt} />
                  </div>
                </div>
                <p class="rotate-tip">
                  After rotating, tap <strong>Sync</strong> here. On Android (or another PC), open the <strong>Re-sync</strong> tab on the lock screen to pull the new key safely.
                </p>
                <button type="button" class="btn btn-secondary" disabled={rotating} onclick={runRotation}>
                  {rotating ? "Re-encrypting vault…" : "Rotate Key & Re-Encrypt Vault"}
                </button>
              </div>
            {/if}
          </div>

          <div class="alert alert-info">
            <Icon name="shield" size={16} />
            <span>Notes & attachments are encrypted locally with <strong>Argon2id + AES-256-GCM</strong>. Credentials never leave this device.</span>
          </div>

          <button type="button" class="btn btn-secondary" onclick={exportAllBackup}>
            <Icon name="download" size={14} />
            Export All Notes (.md backup)
          </button>
        {:else}
          <div class="meta-box update-summary-box">
            <div class="update-version-row">
              <div>
                <div class="box-heading">Installed Version</div>
                <div class="installed-version">Rust Notes v{appInfo?.version ?? "—"}</div>
              </div>
              <span class="platform-pill">{platformLabel(appInfo?.platform)}</span>
            </div>

            <label class="checkbox-row" style="margin-top:4px;">
              <input type="checkbox" bind:checked={settings.auto_check_updates} />
              <span>Check for updates on startup (public GitHub Releases — no setup needed)</span>
            </label>

            <details class="optional-details">
              <summary>Advanced: custom GitHub token (optional)</summary>
              <div class="field" style="margin-top:8px;">
                <label for="cfg-gh-token">Read-only token (only needed if using a private fork)</label>
                <PasswordInput
                  id="cfg-gh-token"
                  placeholder="Optional"
                  bind:value={settings.github_update_token}
                />
              </div>
            </details>

            <button
              type="button"
              class="btn btn-primary"
              disabled={checkingUpdate}
              onclick={runUpdateCheck}
            >
              <Icon name={checkingUpdate ? "sync" : "arrow-up-circle"} size={15} className={checkingUpdate ? "spin" : ""} />
              {checkingUpdate ? "Checking GitHub Releases…" : "Check for Updates"}
            </button>
          </div>

          {#if updateResult}
            <div
              class={[
                "update-result-card",
                {
                  available: updateResult.status === "update_available",
                  current: updateResult.status === "up_to_date",
                },
              ]}
            >
              <div class="update-result-head">
                <Icon
                  name={updateResult.status === "update_available" ? "arrow-up-circle" : updateResult.status === "up_to_date" ? "check" : "cloud"}
                  size={16}
                />
                <strong>
                  {#if updateResult.status === "update_available"}
                    v{updateResult.latest_version} available
                  {:else if updateResult.status === "up_to_date"}
                    Up to date
                  {:else}
                    No release detected
                  {/if}
                </strong>
              </div>
              <p class="update-result-msg">{updateResult.message}</p>
              {#if updateResult.release_notes}
                <pre class="release-notes-box">{updateResult.release_notes}</pre>
              {/if}
              <div class="update-result-actions">
                {#if updateResult.download_url && updateResult.asset_name}
                  <button
                    type="button"
                    class="btn btn-primary"
                    disabled={downloadingUpdate}
                    onclick={downloadInstaller}
                  >
                    <Icon name={downloadingUpdate ? "sync" : "download"} size={14} className={downloadingUpdate ? "spin" : ""} />
                    {downloadingUpdate ? "Downloading…" : `Download ${updateResult.asset_name}`}
                  </button>
                  <button
                    type="button"
                    class="btn btn-ghost"
                    title="Copy direct download URL"
                    onclick={() => copyUrl(updateResult.download_url!)}
                  >
                    <Icon name="copy" size={14} />
                    Copy Link
                  </button>
                {/if}
                {#if updateResult.release_url}
                  <button
                    type="button"
                    class="btn btn-secondary"
                    onclick={() => openReleases(updateResult.release_url!)}
                  >
                    <Icon name="external-link" size={14} />
                    Open Releases
                  </button>
                {/if}
              </div>
              {#if downloadedPath}
                <div class="downloaded-box">
                  <div class="downloaded-meta">
                    <Icon name="check" size={14} />
                    <span>Saved ({formatMb(downloadedSize)}): <code class="mono">{downloadedPath}</code></span>
                  </div>
                  {#if appInfo?.platform !== "android"}
                    <button type="button" class="btn btn-primary" onclick={launchInstaller}>
                      Run Installer
                    </button>
                  {:else}
                    <span class="rotate-tip">Open your Android <strong>Downloads</strong> app to install the APK.</span>
                  {/if}
                </div>
              {/if}
            </div>
          {/if}
        {/if}

        <div class="modal-actions" style="justify-content:flex-end;">
          <button type="button" class="btn btn-secondary" onclick={onClose}>Close</button>
          <button type="submit" class="btn btn-primary" disabled={saving}>
            {saving ? "Saving…" : "Save Settings"}
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

<script lang="ts">
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import PasswordInput from "./PasswordInput.svelte";
  import { defaultCloudSettings, type CloudSettings, type VaultStatus } from "./types";

  let {
    cloudPrefix,
    hasUserSalt,
    keyVersion,
    autoLockMinutes,
    onClose,
    onSaved,
    onRotated,
    onMirrored,
    onToast,
  }: {
    cloudPrefix: string | null;
    hasUserSalt: boolean;
    keyVersion: number;
    autoLockMinutes: number;
    onClose: () => void;
    onSaved: (settings: CloudSettings, autoLockMins: number) => void;
    onRotated: (nextStatus: VaultStatus) => void;
    onMirrored: () => void;
    onToast: (message: string, isError?: boolean) => void;
  } = $props();

  let settings = $state<CloudSettings>(defaultCloudSettings());
  let localAutoLock = $state(0);
  let loading = $state(true);
  let saving = $state(false);
  let mirroring = $state(false);
  let error = $state("");
  let copied = $state(false);

  // Passphrase / salt rotation state
  let showRotate = $state(false);
  let rotating = $state(false);
  let curPass = $state("");
  let curSalt = $state("");
  let newPass = $state("");
  let newSalt = $state("");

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
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(e) => e.target === e.currentTarget && onClose()}
>
  <div class="modal-card" role="dialog" aria-modal="true" aria-labelledby="cloud-modal-title">
    <div class="modal-header">
      <h2 id="cloud-modal-title">Cloud & Vault Settings</h2>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onClose}>
        <Icon name="x" size={16} />
      </button>
    </div>

    {#if cloudPrefix}
      <div class="meta-box">
        <span>Isolated encrypted folder prefix (key v{keyVersion}):</span>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-top:2px;">
          <span class="mono" style="color:var(--ink-primary);">{cloudPrefix}</span>
          <button type="button" class="btn btn-ghost" onclick={copyPrefix}>
            <Icon name={copied ? "check" : "copy"} size={14} />
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
      </div>
    {/if}

    {#if error}
      <div class="alert alert-error">{error}</div>
    {/if}

    {#if loading}
      <p style="font-size:13px;color:var(--ink-muted);">Loading settings…</p>
    {:else}
      <form class="form-stack" onsubmit={save}>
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
          <strong style="font-size:11px;text-transform:uppercase;letter-spacing:0.06em;">Sync & Security</strong>
          <label class="checkbox-row">
            <input type="checkbox" bind:checked={settings.auto_sync_on_unlock} />
            <span>Sync automatically when unlocking vault</span>
          </label>
          <label class="checkbox-row">
            <input type="checkbox" bind:checked={settings.auto_sync_on_save} />
            <span>Auto-sync 4s after saving edits</span>
          </label>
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

          <button type="button" class="btn btn-secondary" disabled={mirroring} onclick={runMirror}>
            <Icon name="sync" size={14} className={mirroring ? "spin" : ""} />
            {mirroring ? "Mirroring both clouds…" : "Mirror to Both Clouds (Koofr + B2)"}
          </button>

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
          <span>Notes & attachments are encrypted locally with <strong>Argon2id + AES-256-GCM</strong>. Credentials stay only on this device.</span>
        </div>

        <div class="modal-actions">
          <button type="button" class="btn btn-ghost" onclick={exportAllBackup}>
            <Icon name="download" size={14} />
            Export All .md
          </button>
          <div style="display:flex;gap:8px;">
            <button type="button" class="btn btn-secondary" onclick={onClose}>Cancel</button>
            <button type="submit" class="btn btn-primary" disabled={saving}>
              {saving ? "Saving…" : "Save Settings"}
            </button>
          </div>
        </div>
      </form>
    {/if}
  </div>
</div>

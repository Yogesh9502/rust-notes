<script lang="ts">
  import { api } from "./api";
  import { defaultCloudSettings, type CloudSettings } from "./types";

  let {
    cloudPrefix,
    onClose,
    onSaved,
  }: {
    cloudPrefix: string | null;
    onClose: () => void;
    onSaved: (activeProvider: "koofr" | "b2") => void;
  } = $props();

  let settings = $state<CloudSettings>(defaultCloudSettings());
  let loading = $state(true);
  let saving = $state(false);
  let error = $state("");
  let copied = $state(false);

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
      onSaved(settings.active_provider);
      onClose();
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  async function copyPrefix() {
    if (!cloudPrefix) return;
    await navigator.clipboard.writeText(cloudPrefix);
    copied = true;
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
      <h2 id="cloud-modal-title">Cloud Sync Settings</h2>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onClose}>✕</button>
    </div>

    {#if cloudPrefix}
      <div class="meta-box">
        <span>Isolated encrypted folder prefix in your cloud:</span>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-top:2px;">
          <span class="mono" style="color:var(--ink-primary);">{cloudPrefix}</span>
          <button type="button" class="btn btn-ghost" onclick={copyPrefix}>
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
            <input id="cfg-koofr-url" class="input" bind:value={settings.koofr.base_url} />
          </div>
          <div class="field">
            <label for="cfg-koofr-email">Koofr account email</label>
            <input
              id="cfg-koofr-email"
              class="input"
              type="email"
              placeholder="you@example.com"
              bind:value={settings.koofr.email}
            />
          </div>
          <div class="field">
            <label for="cfg-koofr-pw">WebDAV App Password (not your login password)</label>
            <input
              id="cfg-koofr-pw"
              class="input"
              type="password"
              placeholder="Koofr → Preferences → Password → App passwords"
              bind:value={settings.koofr.app_password}
            />
          </div>
        {:else}
          <div class="field-row">
            <div class="field">
              <label for="cfg-b2-bucket">Private bucket name</label>
              <input id="cfg-b2-bucket" class="input" bind:value={settings.b2.bucket} />
            </div>
            <div class="field">
              <label for="cfg-b2-region">Region</label>
              <input
                id="cfg-b2-region"
                class="input"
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
              placeholder="https://s3.us-west-004.backblazeb2.com"
              bind:value={settings.b2.endpoint}
            />
          </div>
          <div class="field-row">
            <div class="field">
              <label for="cfg-b2-keyid">Application Key ID</label>
              <input id="cfg-b2-keyid" class="input" bind:value={settings.b2.key_id} />
            </div>
            <div class="field">
              <label for="cfg-b2-secret">Application Key</label>
              <input
                id="cfg-b2-secret"
                class="input"
                type="password"
                bind:value={settings.b2.application_key}
              />
            </div>
          </div>
        {/if}

        <div class="alert alert-info">
          Notes are encrypted locally with <strong>Argon2id + AES-256-GCM</strong> before upload. Credentials are saved only on this device.
        </div>

        <div class="modal-actions">
          <button type="button" class="btn btn-secondary" onclick={onClose}>Cancel</button>
          <button type="submit" class="btn btn-primary" disabled={saving}>
            {saving ? "Saving…" : "Save Settings"}
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

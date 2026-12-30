<script lang="ts">
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import { defaultCloudSettings, type CloudSettings, type SyncReport, type VaultStatus } from "./types";

  let {
    status,
    theme,
    onToggleTheme,
    onUnlocked,
  }: {
    status: VaultStatus;
    theme: "light" | "dark";
    onToggleTheme: () => void;
    onUnlocked: (newStatus: VaultStatus, syncMessage?: string) => void;
  } = $props();

  type Mode = "unlock" | "create" | "cloud";
  let mode = $state<Mode>("unlock");

  let accountLabel = $state("");
  let passphrase = $state("");
  let userSalt = $state("");
  let useExtraSalt = $state(false);
  let cloudSettings = $state<CloudSettings>(defaultCloudSettings());

  let busy = $state(false);
  let error = $state("");

  $effect(() => {
    mode = status.exists ? "unlock" : "create";
    error = "";
  });

  function switchMode(next: Mode) {
    mode = next;
    error = "";
    passphrase = "";
    userSalt = "";
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    error = "";
    busy = true;
    try {
      if (mode === "unlock") {
        const next = await api.unlockVault(
          passphrase,
          status.has_user_salt ? userSalt : undefined,
        );
        onUnlocked(next);
      } else if (mode === "create") {
        const next = await api.createVault(
          accountLabel,
          passphrase,
          useExtraSalt ? userSalt : undefined,
        );
        onUnlocked(next);
      } else {
        const [next, report]: [VaultStatus, SyncReport] = await api.loginFromCloud(
          accountLabel,
          passphrase,
          userSalt || undefined,
          cloudSettings,
        );
        onUnlocked(next, `Signed in via ${report.provider} — pulled ${report.downloaded} note(s).`);
      }
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="gate-backdrop">
  <div class="gate-card">
    <div class="gate-header">
      <div class="brand">
        <div class="brand-mark" aria-hidden="true">RN</div>
        <div>
          <h1 class="brand-title">Rust Notes</h1>
          <p class="brand-sub">Zero-knowledge encrypted vault</p>
        </div>
      </div>
      <button
        type="button"
        class="icon-btn"
        title="Toggle light/dark theme"
        aria-label="Toggle theme"
        onclick={onToggleTheme}
      >
        <Icon name={theme === "dark" ? "sun" : "moon"} size={17} />
      </button>
    </div>

    <div class="segmented" role="tablist" aria-label="Vault action">
      <button
        type="button"
        role="tab"
        aria-selected={mode === "unlock"}
        class={{ active: mode === "unlock" }}
        disabled={!status.exists}
        onclick={() => switchMode("unlock")}
      >
        Unlock
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={mode === "create"}
        class={{ active: mode === "create" }}
        onclick={() => switchMode("create")}
      >
        New Vault
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={mode === "cloud"}
        class={{ active: mode === "cloud" }}
        onclick={() => switchMode("cloud")}
      >
        Cloud Login
      </button>
    </div>

    {#if error}
      <div class="alert alert-error" role="alert">{error}</div>
    {/if}

    <form class="form-stack" onsubmit={handleSubmit}>
      {#if mode === "unlock"}
        <div class="meta-box">
          <span>Account: <strong>{status.account_label}</strong></span>
          {#if status.cloud_prefix}
            <span class="mono">{status.cloud_prefix}</span>
          {/if}
        </div>

        <div class="field">
          <label for="unlock-pass">Passphrase</label>
          <input
            id="unlock-pass"
            class="input"
            type="password"
            autocomplete="current-password"
            placeholder="Enter your vault passphrase"
            bind:value={passphrase}
            required
          />
        </div>

        {#if status.has_user_salt}
          <div class="field">
            <label for="unlock-salt">Secret salt / pepper</label>
            <input
              id="unlock-salt"
              class="input"
              type="password"
              placeholder="Required for this account"
              bind:value={userSalt}
              required
            />
          </div>
        {/if}

        <button class="btn btn-primary" type="submit" disabled={busy}>
          <Icon name="lock" size={15} />
          {busy ? "Unlocking…" : "Unlock Vault"}
        </button>
      {:else if mode === "create"}
        <div class="field">
          <label for="create-account">Account email or label</label>
          <input
            id="create-account"
            class="input"
            type="text"
            placeholder="you@example.com"
            bind:value={accountLabel}
            required
          />
        </div>

        <div class="field">
          <label for="create-pass">Passphrase (min 8 characters)</label>
          <input
            id="create-pass"
            class="input"
            type="password"
            autocomplete="new-password"
            minlength="8"
            placeholder="Choose a strong passphrase"
            bind:value={passphrase}
            required
          />
        </div>

        <label class="checkbox-row">
          <input type="checkbox" bind:checked={useExtraSalt} />
          <span>Add an extra secret salt / pepper (optional)</span>
        </label>

        {#if useExtraSalt}
          <div class="field">
            <label for="create-salt">Secret salt / pepper</label>
            <input
              id="create-salt"
              class="input"
              type="password"
              placeholder="Required on every device to decrypt"
              bind:value={userSalt}
              required
            />
          </div>
        {/if}

        <div class="alert alert-warn">
          Zero-knowledge encryption has <strong>no password reset</strong>. Remember your passphrase{useExtraSalt ? " and secret salt" : ""} to unlock on other devices.
        </div>

        <button class="btn btn-primary" type="submit" disabled={busy || status.exists}>
          <Icon name="shield" size={15} />
          {busy ? "Creating encrypted vault…" : status.exists ? "Vault already exists locally" : "Create Account Vault"}
        </button>
      {:else}
        <div class="field">
          <label for="cloud-account">Account email or label</label>
          <input
            id="cloud-account"
            class="input"
            type="text"
            placeholder="Same email used on your first device"
            bind:value={accountLabel}
            required
          />
        </div>

        <div class="field-row">
          <div class="field">
            <label for="cloud-pass">Vault passphrase</label>
            <input
              id="cloud-pass"
              class="input"
              type="password"
              bind:value={passphrase}
              required
            />
          </div>
          <div class="field">
            <label for="cloud-salt">Secret salt (if used)</label>
            <input
              id="cloud-salt"
              class="input"
              type="password"
              placeholder="Optional"
              bind:value={userSalt}
            />
          </div>
        </div>

        <div class="segmented two" role="tablist" aria-label="Cloud provider">
          <button
            type="button"
            class={{ active: cloudSettings.active_provider === "koofr" }}
            onclick={() => (cloudSettings.active_provider = "koofr")}
          >
            Koofr (WebDAV)
          </button>
          <button
            type="button"
            class={{ active: cloudSettings.active_provider === "b2" }}
            onclick={() => (cloudSettings.active_provider = "b2")}
          >
            Backblaze B2 (S3)
          </button>
        </div>

        {#if cloudSettings.active_provider === "koofr"}
          <div class="field">
            <label for="login-koofr-email">Koofr email</label>
            <input
              id="login-koofr-email"
              class="input"
              type="email"
              placeholder="you@example.com"
              bind:value={cloudSettings.koofr.email}
              required
            />
          </div>
          <div class="field">
            <label for="login-koofr-pw">Koofr WebDAV app password</label>
            <input
              id="login-koofr-pw"
              class="input"
              type="password"
              placeholder="Koofr → Preferences → Password → App passwords"
              bind:value={cloudSettings.koofr.app_password}
              required
            />
          </div>
        {:else}
          <div class="field-row">
            <div class="field">
              <label for="login-b2-bucket">Bucket name</label>
              <input id="login-b2-bucket" class="input" bind:value={cloudSettings.b2.bucket} required />
            </div>
            <div class="field">
              <label for="login-b2-region">Region</label>
              <input id="login-b2-region" class="input" placeholder="us-west-004" bind:value={cloudSettings.b2.region} required />
            </div>
          </div>
          <div class="field">
            <label for="login-b2-endpoint">S3 Endpoint</label>
            <input id="login-b2-endpoint" class="input" placeholder="https://s3.us-west-004.backblazeb2.com" bind:value={cloudSettings.b2.endpoint} required />
          </div>
          <div class="field-row">
            <div class="field">
              <label for="login-b2-keyid">Key ID</label>
              <input id="login-b2-keyid" class="input" bind:value={cloudSettings.b2.key_id} required />
            </div>
            <div class="field">
              <label for="login-b2-secret">Application Key</label>
              <input id="login-b2-secret" class="input" type="password" bind:value={cloudSettings.b2.application_key} required />
            </div>
          </div>
        {/if}

        <button class="btn btn-primary" type="submit" disabled={busy || status.exists}>
          <Icon name="cloud" size={15} />
          {busy ? "Signing in & downloading…" : status.exists ? "Vault already exists locally" : "Sign In & Pull Notes"}
        </button>
      {/if}
    </form>
  </div>
</div>

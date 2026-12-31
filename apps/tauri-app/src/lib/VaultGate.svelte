<script lang="ts">
  import jsQR from "jsqr";
  import logoUrl from "../assets/logo.png";
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import PasswordInput from "./PasswordInput.svelte";
  import {
    defaultCloudSettings,
    type CloudSettings,
    type SyncReport,
    type VaultStatus,
  } from "./types";

  type Mode = "unlock" | "create" | "cloud";

  let {
    status,
    theme,
    appVersion = "",
    initialMode,
    initialNotice = "",
    onToggleTheme,
    onUnlocked,
  }: {
    status: VaultStatus;
    theme: "light" | "sepia" | "slate" | "dark" | "oled";
    appVersion?: string;
    initialMode?: Mode;
    initialNotice?: string;
    onToggleTheme: () => void;
    onUnlocked: (newStatus: VaultStatus, syncMessage?: string) => void;
  } = $props();

  let mode = $state<Mode>("unlock");
  let modeInitialized = $state(false);

  let accountLabel = $state("");
  let passphrase = $state("");
  let userSalt = $state("");
  let useExtraSalt = $state(false);
  let cloudSettings = $state<CloudSettings>(defaultCloudSettings());
  let savedCloudLoaded = $state(false);

  let busy = $state(false);
  let error = $state("");
  let notice = $state("");

  // Optional one-tap device pairing import (auto-fills Koofr/B2 settings from PC)
  let showPairingImport = $state(false);
  let pairingCode = $state("");
  let pairingPin = $state("");
  let pairingBusy = $state(false);
  let qrScanning = $state(false);
  let pairingFileEl = $state<HTMLInputElement | undefined>(undefined);
  let qrInputEl = $state<HTMLInputElement | undefined>(undefined);

  $effect(() => {
    if (!modeInitialized) {
      mode = initialMode ?? (status.exists ? "unlock" : "create");
      notice = initialNotice;
      modeInitialized = true;
    }
  });

  // Pre-fill account label & previously saved cloud settings so re-syncing on Android is 1 tap.
  $effect(() => {
    if (!accountLabel && status.account_label) {
      accountLabel = status.account_label;
    }
  });

  $effect(() => {
    if (mode === "cloud" && !savedCloudLoaded) {
      savedCloudLoaded = true;
      api
        .getCloudSettings()
        .then((s) => {
          cloudSettings = s;
        })
        .catch(() => {
          // Ignore missing cloud settings on fresh device.
        });
    }
  });

  function switchMode(next: Mode) {
    mode = next;
    error = "";
    if (next !== "cloud") {
      notice = "";
    }
    passphrase = "";
    userSalt = "";
  }

  async function onPairingFilePicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    pairingCode = (await file.text()).trim();
  }

  async function onQrImagePicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    qrScanning = true;
    error = "";
    try {
      const url = URL.createObjectURL(file);
      const img = await new Promise<HTMLImageElement>((resolve, reject) => {
        const el = new Image();
        el.onload = () => resolve(el);
        el.onerror = () => reject(new Error("Could not read selected image."));
        el.src = url;
      });
      URL.revokeObjectURL(url);

      const maxDim = 1400;
      const scale = Math.min(1, maxDim / Math.max(img.width, img.height));
      const w = Math.max(1, Math.round(img.width * scale));
      const h = Math.max(1, Math.round(img.height * scale));
      const canvas = document.createElement("canvas");
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("Canvas unavailable.");
      ctx.drawImage(img, 0, 0, w, h);
      const imgData = ctx.getImageData(0, 0, w, h);
      const decoded = jsQR(imgData.data, w, h, { inversionAttempts: "attemptBoth" });
      if (!decoded || !decoded.data.trim().startsWith("RNP1:")) {
        throw new Error(
          "No Rust Notes QR code found. Try moving closer to the screen with less glare, or paste the RNP1: code.",
        );
      }
      pairingCode = decoded.data.trim();
      notice = "QR code scanned! Enter your pairing PIN and tap Decrypt & Auto-fill.";
    } catch (err) {
      error = String(err);
    } finally {
      qrScanning = false;
    }
  }

  async function applyPairingImport() {
    if (!pairingCode.trim() || pairingPin.trim().length < 6) {
      error = "Paste your RNP1:... pairing code (or load a .rnlink file) and enter your 6+ char PIN.";
      return;
    }
    pairingBusy = true;
    error = "";
    try {
      const payload = await api.importPairingCode(pairingCode, pairingPin);
      accountLabel = payload.account_label;
      cloudSettings = payload.settings;
      showPairingImport = false;
      pairingCode = "";
      pairingPin = "";
      notice = `Cloud settings auto-filled (${payload.settings.active_provider === "koofr" ? "Koofr" : "Backblaze B2"}). Now enter your vault passphrase${payload.has_user_salt ? " + secret salt" : ""} to sign in.`;
    } catch (err) {
      error = String(err);
    } finally {
      pairingBusy = false;
    }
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
        const replacing = status.exists;
        const [next, report]: [VaultStatus, SyncReport] = await api.loginFromCloud(
          accountLabel.trim(),
          passphrase,
          userSalt || undefined,
          cloudSettings,
          replacing,
        );
        onUnlocked(
          next,
          replacing
            ? `Re-synced from ${report.provider} (key v${next.key_version}) — pulled ${report.downloaded} note(s).`
            : `Signed in via ${report.provider} — pulled ${report.downloaded} note(s).`,
        );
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
        <div class="brand-mark" aria-hidden="true">
          <img src={logoUrl} alt="" />
        </div>
        <div>
          <div style="display:flex;align-items:center;gap:7px;">
            <h1 class="brand-title">Rust Notes</h1>
            {#if appVersion}
              <span class="version-pill">v{appVersion}</span>
            {/if}
          </div>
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
        <Icon name={theme === "dark" || theme === "oled" ? "sun" : "moon"} size={17} />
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
        {status.exists ? "Re-sync" : "Cloud Login"}
      </button>
    </div>

    {#if notice}
      <div class="alert alert-info">
        <Icon name="sync" size={15} />
        <span>{notice}</span>
      </div>
    {/if}

    {#if error}
      <div class="alert alert-error" role="alert">{error}</div>
    {/if}

    <form class="form-stack" onsubmit={handleSubmit}>
      {#if mode === "unlock"}
        <div class="meta-box">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;">
            <span>Account: <strong>{status.account_label}</strong></span>
            <span class="vault-pill">key v{status.key_version}</span>
          </div>
          {#if status.cloud_prefix}
            <span class="mono">{status.cloud_prefix}</span>
          {/if}
        </div>

        <div class="field">
          <label for="unlock-pass">Passphrase</label>
          <PasswordInput
            id="unlock-pass"
            autocomplete="current-password"
            placeholder="Enter your vault passphrase"
            bind:value={passphrase}
            required
          />
        </div>

        {#if status.has_user_salt}
          <div class="field">
            <label for="unlock-salt">Secret salt / pepper</label>
            <PasswordInput
              id="unlock-salt"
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

        <button
          type="button"
          class="gate-link-btn"
          onclick={() => switchMode("cloud")}
        >
          Changed passphrase on desktop? Re-sync from cloud
        </button>
      {:else if mode === "create"}
        <div class="field">
          <label for="create-account">Account email or label</label>
          <input
            id="create-account"
            class="input"
            type="text"
            autocapitalize="none"
            autocorrect="off"
            spellcheck="false"
            placeholder="you@example.com"
            bind:value={accountLabel}
            required
          />
        </div>

        <div class="field">
          <label for="create-pass">Passphrase (min 8 characters)</label>
          <PasswordInput
            id="create-pass"
            autocomplete="new-password"
            minlength={8}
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
            <PasswordInput
              id="create-salt"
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
        {#if status.exists}
          <div class="alert alert-warn">
            Enter your <strong>latest cloud passphrase</strong> (and salt if enabled). Your local vault (key v{status.key_version}) is only replaced <strong>after</strong> the cloud verifies your new credentials.
          </div>
        {:else}
          <div class="pairing-intro">
            <span>
              No central server — your own <strong>Koofr / B2</strong> stores the encrypted notes, so connect it once on this device.
            </span>
          </div>
        {/if}

        <button
          type="button"
          class="btn btn-secondary pairing-toggle-btn"
          onclick={() => (showPairingImport = !showPairingImport)}
        >
          <Icon name="smartphone" size={14} />
          {showPairingImport ? "Hide PC Link Import" : "Scan QR / Auto-fill from PC (Easiest)"}
        </button>

        {#if showPairingImport}
          <div class="meta-box" style="gap:9px;">
            <span style="font-size:12px;">
              On your PC, open <strong>Settings → Cloud Sync → Link another device</strong> to show a PIN-locked QR code (or save a <code>.rnlink</code> file).
            </span>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button
                type="button"
                class="btn btn-primary"
                style="flex:1;"
                disabled={qrScanning}
                onclick={() => qrInputEl?.click()}
              >
                <Icon name={qrScanning ? "sync" : "smartphone"} size={14} className={qrScanning ? "spin" : ""} />
                {qrScanning ? "Reading QR…" : "Scan QR Photo / Screenshot"}
              </button>
              <button
                type="button"
                class="btn btn-secondary"
                onclick={() => pairingFileEl?.click()}
              >
                Load .rnlink
              </button>
              <input
                bind:this={qrInputEl}
                type="file"
                accept="image/*"
                capture="environment"
                style="display:none;"
                onchange={onQrImagePicked}
              />
              <input
                bind:this={pairingFileEl}
                type="file"
                accept=".rnlink,.txt"
                style="display:none;"
                onchange={onPairingFilePicked}
              />
            </div>
            <div class="field">
              <label for="pair-code-input">Or paste pairing code (RNP1:...)</label>
              <textarea
                id="pair-code-input"
                class="input mono"
                rows="2"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                placeholder="RNP1:..."
                bind:value={pairingCode}
              ></textarea>
            </div>
            <div class="field">
              <label for="pair-pin-input">Pairing PIN (6+ chars)</label>
              <PasswordInput id="pair-pin-input" placeholder="Temporary PIN from PC" bind:value={pairingPin} />
            </div>
            <button
              type="button"
              class="btn btn-primary"
              disabled={pairingBusy}
              onclick={applyPairingImport}
            >
              {pairingBusy ? "Decrypting link…" : "Decrypt & Auto-fill Cloud Settings"}
            </button>
          </div>
        {/if}

        <div class="field">
          <label for="cloud-account">Account email or label</label>
          <input
            id="cloud-account"
            class="input"
            type="text"
            autocapitalize="none"
            autocorrect="off"
            spellcheck="false"
            placeholder="Same email used on your desktop"
            bind:value={accountLabel}
            required
          />
        </div>

        <div class="field-row">
          <div class="field">
            <label for="cloud-pass">Vault passphrase</label>
            <PasswordInput
              id="cloud-pass"
              autocomplete="current-password"
              placeholder="Latest passphrase"
              bind:value={passphrase}
              required
            />
          </div>
          <div class="field">
            <label for="cloud-salt">Secret salt (if used)</label>
            <PasswordInput
              id="cloud-salt"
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
              autocapitalize="none"
              autocorrect="off"
              spellcheck="false"
              placeholder="you@example.com"
              bind:value={cloudSettings.koofr.email}
              required
            />
          </div>
          <div class="field">
            <label for="login-koofr-pw">Koofr WebDAV app password</label>
            <PasswordInput
              id="login-koofr-pw"
              placeholder="Koofr → Preferences → Password → App passwords"
              bind:value={cloudSettings.koofr.app_password}
              required
            />
          </div>
        {:else}
          <div class="field-row">
            <div class="field">
              <label for="login-b2-bucket">Bucket name</label>
              <input
                id="login-b2-bucket"
                class="input"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                bind:value={cloudSettings.b2.bucket}
                required
              />
            </div>
            <div class="field">
              <label for="login-b2-region">Region</label>
              <input
                id="login-b2-region"
                class="input"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                placeholder="us-west-004"
                bind:value={cloudSettings.b2.region}
                required
              />
            </div>
          </div>
          <div class="field">
            <label for="login-b2-endpoint">S3 Endpoint</label>
            <input
              id="login-b2-endpoint"
              class="input"
              autocapitalize="none"
              autocorrect="off"
              spellcheck="false"
              placeholder="https://s3.us-west-004.backblazeb2.com"
              bind:value={cloudSettings.b2.endpoint}
              required
            />
          </div>
          <div class="field-row">
            <div class="field">
              <label for="login-b2-keyid">Key ID</label>
              <input
                id="login-b2-keyid"
                class="input"
                autocapitalize="none"
                autocorrect="off"
                spellcheck="false"
                bind:value={cloudSettings.b2.key_id}
                required
              />
            </div>
            <div class="field">
              <label for="login-b2-secret">Application Key</label>
              <PasswordInput
                id="login-b2-secret"
                bind:value={cloudSettings.b2.application_key}
                required
              />
            </div>
          </div>
        {/if}

        <button class="btn btn-primary" type="submit" disabled={busy}>
          <Icon name={busy ? "sync" : "cloud"} size={15} className={busy ? "spin" : ""} />
          {#if busy}
            {status.exists ? "Verifying & replacing local vault…" : "Signing in & downloading…"}
          {:else}
            {status.exists ? "Re-sync & Replace Local Vault" : "Sign In & Pull Notes"}
          {/if}
        </button>
      {/if}
    </form>
  </div>
</div>

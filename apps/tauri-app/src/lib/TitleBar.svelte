<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import logoUrl from "../assets/logo.png";

  let {
    version = "",
    surface = "workspace",
  }: {
    version?: string;
    surface?: "workspace" | "gate";
  } = $props();

  let maximized = $state(false);
  const appWin = getCurrentWindow();

  $effect(() => {
    let unlisten: (() => void) | undefined;
    appWin
      .isMaximized()
      .then((val) => (maximized = val))
      .catch(() => {});
    appWin
      .onResized(async () => {
        try {
          maximized = await appWin.isMaximized();
        } catch {
          // ignore on non-desktop runtimes
        }
      })
      .then((fn) => (unlisten = fn))
      .catch(() => {});
    return () => {
      if (unlisten) unlisten();
    };
  });

  async function minimize() {
    try {
      await appWin.minimize();
    } catch {
      // ignore
    }
  }

  async function toggleMaximize() {
    try {
      await appWin.toggleMaximize();
      maximized = await appWin.isMaximized();
    } catch {
      // ignore
    }
  }

  async function close() {
    try {
      await appWin.close();
    } catch {
      // ignore
    }
  }

  function handleDoubleClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest(".win-ctrl-btn")) return;
    toggleMaximize();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<header
  class={["custom-titlebar", { gate: surface === "gate" }]}
  data-tauri-drag-region
  ondblclick={handleDoubleClick}
>
  <div class="titlebar-brand" data-tauri-drag-region>
    <img src={logoUrl} alt="" class="titlebar-logo" data-tauri-drag-region />
    <span class="titlebar-name" data-tauri-drag-region>Rust Notes</span>
    {#if version}
      <span class="titlebar-ver" data-tauri-drag-region>v{version}</span>
    {/if}
  </div>

  <div class="titlebar-spacer" data-tauri-drag-region></div>

  <div class="win-controls" aria-label="Window controls">
    <button
      type="button"
      class="win-ctrl-btn"
      title="Minimize"
      aria-label="Minimize window"
      onclick={minimize}
    >
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
        <line x1="1" y1="5.5" x2="9" y2="5.5" stroke="currentColor" stroke-width="1.2" />
      </svg>
    </button>
    <button
      type="button"
      class="win-ctrl-btn"
      title={maximized ? "Restore" : "Maximize"}
      aria-label={maximized ? "Restore window" : "Maximize window"}
      onclick={toggleMaximize}
    >
      {#if maximized}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <rect x="2.5" y="1" width="6.5" height="6.5" fill="none" stroke="currentColor" stroke-width="1.1" />
          <rect x="1" y="2.5" width="6.5" height="6.5" fill="var(--bg-sidebar)" stroke="currentColor" stroke-width="1.1" />
        </svg>
      {:else}
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
          <rect x="1.2" y="1.2" width="7.6" height="7.6" fill="none" stroke="currentColor" stroke-width="1.1" />
        </svg>
      {/if}
    </button>
    <button
      type="button"
      class="win-ctrl-btn close"
      title="Close"
      aria-label="Close window"
      onclick={close}
    >
      <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
        <path d="M1.5 1.5L8.5 8.5M8.5 1.5L1.5 8.5" stroke="currentColor" stroke-width="1.2" />
      </svg>
    </button>
  </div>
</header>

<script lang="ts">
  import Icon from "./Icon.svelte";
  import { NOTE_TEMPLATES, type NoteTemplate } from "./templates";
  import type { NoteSummary } from "./types";

  let {
    notes,
    onClose,
    onOpenNote,
    onNewNote,
    onSync,
    onToggleTheme,
    onToggleFocus,
    onOpenSettings,
    onLock,
  }: {
    notes: NoteSummary[];
    onClose: () => void;
    onOpenNote: (id: string) => void;
    onNewNote: (tpl?: NoteTemplate) => void;
    onSync: () => void;
    onToggleTheme: () => void;
    onToggleFocus: () => void;
    onOpenSettings: (tab: "appearance" | "cloud" | "security" | "updates") => void;
    onLock: () => void;
  } = $props();

  interface PaletteItem {
    id: string;
    group: "Actions" | "Notes" | "Templates";
    label: string;
    hint?: string;
    icon: "file" | "plus" | "sparkles" | "sync" | "moon" | "panel-left" | "settings" | "arrow-up-circle" | "lock";
    run: () => void;
  }

  let query = $state("");
  let selectedIndex = $state(0);
  let inputEl = $state<HTMLInputElement | undefined>(undefined);

  $effect(() => {
    inputEl?.focus();
  });

  let allItems = $derived.by((): PaletteItem[] => {
    const actions: PaletteItem[] = [
      { id: "act-new", group: "Actions", label: "New Note", hint: "Ctrl+N", icon: "plus", run: () => onNewNote() },
      { id: "act-sync", group: "Actions", label: "Sync Cloud Now", icon: "sync", run: onSync },
      { id: "act-theme", group: "Actions", label: "Toggle Light / Dark Theme", icon: "moon", run: onToggleTheme },
      { id: "act-focus", group: "Actions", label: "Toggle Focus Mode", hint: "Ctrl+\\", icon: "panel-left", run: onToggleFocus },
      { id: "act-settings", group: "Actions", label: "Open Settings (Cloud / Security)", icon: "settings", run: () => onOpenSettings("cloud") },
      { id: "act-updates", group: "Actions", label: "Check for Updates", icon: "arrow-up-circle", run: () => onOpenSettings("updates") },
      { id: "act-lock", group: "Actions", label: "Lock Vault", icon: "lock", run: onLock },
    ];

    const templates: PaletteItem[] = NOTE_TEMPLATES.filter((t) => t.id !== "blank").map((tpl) => ({
      id: `tpl-${tpl.id}`,
      group: "Templates",
      label: `New ${tpl.label}`,
      hint: tpl.description,
      icon: "sparkles",
      run: () => onNewNote(tpl),
    }));

    const noteItems: PaletteItem[] = notes.map((n) => ({
      id: `note-${n.id}`,
      group: "Notes",
      label: n.title || "Untitled note",
      hint: [n.folder, ...n.tags.map((t) => `#${t}`)].filter(Boolean).join(" · "),
      icon: "file",
      run: () => onOpenNote(n.id),
    }));

    return [...actions, ...templates, ...noteItems];
  });

  let filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return allItems.slice(0, 14);
    return allItems
      .filter(
        (item) =>
          item.label.toLowerCase().includes(q) ||
          (item.hint?.toLowerCase().includes(q) ?? false) ||
          item.group.toLowerCase().includes(q),
      )
      .slice(0, 20);
  });

  $effect(() => {
    if (selectedIndex >= filtered.length) {
      selectedIndex = Math.max(0, filtered.length - 1);
    }
  });

  function runItem(item: PaletteItem) {
    onClose();
    item.run();
  }

  function onKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (filtered.length > 0) selectedIndex = (selectedIndex + 1) % filtered.length;
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (filtered.length > 0) selectedIndex = (selectedIndex - 1 + filtered.length) % filtered.length;
    } else if (e.key === "Enter") {
      e.preventDefault();
      const target = filtered[selectedIndex];
      if (target) runItem(target);
    }
  }
</script>

<div
  class="palette-backdrop"
  role="presentation"
  onclick={(e) => e.target === e.currentTarget && onClose()}
>
  <div class="palette-card" role="dialog" aria-modal="true" aria-label="Quick switcher">
    <div class="palette-input-row">
      <Icon name="search" size={16} />
      <input
        bind:this={inputEl}
        class="palette-input"
        type="text"
        placeholder="Jump to a note or run an action…"
        bind:value={query}
        onkeydown={onKeydown}
      />
      <kbd>Esc</kbd>
    </div>

    <div class="palette-list" role="listbox">
      {#if filtered.length === 0}
        <div class="palette-empty">No matching notes or commands.</div>
      {:else}
        {#each filtered as item, idx (item.id)}
          <button
            type="button"
            role="option"
            aria-selected={idx === selectedIndex}
            class={["palette-item", { selected: idx === selectedIndex }]}
            onmouseenter={() => (selectedIndex = idx)}
            onclick={() => runItem(item)}
          >
            <span class="palette-item-left">
              <Icon name={item.icon} size={14} />
              <span class="palette-item-label">{item.label}</span>
            </span>
            <span class="palette-item-right">
              {#if item.hint}
                <span class="palette-item-hint">{item.hint}</span>
              {/if}
              <span class="palette-item-group">{item.group}</span>
            </span>
          </button>
        {/each}
      {/if}
    </div>
  </div>
</div>

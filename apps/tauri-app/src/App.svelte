<script lang="ts">
  import DOMPurify from "dompurify";
  import { marked } from "marked";
  import { api } from "./lib/api";
  import CloudModal from "./lib/CloudModal.svelte";
  import VaultGate from "./lib/VaultGate.svelte";
  import type { Note, NoteSummary, VaultStatus } from "./lib/types";

  type EditorMode = "edit" | "split" | "preview";
  type SidebarTab = "notes" | "trash";

  let theme = $state<"light" | "dark">(
    typeof localStorage !== "undefined" && localStorage.getItem("rust-notes-theme") === "dark"
      ? "dark"
      : "light",
  );

  let status = $state<VaultStatus | null>(null);
  let notes = $state<NoteSummary[]>([]);
  let trash = $state<NoteSummary[]>([]);
  let sidebarTab = $state<SidebarTab>("notes");
  let activeTag = $state<string | null>(null);
  let searchQuery = $state("");

  let activeNote = $state<Note | null>(null);
  let draftTitle = $state("");
  let draftTags = $state("");
  let draftBody = $state("");
  let textareaEl = $state<HTMLTextAreaElement | undefined>(undefined);
  let editorMode = $state<EditorMode>(
    typeof window !== "undefined" && window.innerWidth <= 780 ? "edit" : "split",
  );
  let mobileEditing = $state(false);

  let saveLabel = $state("Saved encrypted");
  let confirmDelete = $state(false);
  let showCloudModal = $state(false);
  let activeProvider = $state<"koofr" | "b2">("koofr");
  let autoSyncOnUnlock = $state(false);
  let autoSyncOnSave = $state(false);

  let syncing = $state(false);
  let syncStatus = $state("");
  let syncError = $state(false);

  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let autoSyncTimer: ReturnType<typeof setTimeout> | undefined;
  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("rust-notes-theme", theme);
  });

  $effect(() => {
    init();
  });

  $effect(() => {
    function onKeydown(e: KeyboardEvent) {
      if (!status?.unlocked) return;
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      const key = e.key.toLowerCase();
      if (key === "n") {
        e.preventDefault();
        void createNewNote();
      } else if (key === "s") {
        e.preventDefault();
        void flushSave();
      } else if (key === "k") {
        e.preventDefault();
        document.getElementById("search-notes-input")?.focus();
      }
    }
    window.addEventListener("keydown", onKeydown);
    return () => window.removeEventListener("keydown", onKeydown);
  });

  async function init() {
    const s = await api.vaultStatus();
    status = s;
    if (s.unlocked) {
      await loadCloudPrefs();
      await refreshNotes();
    }
  }

  async function loadCloudPrefs() {
    try {
      const cfg = await api.getCloudSettings();
      activeProvider = cfg.active_provider;
      autoSyncOnUnlock = cfg.auto_sync_on_unlock;
      autoSyncOnSave = cfg.auto_sync_on_save;
    } catch {
      // Ignore missing config before first save.
    }
  }

  function toggleTheme() {
    theme = theme === "light" ? "dark" : "light";
  }

  async function handleUnlocked(next: VaultStatus, msg?: string) {
    status = next;
    syncStatus = msg ?? "";
    syncError = false;
    await loadCloudPrefs();
    await refreshNotes();
    if (autoSyncOnUnlock && !msg) {
      void handleSync();
    }
  }

  async function handleLock() {
    clearTimeout(autoSyncTimer);
    await flushSave();
    activeNote = null;
    notes = [];
    trash = [];
    sidebarTab = "notes";
    searchQuery = "";
    activeTag = null;
    mobileEditing = false;
    status = await api.lockVault();
  }

  async function refreshNotes() {
    const [activeList, trashList] = await Promise.all([
      searchQuery.trim() ? api.searchNotes(searchQuery) : api.listNotes(),
      api.listTrash(),
    ]);
    notes = activeList;
    trash = trashList;
  }

  let allTags = $derived.by(() => {
    const set = new Set<string>();
    for (const n of notes) {
      for (const t of n.tags) set.add(t);
    }
    return [...set].sort();
  });

  let filteredNotes = $derived(
    activeTag ? notes.filter((n) => n.tags.includes(activeTag!)) : notes,
  );

  let renderedHtml = $derived.by(() => {
    const raw = marked.parse(draftBody || "", { async: false }) as string;
    return DOMPurify.sanitize(raw);
  });

  let wordCount = $derived.by(() => {
    const trimmed = draftBody.trim();
    return trimmed ? trimmed.split(/\s+/).length : 0;
  });

  function onSearchInput() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      refreshNotes();
    }, 150);
  }

  async function openNote(id: string) {
    await flushSave();
    const note = await api.getNote(id);
    activeNote = note;
    draftTitle = note.title;
    draftTags = note.tags.join(", ");
    draftBody = note.body;
    saveLabel = "Saved encrypted";
    confirmDelete = false;
    mobileEditing = true;
  }

  async function createNewNote() {
    await flushSave();
    sidebarTab = "notes";
    const tags = activeTag ? [activeTag] : [];
    const created = await api.createNote("Untitled note", "", tags);
    activeNote = created;
    draftTitle = created.title;
    draftTags = created.tags.join(", ");
    draftBody = created.body;
    saveLabel = "Saved encrypted";
    confirmDelete = false;
    mobileEditing = true;
    await refreshNotes();
  }

  function parseTags(raw: string): string[] {
    return raw
      .split(",")
      .map((t) => t.trim())
      .filter(Boolean);
  }

  function scheduleSave() {
    if (!activeNote) return;
    saveLabel = "Saving…";
    confirmDelete = false;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      void flushSave();
    }, 450);
  }

  function scheduleAutoSync() {
    if (!autoSyncOnSave) return;
    clearTimeout(autoSyncTimer);
    autoSyncTimer = setTimeout(() => {
      if (!syncing && status?.unlocked) {
        void handleSync();
      }
    }, 4000);
  }

  async function flushSave() {
    if (!activeNote) return;
    clearTimeout(saveTimer);
    saveTimer = undefined;

    const tags = parseTags(draftTags);
    const title = draftTitle.trim() || "Untitled note";
    const changed =
      title !== activeNote.title ||
      draftBody !== activeNote.body ||
      tags.join("|") !== activeNote.tags.join("|");

    if (!changed) {
      saveLabel = "Saved encrypted";
      return;
    }

    try {
      const updated = await api.updateNote(activeNote.id, {
        title,
        body: draftBody,
        tags,
      });
      activeNote = updated;
      saveLabel = "Saved encrypted";
      await refreshNotes();
      scheduleAutoSync();
    } catch (err) {
      saveLabel = `Save failed: ${String(err)}`;
    }
  }

  async function togglePin() {
    if (!activeNote) return;
    await flushSave();
    const updated = await api.setNotePinned(activeNote.id, !activeNote.pinned);
    activeNote = updated;
    await refreshNotes();
    scheduleAutoSync();
  }

  async function handleDelete() {
    if (!activeNote) return;
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    const id = activeNote.id;
    clearTimeout(saveTimer);
    await api.deleteNote(id);
    activeNote = null;
    confirmDelete = false;
    mobileEditing = false;
    await refreshNotes();
    scheduleAutoSync();
  }

  async function handleRestore(id: string) {
    const restored = await api.restoreNote(id);
    await refreshNotes();
    sidebarTab = "notes";
    activeNote = restored;
    draftTitle = restored.title;
    draftTags = restored.tags.join(", ");
    draftBody = restored.body;
    saveLabel = "Restored";
    scheduleAutoSync();
  }

  function insertMarkdown(prefix: string, suffix = "", placeholder = "text") {
    const el = textareaEl;
    if (!el) {
      draftBody += `${prefix}${placeholder}${suffix}`;
      scheduleSave();
      return;
    }
    const start = el.selectionStart ?? draftBody.length;
    const end = el.selectionEnd ?? draftBody.length;
    const selected = draftBody.slice(start, end) || placeholder;
    const next = `${draftBody.slice(0, start)}${prefix}${selected}${suffix}${draftBody.slice(end)}`;
    draftBody = next;
    scheduleSave();
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(start + prefix.length, start + prefix.length + selected.length);
    });
  }

  async function handleExport() {
    if (!activeNote) return;
    await flushSave();
    const md = await api.exportNoteMarkdown(activeNote.id);
    const blob = new Blob([md], { type: "text/markdown;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safeName = (activeNote.title || "note")
      .toLowerCase()
      .replace(/[^a-z0-9-_]+/g, "-")
      .replace(/^-|-$/g, "");
    a.href = url;
    a.download = `${safeName || activeNote.id}.md`;
    a.click();
    URL.revokeObjectURL(url);
  }

  async function handleSync() {
    await flushSave();
    syncing = true;
    syncError = false;
    syncStatus = `Syncing with ${activeProvider === "koofr" ? "Koofr" : "Backblaze B2"}…`;
    try {
      const report = await api.syncNow();
      await refreshNotes();
      if (activeNote) {
        try {
          const refreshed = await api.getNote(activeNote.id);
          activeNote = refreshed;
          draftTitle = refreshed.title;
          draftTags = refreshed.tags.join(", ");
          draftBody = refreshed.body;
        } catch {
          activeNote = null;
          mobileEditing = false;
        }
      }
      const parts = [
        `↑${report.uploaded}`,
        `↓${report.downloaded}`,
        report.conflicts > 0 ? `${report.conflicts} conflict(s)` : null,
      ].filter(Boolean);
      syncStatus = `Synced (${report.provider}) · ${parts.join(" · ")}`;
    } catch (err) {
      syncError = true;
      syncStatus = String(err);
    } finally {
      syncing = false;
    }
  }

  function formatDate(iso: string): string {
    const d = new Date(iso);
    return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  }
</script>

{#if !status}
  <div class="gate-backdrop">
    <p style="color:var(--ink-muted);font-size:14px;">Loading Rust Notes…</p>
  </div>
{:else if !status.unlocked}
  <VaultGate {status} {theme} onToggleTheme={toggleTheme} onUnlocked={handleUnlocked} />
{:else}
  <main class={["workspace", { "mobile-editing": mobileEditing }]}>
    <aside class="sidebar" aria-label="Notes sidebar">
      <div class="sidebar-top">
        <div class="brand">
          <div class="brand-mark" aria-hidden="true">RN</div>
          <div>
            <h1 class="brand-title" style="font-size:15.5px;">Rust Notes</h1>
          </div>
        </div>
        <div class="toolbar-group">
          <button
            type="button"
            class="icon-btn"
            title="Toggle light/dark theme"
            aria-label="Toggle theme"
            onclick={toggleTheme}
          >
            {theme === "dark" ? "☀" : "☾"}
          </button>
          <button
            type="button"
            class="icon-btn"
            title="Lock vault (clears key from memory)"
            aria-label="Lock vault"
            onclick={handleLock}
          >
            🔒
          </button>
        </div>
      </div>

      <div class="sidebar-controls">
        <button id="new-note-btn" type="button" class="btn btn-primary" onclick={createNewNote}>
          + New Note
        </button>

        <div class="segmented two" role="tablist" aria-label="Sidebar view">
          <button
            type="button"
            class={{ active: sidebarTab === "notes" }}
            onclick={() => (sidebarTab = "notes")}
          >
            Notes ({notes.length})
          </button>
          <button
            type="button"
            class={{ active: sidebarTab === "trash" }}
            onclick={() => (sidebarTab = "trash")}
          >
            Trash{trash.length > 0 ? ` (${trash.length})` : ""}
          </button>
        </div>

        {#if sidebarTab === "notes"}
          <div class="search-wrap">
            <span class="search-icon" aria-hidden="true">⌕</span>
            <input
              id="search-notes-input"
              class="input search-input"
              type="search"
              placeholder="Search notes (Ctrl+K)…"
              bind:value={searchQuery}
              oninput={onSearchInput}
            />
          </div>

          {#if allTags.length > 0}
            <div class="tag-strip" aria-label="Filter by tag">
              <button
                type="button"
                class={["tag-chip", { active: activeTag === null }]}
                onclick={() => (activeTag = null)}
              >
                All
              </button>
              {#each allTags as tag}
                <button
                  type="button"
                  class={["tag-chip", { active: activeTag === tag }]}
                  onclick={() => (activeTag = activeTag === tag ? null : tag)}
                >
                  #{tag}
                </button>
              {/each}
            </div>
          {/if}
        {/if}
      </div>

      <div class="note-list" aria-label={sidebarTab === "notes" ? "Notes list" : "Trash list"}>
        {#if sidebarTab === "notes"}
          {#if filteredNotes.length === 0}
            <div class="sidebar-empty">
              {searchQuery.trim() ? "No matching notes." : "No notes yet. Create your first note above."}
            </div>
          {:else}
            {#each filteredNotes as n (n.id)}
              <button
                type="button"
                class={["note-item", { active: activeNote?.id === n.id }]}
                onclick={() => openNote(n.id)}
              >
                <span class="note-item-title">
                  {#if n.pinned}<span class="pin-indicator">★ </span>{/if}{n.title || "Untitled note"}
                </span>
                {#if n.snippet}
                  <span class="note-item-snippet">{n.snippet}</span>
                {/if}
                <span class="note-item-meta">
                  <span>{formatDate(n.updated_at)}</span>
                  <span>{n.tags.length > 0 ? n.tags.map((t) => `#${t}`).join(" ") : ""}</span>
                </span>
              </button>
            {/each}
          {/if}
        {:else if trash.length === 0}
          <div class="sidebar-empty">Trash is empty.</div>
        {:else}
          {#each trash as t (t.id)}
            <div class="trash-item">
              <div class="trash-item-info">
                <span class="note-item-title">{t.title || "Untitled note"}</span>
                <span class="note-item-meta">{formatDate(t.updated_at)}</span>
              </div>
              <button type="button" class="btn btn-secondary" onclick={() => handleRestore(t.id)}>
                Restore
              </button>
            </div>
          {/each}
        {/if}
      </div>

      <div class="sidebar-footer">
        <div class="sync-bar">
          <button
            id="sync-now-btn"
            type="button"
            class="btn btn-primary"
            disabled={syncing}
            onclick={handleSync}
          >
            {syncing ? "Syncing…" : `Sync · ${activeProvider === "koofr" ? "Koofr" : "B2"}`}
          </button>
          <button
            id="cloud-settings-btn"
            type="button"
            class="btn btn-secondary"
            title="Cloud sync & backup settings"
            onclick={() => (showCloudModal = true)}
          >
            Cloud
          </button>
        </div>

        {#if syncStatus}
          <div class={["sync-status", { error: syncError }]}>{syncStatus}</div>
        {/if}

        <div class="account-footer">
          <span class="account-email" title={status.account_label ?? ""}>
            {status.account_label}
          </span>
          <span>Encrypted</span>
        </div>
      </div>
    </aside>

    <section class="editor-pane" aria-label="Note editor">
      {#if !activeNote}
        <div class="editor-empty">
          <h2>Select or create a note</h2>
          <p>
            Every note is encrypted locally with Argon2id + AES-256-GCM before touching disk or your Koofr / Backblaze B2 cloud.
          </p>
          <button type="button" class="btn btn-primary" onclick={createNewNote}>
            + New Note
          </button>
        </div>
      {:else}
        <div class="editor-toolbar">
          <div class="toolbar-group">
            <button
              type="button"
              class="btn btn-ghost mobile-back"
              onclick={async () => {
                await flushSave();
                mobileEditing = false;
              }}
            >
              ← Notes
            </button>
            <div class="segmented" style="width:196px;" role="tablist" aria-label="Editor view">
              <button
                type="button"
                class={{ active: editorMode === "edit" }}
                onclick={() => (editorMode = "edit")}
              >
                Edit
              </button>
              <button
                type="button"
                class={["split-tab", { active: editorMode === "split" }]}
                onclick={() => (editorMode = "split")}
              >
                Split
              </button>
              <button
                type="button"
                class={{ active: editorMode === "preview" }}
                onclick={() => (editorMode = "preview")}
              >
                Read
              </button>
            </div>
            <span class="save-badge">{saveLabel}</span>
          </div>

          <div class="toolbar-group">
            <button
              type="button"
              class={["btn", activeNote.pinned ? "btn-secondary" : "btn-ghost"]}
              onclick={togglePin}
              title={activeNote.pinned ? "Unpin note" : "Pin note to top"}
            >
              {activeNote.pinned ? "★ Pinned" : "☆ Pin"}
            </button>
            <button type="button" class="btn btn-ghost" onclick={handleExport} title="Export as Markdown">
              Export .md
            </button>
            <button
              type="button"
              class={["btn", confirmDelete ? "btn-danger" : "btn-ghost"]}
              onclick={handleDelete}
            >
              {confirmDelete ? "Confirm delete" : "Delete"}
            </button>
          </div>
        </div>

        <div class="editor-header">
          <input
            id="note-title-input"
            class="title-input"
            type="text"
            placeholder="Note title"
            bind:value={draftTitle}
            oninput={scheduleSave}
          />
          <input
            id="note-tags-input"
            class="tags-input"
            type="text"
            placeholder="Tags (comma-separated, e.g. rust, ideas, personal)"
            bind:value={draftTags}
            oninput={scheduleSave}
          />
        </div>

        {#if editorMode === "edit" || editorMode === "split"}
          <div class="format-bar" aria-label="Markdown formatting toolbar">
            <button type="button" class="fmt-btn" title="Bold" onclick={() => insertMarkdown("**", "**", "bold")}>B</button>
            <button type="button" class="fmt-btn" title="Italic" onclick={() => insertMarkdown("*", "*", "italic")}><em>I</em></button>
            <button type="button" class="fmt-btn" title="Heading" onclick={() => insertMarkdown("## ", "", "Heading")}>H2</button>
            <button type="button" class="fmt-btn" title="Bullet list" onclick={() => insertMarkdown("- ", "", "Item")}>• List</button>
            <button type="button" class="fmt-btn" title="Checklist" onclick={() => insertMarkdown("- [ ] ", "", "Task")}>☐ Task</button>
            <button type="button" class="fmt-btn" title="Inline code" onclick={() => insertMarkdown("`", "`", "code")}>Code</button>
            <button type="button" class="fmt-btn" title="Link" onclick={() => insertMarkdown("[", "](https://)", "label")}>Link</button>
          </div>
        {/if}

        <div class={["editor-body-wrap", { split: editorMode === "split" }]}>
          {#if editorMode === "edit" || editorMode === "split"}
            <textarea
              id="note-body-textarea"
              bind:this={textareaEl}
              class="markdown-textarea"
              placeholder="Write in Markdown…"
              bind:value={draftBody}
              oninput={scheduleSave}
            ></textarea>
          {/if}

          {#if editorMode === "preview" || editorMode === "split"}
            <article class="markdown-preview">
              {#if draftBody.trim()}
                {@html renderedHtml}
              {:else}
                <p style="color:var(--ink-muted);font-family:var(--font-sans);font-size:14px;">
                  Markdown preview will appear here.
                </p>
              {/if}
            </article>
          {/if}
        </div>

        <footer class="editor-statusbar">
          <span>{wordCount} {wordCount === 1 ? "word" : "words"} · {draftBody.length} chars</span>
          <span>{saveLabel}</span>
        </footer>
      {/if}
    </section>
  </main>

  {#if showCloudModal}
    <CloudModal
      cloudPrefix={status.cloud_prefix}
      onClose={() => (showCloudModal = false)}
      onSaved={(saved) => {
        activeProvider = saved.active_provider;
        autoSyncOnUnlock = saved.auto_sync_on_unlock;
        autoSyncOnSave = saved.auto_sync_on_save;
        syncStatus = `Saved ${saved.active_provider === "koofr" ? "Koofr" : "Backblaze B2"} settings.`;
        syncError = false;
      }}
    />
  {/if}
{/if}

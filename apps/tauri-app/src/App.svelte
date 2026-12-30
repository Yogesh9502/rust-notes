<script lang="ts">
  import DOMPurify from "dompurify";
  import { marked } from "marked";
  import { api } from "./lib/api";
  import CloudModal from "./lib/CloudModal.svelte";
  import VaultGate from "./lib/VaultGate.svelte";
  import type { Note, NoteSummary, VaultStatus } from "./lib/types";

  type EditorMode = "edit" | "split" | "preview";

  let theme = $state<"light" | "dark">(
    (typeof localStorage !== "undefined" && localStorage.getItem("rust-notes-theme") === "dark")
      ? "dark"
      : "light",
  );

  let status = $state<VaultStatus | null>(null);
  let notes = $state<NoteSummary[]>([]);
  let activeTag = $state<string | null>(null);
  let searchQuery = $state("");

  let activeNote = $state<Note | null>(null);
  let draftTitle = $state("");
  let draftTags = $state("");
  let draftBody = $state("");
  let editorMode = $state<EditorMode>(
    typeof window !== "undefined" && window.innerWidth <= 780 ? "edit" : "split",
  );
  let mobileEditing = $state(false);

  let saveLabel = $state("Saved encrypted");
  let confirmDelete = $state(false);
  let showCloudModal = $state(false);
  let activeProvider = $state<"koofr" | "b2">("koofr");

  let syncing = $state(false);
  let syncStatus = $state("");
  let syncError = $state(false);

  let saveTimer: ReturnType<typeof setTimeout> | undefined;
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
      await loadCloudProvider();
      await refreshNotes();
    }
  }

  async function loadCloudProvider() {
    try {
      const cfg = await api.getCloudSettings();
      activeProvider = cfg.active_provider;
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
    await loadCloudProvider();
    await refreshNotes();
  }

  async function handleLock() {
    await flushSave();
    activeNote = null;
    notes = [];
    searchQuery = "";
    activeTag = null;
    mobileEditing = false;
    status = await api.lockVault();
  }

  async function refreshNotes() {
    notes = searchQuery.trim()
      ? await api.searchNotes(searchQuery)
      : await api.listNotes();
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
    } catch (err) {
      saveLabel = `Save failed: ${String(err)}`;
    }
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

        <div class="search-wrap">
          <span class="search-icon" aria-hidden="true">⌕</span>
          <input
            id="search-notes-input"
            class="input search-input"
            type="search"
            placeholder="Search notes (FTS5)…"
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
      </div>

      <div class="note-list" aria-label="Notes list">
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
              <span class="note-item-title">{n.title || "Untitled note"}</span>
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
            title="Cloud sync settings"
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

        <div class={["editor-body-wrap", { split: editorMode === "split" }]}>
          {#if editorMode === "edit" || editorMode === "split"}
            <textarea
              id="note-body-textarea"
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
      {/if}
    </section>
  </main>

  {#if showCloudModal}
    <CloudModal
      cloudPrefix={status.cloud_prefix}
      onClose={() => (showCloudModal = false)}
      onSaved={(provider) => {
        activeProvider = provider;
        syncStatus = `Saved ${provider === "koofr" ? "Koofr" : "Backblaze B2"} settings.`;
        syncError = false;
      }}
    />
  {/if}
{/if}

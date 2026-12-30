<script lang="ts">
  import DOMPurify from "dompurify";
  import { marked } from "marked";
  import { api } from "./lib/api";
  import CloudModal from "./lib/CloudModal.svelte";
  import Icon from "./lib/Icon.svelte";
  import VaultGate from "./lib/VaultGate.svelte";
  import type { AttachmentMeta, Note, NoteSummary, VaultStatus } from "./lib/types";

  type EditorMode = "edit" | "split" | "preview";
  type SidebarTab = "notes" | "trash";

  const MAX_ATTACHMENT_BYTES = 5 * 1024 * 1024;

  let theme = $state<"light" | "dark">(
    typeof localStorage !== "undefined" && localStorage.getItem("rust-notes-theme") === "dark"
      ? "dark"
      : "light",
  );

  let autoLockMinutes = $state<number>(
    typeof localStorage !== "undefined"
      ? Number(localStorage.getItem("rust-notes-autolock") || "0")
      : 0,
  );

  let status = $state<VaultStatus | null>(null);
  let notes = $state<NoteSummary[]>([]);
  let trash = $state<NoteSummary[]>([]);
  let attachments = $state<AttachmentMeta[]>([]);
  let attachmentDataUrls = $state<Record<string, string>>({});

  let sidebarTab = $state<SidebarTab>("notes");
  let activeTag = $state<string | null>(null);
  let searchQuery = $state("");

  let activeNote = $state<Note | null>(null);
  let draftTitle = $state("");
  let draftTags = $state<string[]>([]);
  let tagInput = $state("");
  let draftBody = $state("");
  let textareaEl = $state<HTMLTextAreaElement | undefined>(undefined);
  let fileInputEl = $state<HTMLInputElement | undefined>(undefined);
  let editorMode = $state<EditorMode>(
    typeof window !== "undefined" && window.innerWidth <= 780 ? "edit" : "split",
  );
  let mobileEditing = $state(false);

  let isSaving = $state(false);
  let saveLabel = $state("Encrypted locally");
  let confirmDelete = $state(false);
  let showCloudModal = $state(false);
  let activeProvider = $state<"koofr" | "b2">("koofr");
  let autoSyncOnUnlock = $state(false);
  let autoSyncOnSave = $state(false);
  let syncing = $state(false);

  let toast = $state<{ message: string; isError: boolean } | null>(null);
  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  let autoSyncTimer: ReturnType<typeof setTimeout> | undefined;
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;

  $effect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem("rust-notes-theme", theme);
  });

  $effect(() => {
    localStorage.setItem("rust-notes-autolock", String(autoLockMinutes));
  });

  $effect(() => {
    init();
  });

  // Keyboard shortcuts (desktop)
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

  // Optional inactivity auto-lock (wipes key & FTS5 index from RAM)
  $effect(() => {
    const mins = autoLockMinutes;
    const isUnlocked = Boolean(status?.unlocked);
    if (!isUnlocked || mins <= 0) {
      clearTimeout(idleTimer);
      return;
    }

    const resetIdle = () => {
      clearTimeout(idleTimer);
      idleTimer = setTimeout(() => {
        showToast("Vault auto-locked after inactivity.");
        void handleLock();
      }, mins * 60_000);
    };

    const events = ["pointerdown", "keydown", "touchstart"];
    for (const ev of events) window.addEventListener(ev, resetIdle, { passive: true });
    resetIdle();
    return () => {
      clearTimeout(idleTimer);
      for (const ev of events) window.removeEventListener(ev, resetIdle);
    };
  });

  // Lazily decrypt referenced `rattach://<uuid>` images for inline Markdown preview.
  $effect(() => {
    const ids = extractAttachmentIds(draftBody);
    for (const id of ids) {
      if (!attachmentDataUrls[id]) {
        const meta = attachments.find((a) => a.id === id);
        if (meta && meta.mime_type.startsWith("image/")) {
          void api
            .loadAttachment(id)
            .then((payload) => {
              attachmentDataUrls = {
                ...attachmentDataUrls,
                [id]: `data:${payload.meta.mime_type};base64,${payload.data_b64}`,
              };
            })
            .catch(() => {});
        }
      }
    }
  });

  function showToast(message: string, isError = false) {
    toast = { message, isError };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast = null;
    }, isError ? 4500 : 3200);
  }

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
    await loadCloudPrefs();
    await refreshNotes();
    if (msg) {
      showToast(msg);
    } else if (autoSyncOnUnlock) {
      void handleSync();
    }
  }

  async function handleLock() {
    clearTimeout(autoSyncTimer);
    clearTimeout(idleTimer);
    await flushSave();
    activeNote = null;
    notes = [];
    trash = [];
    attachments = [];
    attachmentDataUrls = {};
    sidebarTab = "notes";
    searchQuery = "";
    activeTag = null;
    mobileEditing = false;
    status = await api.lockVault();
  }

  async function refreshNotes() {
    const [activeList, trashList, attList] = await Promise.all([
      searchQuery.trim() ? api.searchNotes(searchQuery) : api.listNotes(),
      api.listTrash(),
      api.listAttachments(),
    ]);
    notes = activeList;
    trash = trashList;
    attachments = attList;
  }

  function extractAttachmentIds(text: string): string[] {
    const matches = text.match(/rattach:\/\/([0-9a-f-]{36})/gi) ?? [];
    return [...new Set(matches.map((m) => m.slice("rattach://".length)))];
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

  let pinnedNotes = $derived(filteredNotes.filter((n) => n.pinned));
  let regularNotes = $derived(filteredNotes.filter((n) => !n.pinned));

  let noteAttachments = $derived.by(() => {
    const ids = new Set(extractAttachmentIds(draftBody));
    return attachments.filter((a) => ids.has(a.id));
  });

  let renderedHtml = $derived.by(() => {
    const resolved = (draftBody || "").replace(
      /rattach:\/\/([0-9a-f-]{36})/gi,
      (full, id: string) => attachmentDataUrls[id] || full,
    );
    const raw = marked.parse(resolved, { async: false }) as string;
    return DOMPurify.sanitize(raw, {
      ALLOWED_URI_REGEXP: /^(?:(?:https?|mailto|tel|data:image\/)|[^a-z]|[a-z+.-]+(?:[^a-z+.-:]|$))/i,
    });
  });

  let wordCount = $derived.by(() => {
    const trimmed = draftBody.trim();
    return trimmed ? trimmed.split(/\s+/).length : 0;
  });

  let readTimeLabel = $derived(
    wordCount === 0 ? "0 min read" : `${Math.max(1, Math.ceil(wordCount / 200))} min read`,
  );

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
    draftTags = [...note.tags];
    tagInput = "";
    draftBody = note.body;
    isSaving = false;
    saveLabel = "Encrypted locally";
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
    draftTags = [...created.tags];
    tagInput = "";
    draftBody = created.body;
    isSaving = false;
    saveLabel = "Encrypted locally";
    confirmDelete = false;
    mobileEditing = true;
    await refreshNotes();
  }

  function addTagFromInput() {
    const cleaned = tagInput.trim().replace(/^#/, "").toLowerCase();
    tagInput = "";
    if (!cleaned || draftTags.includes(cleaned)) return;
    draftTags = [...draftTags, cleaned].sort();
    scheduleSave();
  }

  function onTagKeydown(e: KeyboardEvent) {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      addTagFromInput();
    } else if (e.key === "Backspace" && !tagInput && draftTags.length > 0) {
      draftTags = draftTags.slice(0, -1);
      scheduleSave();
    }
  }

  function removeTag(tag: string) {
    draftTags = draftTags.filter((t) => t !== tag);
    scheduleSave();
  }

  function scheduleSave() {
    if (!activeNote) return;
    isSaving = true;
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

    if (tagInput.trim()) {
      addTagFromInput();
    }

    const title = draftTitle.trim() || "Untitled note";
    const changed =
      title !== activeNote.title ||
      draftBody !== activeNote.body ||
      draftTags.join("|") !== activeNote.tags.join("|");

    if (!changed) {
      isSaving = false;
      saveLabel = "Encrypted locally";
      return;
    }

    try {
      const updated = await api.updateNote(activeNote.id, {
        title,
        body: draftBody,
        tags: draftTags,
      });
      activeNote = updated;
      draftTags = [...updated.tags];
      isSaving = false;
      saveLabel = "Encrypted locally";
      await refreshNotes();
      scheduleAutoSync();
    } catch (err) {
      isSaving = false;
      saveLabel = "Save error";
      showToast(`Save failed: ${String(err)}`, true);
    }
  }

  async function togglePin() {
    if (!activeNote) return;
    await flushSave();
    const updated = await api.setNotePinned(activeNote.id, !activeNote.pinned);
    activeNote = updated;
    await refreshNotes();
    showToast(updated.pinned ? "Pinned to top." : "Unpinned note.");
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
    showToast("Moved to Trash.");
    scheduleAutoSync();
  }

  async function handleRestore(id: string) {
    const restored = await api.restoreNote(id);
    await refreshNotes();
    sidebarTab = "notes";
    activeNote = restored;
    draftTitle = restored.title;
    draftTags = [...restored.tags];
    tagInput = "";
    draftBody = restored.body;
    saveLabel = "Encrypted locally";
    mobileEditing = true;
    showToast("Note restored from Trash.");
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
    draftBody = `${draftBody.slice(0, start)}${prefix}${selected}${suffix}${draftBody.slice(end)}`;
    scheduleSave();
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(start + prefix.length, start + prefix.length + selected.length);
    });
  }

  async function onFileSelected(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file || !activeNote) return;

    if (file.size > MAX_ATTACHMENT_BYTES) {
      showToast("Attachment exceeds the 5 MB limit.", true);
      return;
    }

    try {
      const buf = await file.arrayBuffer();
      const b64 = bytesToBase64(new Uint8Array(buf));
      const mime = file.type || "application/octet-stream";
      const meta = await api.saveAttachment(file.name, mime, b64);
      attachments = [meta, ...attachments];
      if (mime.startsWith("image/")) {
        attachmentDataUrls = {
          ...attachmentDataUrls,
          [meta.id]: `data:${mime};base64,${b64}`,
        };
        insertMarkdown(`\n![${meta.filename}](rattach://${meta.id})\n`, "", "");
      } else {
        insertMarkdown(`\n[${meta.filename}](rattach://${meta.id})\n`, "", "");
      }
      showToast(`Encrypted & attached ${meta.filename}`);
      scheduleAutoSync();
    } catch (err) {
      showToast(`Attach failed: ${String(err)}`, true);
    }
  }

  async function downloadAttachment(id: string) {
    try {
      const payload = await api.loadAttachment(id);
      const bin = atob(payload.data_b64);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const blob = new Blob([bytes], { type: payload.meta.mime_type });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = payload.meta.filename;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function removeAttachment(meta: AttachmentMeta) {
    await api.deleteAttachment(meta.id);
    attachments = attachments.filter((a) => a.id !== meta.id);
    const { [meta.id]: _, ...rest } = attachmentDataUrls;
    attachmentDataUrls = rest;
    draftBody = draftBody.replace(
      new RegExp(`!?\\[[^\\]]*\\]\\(rattach://${meta.id}\\)\\n?`, "gi"),
      "",
    );
    scheduleSave();
    showToast(`Removed ${meta.filename}`);
  }

  function bytesToBase64(bytes: Uint8Array): string {
    let binary = "";
    const chunkSize = 0x8000;
    for (let i = 0; i < bytes.length; i += chunkSize) {
      binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
    }
    return btoa(binary);
  }

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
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
    showToast(`Exported ${a.download}`);
  }

  async function handleSync() {
    await flushSave();
    syncing = true;
    try {
      const report = await api.syncNow();
      await refreshNotes();
      if (activeNote) {
        try {
          const refreshed = await api.getNote(activeNote.id);
          activeNote = refreshed;
          draftTitle = refreshed.title;
          draftTags = [...refreshed.tags];
          draftBody = refreshed.body;
        } catch {
          activeNote = null;
          mobileEditing = false;
        }
      }
      const parts = [
        `↑${report.uploaded}`,
        `↓${report.downloaded}`,
        report.attachments_uploaded + report.attachments_downloaded > 0
          ? `files ↑${report.attachments_uploaded} ↓${report.attachments_downloaded}`
          : null,
        report.conflicts > 0 ? `${report.conflicts} conflict(s)` : null,
      ].filter(Boolean);
      showToast(`Synced with ${report.provider} · ${parts.join(" · ")}`);
    } catch (err) {
      showToast(String(err), true);
    } finally {
      syncing = false;
    }
  }

  function formatRelative(iso: string): string {
    const diffMs = Date.now() - new Date(iso).getTime();
    const mins = Math.floor(diffMs / 60_000);
    if (mins < 1) return "Just now";
    if (mins < 60) return `${mins}m ago`;
    const hrs = Math.floor(mins / 60);
    if (hrs < 24) return `${hrs}h ago`;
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
          <h1 class="brand-title" style="font-size:15.5px;">Rust Notes</h1>
        </div>
        <div class="toolbar-group">
          <button
            type="button"
            class="icon-btn"
            title="Toggle light/dark theme"
            aria-label="Toggle theme"
            onclick={toggleTheme}
          >
            <Icon name={theme === "dark" ? "sun" : "moon"} size={16} />
          </button>
          <button
            type="button"
            class="icon-btn"
            title="Lock vault (clears key from memory)"
            aria-label="Lock vault"
            onclick={handleLock}
          >
            <Icon name="lock" size={16} />
          </button>
        </div>
      </div>

      <div class="sidebar-controls">
        <button id="new-note-btn" type="button" class="btn btn-primary" onclick={createNewNote}>
          <Icon name="plus" size={15} />
          New Note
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
            <span class="search-icon">
              <Icon name="search" size={14} />
            </span>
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
              {searchQuery.trim() ? "No matching notes found." : "No notes yet. Tap New Note to start writing."}
            </div>
          {:else}
            {#if pinnedNotes.length > 0}
              <div class="list-section-label">
                <Icon name="pin" size={11} filled={true} />
                Pinned
              </div>
              {#each pinnedNotes as n (n.id)}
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
                    <span>{formatRelative(n.updated_at)}</span>
                    <span>{n.tags.length > 0 ? n.tags.map((t) => `#${t}`).join(" ") : ""}</span>
                  </span>
                </button>
              {/each}
            {/if}

            {#if regularNotes.length > 0}
              {#if pinnedNotes.length > 0}
                <div class="list-section-label">All Notes</div>
              {/if}
              {#each regularNotes as n (n.id)}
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
                    <span>{formatRelative(n.updated_at)}</span>
                    <span>{n.tags.length > 0 ? n.tags.map((t) => `#${t}`).join(" ") : ""}</span>
                  </span>
                </button>
              {/each}
            {/if}
          {/if}
        {:else if trash.length === 0}
          <div class="sidebar-empty">Trash is empty.</div>
        {:else}
          {#each trash as t (t.id)}
            <div class="trash-item">
              <div class="trash-item-info">
                <span class="note-item-title">{t.title || "Untitled note"}</span>
                <span class="note-item-meta">{formatRelative(t.updated_at)}</span>
              </div>
              <button type="button" class="btn btn-secondary" onclick={() => handleRestore(t.id)}>
                <Icon name="restore" size={14} />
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
            <Icon name="sync" size={14} className={syncing ? "spin" : ""} />
            {syncing ? "Syncing…" : `Sync · ${activeProvider === "koofr" ? "Koofr" : "B2"}`}
          </button>
          <button
            id="cloud-settings-btn"
            type="button"
            class="btn btn-secondary"
            title="Cloud sync & vault settings"
            aria-label="Cloud settings"
            onclick={() => (showCloudModal = true)}
          >
            <Icon name="cloud" size={15} />
          </button>
        </div>

        <div class="account-footer">
          <span class="account-email" title={status.account_label ?? ""}>
            {status.account_label}
          </span>
          <span class="vault-pill">
            <Icon name="shield" size={11} />
            E2EE
          </span>
        </div>
      </div>
    </aside>

    <section class="editor-pane" aria-label="Note editor">
      {#if !activeNote}
        <div class="editor-empty">
          <div class="empty-icon">
            <Icon name="file" size={24} />
          </div>
          <h2>Select or create a note</h2>
          <p>
            Every note and attachment is encrypted locally with Argon2id + AES-256-GCM before touching disk or your Koofr / Backblaze B2 cloud.
          </p>
          <button type="button" class="btn btn-primary" onclick={createNewNote}>
            <Icon name="plus" size={15} />
            New Note
          </button>
          <div class="shortcut-hints">
            <span><kbd>Ctrl</kbd>+<kbd>N</kbd> New</span>
            <span><kbd>Ctrl</kbd>+<kbd>K</kbd> Search</span>
            <span><kbd>Ctrl</kbd>+<kbd>S</kbd> Save</span>
          </div>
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
              <Icon name="back" size={17} />
              <span>Notes</span>
            </button>
            <div class="segmented" style="width:190px;" role="tablist" aria-label="Editor view">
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
          </div>

          <div class="toolbar-group">
            <button
              type="button"
              class={["btn", activeNote.pinned ? "btn-active-tint" : "btn-ghost"]}
              onclick={togglePin}
              title={activeNote.pinned ? "Unpin note" : "Pin note to top"}
              aria-label={activeNote.pinned ? "Unpin note" : "Pin note"}
            >
              <Icon name="pin" size={15} filled={activeNote.pinned} />
              <span class="desktop-label">{activeNote.pinned ? "Pinned" : "Pin"}</span>
            </button>
            <button
              type="button"
              class="btn btn-ghost"
              onclick={handleExport}
              title="Export as Markdown"
              aria-label="Export Markdown"
            >
              <Icon name="download" size={15} />
              <span class="desktop-label">Export</span>
            </button>
            <button
              type="button"
              class={["btn", confirmDelete ? "btn-danger" : "btn-ghost"]}
              onclick={handleDelete}
              title="Move note to Trash"
              aria-label={confirmDelete ? "Confirm delete" : "Delete note"}
            >
              <Icon name="trash" size={15} />
              <span class="desktop-label">{confirmDelete ? "Confirm" : "Delete"}</span>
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
          <div class="tag-editor" aria-label="Note tags">
            <Icon name="tag" size={13} />
            {#each draftTags as tag}
              <span class="editor-tag-pill">
                #{tag}
                <button type="button" aria-label={`Remove tag ${tag}`} onclick={() => removeTag(tag)}>
                  <Icon name="x" size={11} />
                </button>
              </span>
            {/each}
            <input
              id="note-tags-input"
              class="tag-add-input"
              type="text"
              placeholder="Add tag + Enter"
              bind:value={tagInput}
              onkeydown={onTagKeydown}
              onblur={addTagFromInput}
            />
          </div>
        </div>

        {#if editorMode === "edit" || editorMode === "split"}
          <div class="format-bar" aria-label="Markdown formatting toolbar">
            <button type="button" class="fmt-btn" title="Bold" onclick={() => insertMarkdown("**", "**", "bold")}>B</button>
            <button type="button" class="fmt-btn" title="Italic" onclick={() => insertMarkdown("*", "*", "italic")}><em>I</em></button>
            <button type="button" class="fmt-btn" title="Heading" onclick={() => insertMarkdown("## ", "", "Heading")}>H2</button>
            <button type="button" class="fmt-btn" title="Bullet list" onclick={() => insertMarkdown("- ", "", "Item")}>• List</button>
            <button type="button" class="fmt-btn" title="Checklist" onclick={() => insertMarkdown("- [ ] ", "", "Task")}>☐ Task</button>
            <button type="button" class="fmt-btn" title="Quote" onclick={() => insertMarkdown("> ", "", "Quote")}>Quote</button>
            <button type="button" class="fmt-btn" title="Inline code" onclick={() => insertMarkdown("`", "`", "code")}>Code</button>
            <button type="button" class="fmt-btn" title="Link" onclick={() => insertMarkdown("[", "](https://)", "label")}>Link</button>
            <button
              type="button"
              class="fmt-btn"
              title="Attach encrypted image or file (max 5 MB)"
              style="display:inline-flex;align-items:center;gap:4px;"
              onclick={() => fileInputEl?.click()}
            >
              <Icon name="paperclip" size={13} />
              Attach
            </button>
            <input
              bind:this={fileInputEl}
              type="file"
              style="display:none;"
              onchange={onFileSelected}
            />
          </div>
        {/if}

        <div class={["editor-body-wrap", { split: editorMode === "split" }]}>
          {#if editorMode === "edit" || editorMode === "split"}
            <textarea
              id="note-body-textarea"
              bind:this={textareaEl}
              class="markdown-textarea"
              placeholder="Start writing in Markdown…"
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

        {#if noteAttachments.length > 0}
          <div class="attachments-bar" aria-label="Encrypted attachments">
            {#each noteAttachments as att (att.id)}
              <span class="att-chip">
                <Icon name="paperclip" size={12} />
                <span>{att.filename} ({formatBytes(att.size_bytes)})</span>
                <button type="button" title="Download" aria-label={`Download ${att.filename}`} onclick={() => downloadAttachment(att.id)}>
                  <Icon name="download" size={12} />
                </button>
                <button type="button" title="Remove" aria-label={`Remove ${att.filename}`} onclick={() => removeAttachment(att)}>
                  <Icon name="x" size={12} />
                </button>
              </span>
            {/each}
          </div>
        {/if}

        <footer class="editor-statusbar">
          <span>{wordCount} {wordCount === 1 ? "word" : "words"} · {draftBody.length} chars · {readTimeLabel}</span>
          <span class="statusbar-right">
            <span class={["save-dot", { saving: isSaving }]}></span>
            <span>{saveLabel}</span>
          </span>
        </footer>
      {/if}
    </section>
  </main>

  {#if showCloudModal}
    <CloudModal
      cloudPrefix={status.cloud_prefix}
      hasUserSalt={status.has_user_salt}
      keyVersion={status.key_version}
      {autoLockMinutes}
      onClose={() => (showCloudModal = false)}
      onToast={showToast}
      onMirrored={() => void refreshNotes()}
      onRotated={(next) => {
        status = next;
      }}
      onSaved={(saved, mins) => {
        activeProvider = saved.active_provider;
        autoSyncOnUnlock = saved.auto_sync_on_unlock;
        autoSyncOnSave = saved.auto_sync_on_save;
        autoLockMinutes = mins;
        showToast(`Saved ${saved.active_provider === "koofr" ? "Koofr" : "Backblaze B2"} settings.`);
      }}
    />
  {/if}

  {#if toast}
    <div class={["toast", { error: toast.isError }]} role="status" aria-live="polite">
      <Icon name={toast.isError ? "x" : "check"} size={14} />
      <span>{toast.message}</span>
    </div>
  {/if}
{/if}

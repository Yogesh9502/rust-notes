<script lang="ts">
  import DOMPurify from "dompurify";
  import { marked } from "marked";
  import logoUrl from "./assets/logo.png";
  import { api } from "./lib/api";
  import {
    ACCENT_OPTIONS,
    THEME_OPTIONS,
    applyAppearanceToDom,
    loadAppearance,
    persistAppearance,
    resolveColorMode,
    type AppearanceState,
  } from "./lib/appearance";
  import CloudModal from "./lib/CloudModal.svelte";
  import CommandPalette from "./lib/CommandPalette.svelte";
  import HistoryModal from "./lib/HistoryModal.svelte";
  import Icon from "./lib/Icon.svelte";
  import { NOTE_TEMPLATES, type NoteTemplate } from "./lib/templates";
  import TitleBar from "./lib/TitleBar.svelte";
  import VaultGate from "./lib/VaultGate.svelte";
  import type {
    AppInfo,
    AttachmentMeta,
    Note,
    NoteSummary,
    UpdateCheckResult,
    VaultStatus,
  } from "./lib/types";

  type EditorMode = "edit" | "split" | "preview";
  type SidebarTab = "notes" | "trash";
  type SettingsTab = "appearance" | "cloud" | "security" | "updates";
  type SmartView = "all" | "tasks" | "files" | "untagged";
  type SortBy = "newest" | "oldest" | "title";

  const MAX_ATTACHMENT_BYTES = 5 * 1024 * 1024;
  const UNFILED_FOLDER = "__unfiled__";

  const initialApp = loadAppearance();
  let appearance = $state<AppearanceState>(initialApp);
  let systemDark = $state(
    typeof window !== "undefined"
      ? window.matchMedia("(prefers-color-scheme: dark)").matches
      : false,
  );
  let resolvedMode = $derived(resolveColorMode(appearance.mode, systemDark));
  let cardDensity = $derived(appearance.density);
  let readerFont = $derived(appearance.readerFont);
  let readerSize = $derived(appearance.readerSize);

  function updateAppearance(patch: Partial<AppearanceState>) {
    appearance = { ...appearance, ...patch };
  }

  let lastSyncedAt = $state<string | null>(
    typeof localStorage !== "undefined"
      ? localStorage.getItem("rust-notes-last-synced")
      : null,
  );
  let hasUnsyncedEdits = $state(false);

  let autoLockMinutes = $state<number>(
    typeof localStorage !== "undefined"
      ? Number(localStorage.getItem("rust-notes-autolock") || "0")
      : 0,
  );

  let sortBy = $state<SortBy>(
    typeof localStorage !== "undefined"
      ? ((localStorage.getItem("rust-notes-sort") as SortBy) || "newest")
      : "newest",
  );

  let appInfo = $state<AppInfo | null>(null);
  let isDesktop = $derived(appInfo ? appInfo.platform !== "android" : false);
  let updateResult = $state<UpdateCheckResult | null>(null);
  let updateBannerDismissed = $state(false);
  let status = $state<VaultStatus | null>(null);
  let gateInitialMode = $state<"unlock" | "create" | "cloud" | undefined>(undefined);
  let gateInitialNotice = $state("");
  let keyMismatchBanner = $state("");
  let focusMode = $state(false);
  let showPalette = $state(false);
  let showDisplayMenu = $state(false);
  let showMoreMenu = $state(false);
  let showOutline = $state(false);
  let showFilters = $state(false);
  let showHistoryModal = $state(false);
  let lightboxSrc = $state<string | null>(null);
  let lightboxAlt = $state("");

  let notes = $state<NoteSummary[]>([]);
  let trash = $state<NoteSummary[]>([]);
  let attachments = $state<AttachmentMeta[]>([]);
  let attachmentDataUrls = $state<Record<string, string>>({});
  let backlinks = $state<NoteSummary[]>([]);

  let sidebarTab = $state<SidebarTab>("notes");
  let smartView = $state<SmartView>("all");
  let activeFolder = $state<string | null>(null);
  let activeTag = $state<string | null>(null);
  let searchQuery = $state("");
  let showTemplateMenu = $state(false);

  let activeNote = $state<Note | null>(null);
  let draftTitle = $state("");
  let draftFolder = $state("");
  let draftTags = $state<string[]>([]);
  let tagInput = $state("");
  let draftBody = $state("");
  let textareaEl = $state<HTMLTextAreaElement | undefined>(undefined);
  let previewEl = $state<HTMLElement | undefined>(undefined);
  let fileInputEl = $state<HTMLInputElement | undefined>(undefined);
  let editorMode = $state<EditorMode>(
    typeof window !== "undefined" && window.innerWidth <= 780 ? "edit" : "split",
  );
  let mobileEditing = $state(false);

  const DRAFT_NOTE_ID = "__draft__";
  let isNewDraft = $state(false);
  let editorAnimKey = $state(0);
  let confirmPurgeId = $state<string | null>(null);
  let confirmEmptyTrash = $state(false);
  let isSaving = $state(false);
  let saveLabel = $state("Encrypted locally");
  let confirmDelete = $state(false);
  let showCloudModal = $state(false);
  let settingsInitialTab = $state<SettingsTab>("cloud");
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
    applyAppearanceToDom(appearance, resolvedMode);
    persistAppearance(appearance);
  });

  $effect(() => {
    if (typeof window === "undefined") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handler = (e: MediaQueryListEvent) => (systemDark = e.matches);
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  });

  $effect(() => {
    if (lastSyncedAt) {
      localStorage.setItem("rust-notes-last-synced", lastSyncedAt);
    }
  });

  $effect(() => {
    localStorage.setItem("rust-notes-autolock", String(autoLockMinutes));
  });

  $effect(() => {
    localStorage.setItem("rust-notes-sort", sortBy);
  });

  $effect(() => {
    init();
  });

  // Keyboard shortcuts (desktop)
  $effect(() => {
    function onKeydown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        if (lightboxSrc) {
          lightboxSrc = null;
          return;
        }
        if (showMoreMenu) {
          showMoreMenu = false;
          confirmDelete = false;
          return;
        }
        if (showDisplayMenu) {
          showDisplayMenu = false;
          return;
        }
        if (showTemplateMenu) {
          showTemplateMenu = false;
          return;
        }
      }
      if (!status?.unlocked) return;
      const mod = e.ctrlKey || e.metaKey;
      if (!mod) return;
      const key = e.key.toLowerCase();
      if (key === "o" || (e.shiftKey && key === "p")) {
        e.preventDefault();
        showPalette = !showPalette;
      } else if (key === "n") {
        e.preventDefault();
        void createNewNote();
      } else if (key === "s") {
        e.preventDefault();
        void flushSave();
      } else if (key === "k") {
        e.preventDefault();
        showPalette = true;
      } else if (key === "p") {
        if (activeNote) {
          e.preventDefault();
          handlePrint();
        }
      } else if (e.key === "\\") {
        e.preventDefault();
        focusMode = !focusMode;
      }
    }
    window.addEventListener("keydown", onKeydown);
    return () => window.removeEventListener("keydown", onKeydown);
  });

  // Close popover menus on outside click (single shared listener)
  $effect(() => {
    if (!showTemplateMenu && !showDisplayMenu && !showMoreMenu) return;
    function onDocClick(e: MouseEvent) {
      const target = e.target as HTMLElement | null;
      if (showTemplateMenu && !target?.closest(".new-note-group")) {
        showTemplateMenu = false;
      }
      if (showDisplayMenu && !target?.closest(".display-menu-wrap")) {
        showDisplayMenu = false;
      }
      if (showMoreMenu && !target?.closest(".more-menu-wrap")) {
        showMoreMenu = false;
        confirmDelete = false;
      }
    }
    window.addEventListener("click", onDocClick);
    return () => window.removeEventListener("click", onDocClick);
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

  // Handle interactive checkboxes & [[Wiki Links]] inside rendered Markdown preview.
  $effect(() => {
    const el = previewEl;
    if (!el) return;

    function onClick(e: MouseEvent) {
      const target = e.target as HTMLElement | null;
      if (!target) return;

      const wiki = target.closest<HTMLAnchorElement>("a.wiki-link");
      if (wiki) {
        e.preventDefault();
        const title = wiki.dataset.wiki?.trim();
        if (title) {
          void navigateWikiLink(title);
        }
        return;
      }

      const checkbox = target.closest<HTMLInputElement>("input.task-checkbox");
      if (checkbox) {
        const rawIdx = checkbox.dataset.taskIndex;
        if (rawIdx !== undefined) {
          const idx = Number(rawIdx);
          if (!Number.isNaN(idx)) {
            toggleTaskCheckbox(idx);
          }
        }
        return;
      }

      const copyBtn = target.closest<HTMLButtonElement>("button.copy-code-btn");
      if (copyBtn) {
        const codeEl = copyBtn.closest(".code-block-wrap")?.querySelector("code");
        if (codeEl) {
          void navigator.clipboard.writeText(codeEl.textContent ?? "").then(() => {
            copyBtn.textContent = "Copied";
            setTimeout(() => {
              copyBtn.textContent = "Copy";
            }, 1400);
          });
        }
        return;
      }

      const img = target.closest<HTMLImageElement>("img");
      if (img && img.src) {
        lightboxSrc = img.src;
        lightboxAlt = img.alt || "Attachment preview";
      }
    }

    el.addEventListener("click", onClick);
    return () => el.removeEventListener("click", onClick);
  });

  function showToast(message: string, isError = false) {
    toast = { message, isError };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toast = null;
    }, isError ? 4800 : 3200);
  }

  async function init() {
    const [s, info] = await Promise.all([api.vaultStatus(), api.appInfo()]);
    status = s;
    appInfo = info;
    if (s.unlocked) {
      await loadCloudPrefs();
      await refreshNotes();
    }
    void maybeCheckUpdatesOnStartup();
  }

  async function maybeCheckUpdatesOnStartup() {
    try {
      const cfg = await api.getCloudSettings();
      if (!cfg.auto_check_updates) return;
      const res = await api.checkForUpdates(cfg.github_update_token);
      updateResult = res;
    } catch {
      // Never interrupt startup when offline or repo is private.
    }
  }

  function openSettings(tab: SettingsTab = "cloud") {
    settingsInitialTab = tab;
    showCloudModal = true;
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
    updateAppearance({ mode: resolvedMode === "dark" ? "light" : "dark" });
  }

  async function handleUnlocked(next: VaultStatus, msg?: string) {
    gateInitialMode = undefined;
    gateInitialNotice = "";
    keyMismatchBanner = "";
    status = next;
    await loadCloudPrefs();
    await refreshNotes();
    if (msg) {
      showToast(msg);
    } else if (autoSyncOnUnlock) {
      void handleSync();
    }
  }

  async function handleLock(openResync = false, notice = "") {
    clearTimeout(autoSyncTimer);
    clearTimeout(idleTimer);
    if (!openResync) {
      await flushSave(true);
    } else {
      clearTimeout(saveTimer);
    }
    activeNote = null;
    isNewDraft = false;
    confirmPurgeId = null;
    confirmEmptyTrash = false;
    backlinks = [];
    notes = [];
    trash = [];
    attachments = [];
    attachmentDataUrls = {};
    sidebarTab = "notes";
    searchQuery = "";
    activeFolder = null;
    activeTag = null;
    mobileEditing = false;
    showTemplateMenu = false;
    keyMismatchBanner = "";
    gateInitialMode = openResync ? "cloud" : undefined;
    gateInitialNotice = notice;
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
    if (activeNote && !isNewDraft) {
      void loadBacklinks(activeNote.id);
    }
  }

  async function loadBacklinks(id: string) {
    try {
      backlinks = await api.getBacklinks(id);
    } catch {
      backlinks = [];
    }
  }

  function extractAttachmentIds(text: string): string[] {
    const matches = text.match(/rattach:\/\/([0-9a-f-]{36})/gi) ?? [];
    return [...new Set(matches.map((m) => m.slice("rattach://".length)))];
  }

  function escapeHtml(raw: string): string {
    return raw
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  let allFolders = $derived.by(() => {
    const set = new Set<string>();
    for (const n of notes) {
      if (n.folder) set.add(n.folder);
    }
    return [...set].sort((a, b) => a.localeCompare(b));
  });

  let hasUnfiledNotes = $derived(
    allFolders.length > 0 && notes.some((n) => !n.folder),
  );

  let allTags = $derived.by(() => {
    const set = new Set<string>();
    for (const n of notes) {
      for (const t of n.tags) set.add(t);
    }
    return [...set].sort();
  });

  let smartViewCounts = $derived.by(() => ({
    tasks: notes.filter((n) => n.open_tasks > 0).length,
    files: notes.filter((n) => n.has_attachments).length,
    untagged: notes.filter((n) => n.tags.length === 0).length,
  }));

  let filteredNotes = $derived.by(() => {
    let list = notes;
    if (smartView === "tasks") {
      list = list.filter((n) => n.open_tasks > 0);
    } else if (smartView === "files") {
      list = list.filter((n) => n.has_attachments);
    } else if (smartView === "untagged") {
      list = list.filter((n) => n.tags.length === 0);
    }
    if (activeFolder === UNFILED_FOLDER) {
      list = list.filter((n) => !n.folder);
    } else if (activeFolder) {
      list = list.filter((n) => n.folder === activeFolder);
    }
    if (activeTag) {
      list = list.filter((n) => n.tags.includes(activeTag!));
    }
    const sorted = [...list];
    if (sortBy === "oldest") {
      sorted.sort((a, b) => a.updated_at.localeCompare(b.updated_at));
    } else if (sortBy === "title") {
      sorted.sort((a, b) =>
        (a.title || "Untitled note").localeCompare(b.title || "Untitled note"),
      );
    } else {
      sorted.sort((a, b) => b.updated_at.localeCompare(a.updated_at));
    }
    return sorted;
  });

  let pinnedNotes = $derived(filteredNotes.filter((n) => n.pinned));
  let regularNotes = $derived(filteredNotes.filter((n) => !n.pinned));

  let noteAttachments = $derived.by(() => {
    const ids = new Set(extractAttachmentIds(draftBody));
    return attachments.filter((a) => ids.has(a.id));
  });

  let noteTitlesLower = $derived.by(() => {
    const map = new Map<string, string>();
    for (const n of notes) {
      if (n.title.trim()) map.set(n.title.trim().toLowerCase(), n.id);
    }
    return map;
  });

  // Transform [[Wiki Links]] outside fenced/inline code blocks into safe interactive links.
  function injectWikiLinks(md: string): string {
    const parts = md.split(/(```[\s\S]*?```|`[^`\n]+`)/g);
    return parts
      .map((segment, idx) => {
        if (idx % 2 === 1) return segment;
        return segment.replace(/\[\[([^\]\n]+)\]\]/g, (_, rawTitle: string) => {
          const clean = rawTitle.trim();
          if (!clean) return rawTitle;
          const exists = noteTitlesLower.has(clean.toLowerCase());
          const safe = escapeHtml(clean);
          const cls = exists ? "wiki-link" : "wiki-link missing";
          return `<a href="#wiki" class="${cls}" data-wiki="${safe}">${safe}</a>`;
        });
      })
      .join("");
  }

  let activeFilterCount = $derived(
    (smartView !== "all" ? 1 : 0) + (activeFolder ? 1 : 0) + (activeTag ? 1 : 0),
  );

  let docOutline = $derived.by(() => {
    const items: { id: string; level: number; text: string; line: number }[] = [];
    const lines = (draftBody || "").split("\n");
    let inFence = false;
    let idx = 0;
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (/^\s*```/.test(line)) {
        inFence = !inFence;
        continue;
      }
      if (inFence) continue;
      const m = line.match(/^(#{1,3})\s+(.+?)\s*#*\s*$/);
      if (m) {
        items.push({
          id: `heading-${idx++}`,
          level: m[1].length,
          text: m[2].trim(),
          line: i,
        });
      }
    }
    return items;
  });

  function jumpToHeading(item: { id: string; line: number }) {
    if (previewEl) {
      const target = previewEl.querySelector(`#${item.id}`);
      if (target) {
        target.scrollIntoView({ behavior: "smooth", block: "start" });
      }
    }
    if (textareaEl && (editorMode === "edit" || editorMode === "split")) {
      const lines = draftBody.split("\n");
      let pos = 0;
      for (let i = 0; i < item.line && i < lines.length; i++) {
        pos += lines[i].length + 1;
      }
      textareaEl.focus();
      textareaEl.setSelectionRange(pos, pos);
    }
  }

  let renderedHtml = $derived.by(() => {
    const withAttachments = (draftBody || "").replace(
      /rattach:\/\/([0-9a-f-]{36})/gi,
      (full, id: string) => attachmentDataUrls[id] || full,
    );
    const withWiki = injectWikiLinks(withAttachments);
    const raw = marked.parse(withWiki, { async: false, gfm: true, breaks: false }) as string;

    // Make GFM task list checkboxes interactive by indexing each checkbox outside code blocks.
    let taskIdx = 0;
    const withTasks = raw.replace(
      /<input\b([^>]*?)type="checkbox"([^>]*?)>/gi,
      (_match, before: string, after: string) => {
        const checked = /\bchecked\b/i.test(before + after);
        const idx = taskIdx++;
        return `<input type="checkbox" class="task-checkbox" data-task-index="${idx}"${checked ? " checked" : ""} />`;
      },
    );

    // Add anchor IDs to h1–h3 headings matching docOutline indices.
    let hIdx = 0;
    const withHeadings = withTasks.replace(
      /<(h[1-3])>/gi,
      (_m, tag: string) => `<${tag} id="heading-${hIdx++}">`,
    );

    // Wrap fenced code blocks with a clean one-click Copy button.
    const withCopy = withHeadings.replace(
      /<pre>([\s\S]*?)<\/pre>/gi,
      '<div class="code-block-wrap"><button type="button" class="copy-code-btn">Copy</button><pre>$1</pre></div>',
    );

    return DOMPurify.sanitize(withCopy, {
      ADD_TAGS: ["input", "button"],
      ADD_ATTR: ["type", "checked", "data-task-index", "data-wiki", "class", "id"],
      ALLOWED_URI_REGEXP: /^(?:(?:https?|mailto|tel|data:image\/)|#|[^a-z]|[a-z+.-]+(?:[^a-z+.-:]|$))/i,
    });
  });

  function toggleTaskCheckbox(targetIndex: number) {
    const lines = draftBody.split("\n");
    let seen = 0;
    let inFence = false;
    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (/^\s*```/.test(line)) {
        inFence = !inFence;
        continue;
      }
      if (inFence) continue;
      const m = line.match(/^(\s*[-*+]\s+\[)([ xX])(\]\s?.*)$/);
      if (m) {
        if (seen === targetIndex) {
          const nextMark = m[2] === " " ? "x" : " ";
          lines[i] = `${m[1]}${nextMark}${m[3]}`;
          draftBody = lines.join("\n");
          scheduleSave();
          return;
        }
        seen++;
      }
    }
  }

  async function navigateWikiLink(title: string) {
    const existingId = noteTitlesLower.get(title.toLowerCase());
    if (existingId) {
      await openNote(existingId);
      return;
    }
    await flushSave();
    const created = await api.createNote(title, "", []);
    if (activeFolder && activeFolder !== UNFILED_FOLDER) {
      const moved = await api.setNoteFolder(created.id, activeFolder);
      activeNote = moved;
      draftFolder = moved.folder ?? "";
    } else {
      activeNote = created;
      draftFolder = "";
    }
    draftTitle = activeNote.title;
    draftTags = [...activeNote.tags];
    tagInput = "";
    draftBody = activeNote.body;
    isSaving = false;
    saveLabel = "Encrypted locally";
    confirmDelete = false;
    mobileEditing = true;
    await refreshNotes();
    showToast(`Created linked note "${title}".`);
  }

  let wordCount = $derived.by(() => {
    const trimmed = draftBody.trim();
    return trimmed ? trimmed.split(/\s+/).length : 0;
  });

  let readTimeLabel = $derived(
    wordCount === 0 ? "0 min read" : `${Math.max(1, Math.ceil(wordCount / 200))} min read`,
  );

  let taskProgress = $derived.by(() => {
    let total = 0;
    let done = 0;
    let inFence = false;
    for (const line of draftBody.split("\n")) {
      if (/^\s*```/.test(line)) {
        inFence = !inFence;
        continue;
      }
      if (inFence) continue;
      const m = line.match(/^\s*[-*+]\s+\[([ xX])\]\s?/);
      if (m) {
        total++;
        if (m[1] !== " ") done++;
      }
    }
    return total > 0 ? { total, done, pct: Math.round((done / total) * 100) } : null;
  });

  function onSearchInput() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      refreshNotes();
    }, 150);
  }

  async function openNote(id: string) {
    await flushSave(true);
    const note = await api.getNote(id);
    isNewDraft = false;
    activeNote = note;
    editorAnimKey += 1;
    draftTitle = note.title;
    draftFolder = note.folder ?? "";
    draftTags = [...note.tags];
    tagInput = "";
    draftBody = note.body;
    isSaving = false;
    saveLabel = "Encrypted locally";
    confirmDelete = false;
    mobileEditing = true;
    await loadBacklinks(note.id);
  }

  function hasDraftContent(): boolean {
    return (
      draftTitle.trim().length > 0 ||
      draftBody.trim().length > 0 ||
      draftTags.length > 0
    );
  }

  async function createNewNote(template?: NoteTemplate) {
    showTemplateMenu = false;
    await flushSave(true);
    sidebarTab = "notes";
    const built = template && template.id !== "blank" ? template.build() : null;
    const preTags = activeTag
      ? [...new Set([...(built?.tags ?? []), activeTag])].sort()
      : (built?.tags ?? []);
    const preFolder = activeFolder && activeFolder !== UNFILED_FOLDER ? activeFolder : "";

    // Named templates have real content so create immediately; blank notes stay an
    // unsaved in-memory draft until the user actually types something!
    if (built) {
      let created = await api.createNote(built.title, built.body, preTags);
      if (preFolder) {
        created = await api.setNoteFolder(created.id, preFolder);
      }
      isNewDraft = false;
      activeNote = created;
      editorAnimKey += 1;
      draftTitle = created.title;
      draftFolder = created.folder ?? "";
      draftTags = [...created.tags];
      tagInput = "";
      draftBody = created.body;
      backlinks = [];
      isSaving = false;
      saveLabel = "Encrypted locally";
      confirmDelete = false;
      mobileEditing = true;
      await refreshNotes();
      return;
    }

    const nowIso = new Date().toISOString();
    isNewDraft = true;
    activeNote = {
      id: DRAFT_NOTE_ID,
      title: "",
      folder: preFolder || null,
      tags: preTags,
      body: "",
      created_at: nowIso,
      updated_at: nowIso,
      deleted: false,
      pinned: false,
      content_hash: "",
    };
    editorAnimKey += 1;
    draftTitle = "";
    draftFolder = preFolder;
    draftTags = preTags;
    tagInput = "";
    draftBody = "";
    backlinks = [];
    isSaving = false;
    saveLabel = "Draft (not saved yet)";
    confirmDelete = false;
    mobileEditing = true;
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

  async function commitFolder() {
    if (!activeNote) return;
    if (isNewDraft) {
      if (hasDraftContent()) {
        await flushSave(false);
      }
      return;
    }
    const cleaned = draftFolder.trim().replace(/^\/+|\/+$/g, "") || null;
    if ((activeNote.folder ?? null) === cleaned) return;
    try {
      const updated = await api.setNoteFolder(activeNote.id, cleaned);
      activeNote = updated;
      draftFolder = updated.folder ?? "";
      await refreshNotes();
      scheduleAutoSync();
    } catch (err) {
      showToast(`Folder update failed: ${String(err)}`, true);
    }
  }

  function scheduleSave() {
    if (!activeNote) return;
    if (isNewDraft && !hasDraftContent() && !tagInput.trim()) {
      isSaving = false;
      saveLabel = "Draft (not saved yet)";
      clearTimeout(saveTimer);
      return;
    }
    isSaving = true;
    saveLabel = "Saving…";
    confirmDelete = false;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      void flushSave(false);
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

  async function flushSave(discardIfEmpty = false) {
    if (!activeNote) return;
    clearTimeout(saveTimer);
    saveTimer = undefined;

    if (tagInput.trim()) {
      addTagFromInput();
    }

    const cleanedFolder = draftFolder.trim().replace(/^\/+|\/+$/g, "") || null;

    if (isNewDraft) {
      if (!hasDraftContent()) {
        isSaving = false;
        if (discardIfEmpty) {
          activeNote = null;
          isNewDraft = false;
          backlinks = [];
          confirmDelete = false;
          saveLabel = "Encrypted locally";
        } else {
          saveLabel = "Draft (not saved yet)";
        }
        return;
      }

      try {
        const title = draftTitle.trim() || "Untitled note";
        let created = await api.createNote(title, draftBody, draftTags);
        if (cleanedFolder) {
          created = await api.setNoteFolder(created.id, cleanedFolder);
        }
        isNewDraft = false;
        activeNote = created;
        draftTitle = draftTitle.trim() ? created.title : "";
        draftFolder = created.folder ?? "";
        draftTags = [...created.tags];
        isSaving = false;
        saveLabel = "Encrypted locally";
        hasUnsyncedEdits = true;
        await refreshNotes();
        scheduleAutoSync();
      } catch (err) {
        isSaving = false;
        saveLabel = "Save error";
        showToast(`Save failed: ${String(err)}`, true);
      }
      return;
    }

    const folderChanged = (activeNote.folder ?? null) !== cleanedFolder;
    const title = draftTitle.trim() || "Untitled note";
    const changed =
      title !== activeNote.title ||
      draftBody !== activeNote.body ||
      draftTags.join("|") !== activeNote.tags.join("|");

    if (!changed && !folderChanged) {
      isSaving = false;
      saveLabel = "Encrypted locally";
      return;
    }

    try {
      let updated = activeNote;
      if (changed) {
        updated = await api.updateNote(activeNote.id, {
          title,
          body: draftBody,
          tags: draftTags,
        });
      }
      if (folderChanged) {
        updated = await api.setNoteFolder(activeNote.id, cleanedFolder);
      }
      activeNote = updated;
      draftFolder = updated.folder ?? "";
      draftTags = [...updated.tags];
      isSaving = false;
      saveLabel = "Encrypted locally";
      hasUnsyncedEdits = true;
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
    if (isNewDraft) {
      if (!hasDraftContent()) {
        showToast("Type something first to pin this note.");
        return;
      }
      await flushSave(false);
      if (isNewDraft || !activeNote) return;
    } else {
      await flushSave(false);
    }
    const updated = await api.setNotePinned(activeNote.id, !activeNote.pinned);
    activeNote = updated;
    await refreshNotes();
    showToast(updated.pinned ? "Pinned to top." : "Unpinned note.");
    scheduleAutoSync();
  }

  async function handleDelete() {
    if (!activeNote) return;
    if (isNewDraft) {
      clearTimeout(saveTimer);
      activeNote = null;
      isNewDraft = false;
      backlinks = [];
      confirmDelete = false;
      mobileEditing = false;
      showToast("Empty draft discarded.");
      return;
    }
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    const id = activeNote.id;
    clearTimeout(saveTimer);
    await api.deleteNote(id);
    activeNote = null;
    backlinks = [];
    confirmDelete = false;
    mobileEditing = false;
    await refreshNotes();
    showToast("Moved to Trash.");
    scheduleAutoSync();
  }

  async function handleRestore(id: string) {
    const restored = await api.restoreNote(id);
    confirmPurgeId = null;
    confirmEmptyTrash = false;
    await refreshNotes();
    sidebarTab = "notes";
    isNewDraft = false;
    activeNote = restored;
    editorAnimKey += 1;
    draftTitle = restored.title;
    draftFolder = restored.folder ?? "";
    draftTags = [...restored.tags];
    tagInput = "";
    draftBody = restored.body;
    saveLabel = "Encrypted locally";
    mobileEditing = true;
    await loadBacklinks(restored.id);
    showToast("Note restored from Trash.");
    scheduleAutoSync();
  }

  async function handlePurge(id: string) {
    if (confirmPurgeId !== id) {
      confirmPurgeId = id;
      confirmEmptyTrash = false;
      return;
    }
    try {
      await api.purgeNote(id);
      confirmPurgeId = null;
      hasUnsyncedEdits = true;
      await refreshNotes();
      showToast("Deleted forever.");
      scheduleAutoSync();
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleEmptyTrash() {
    if (!confirmEmptyTrash) {
      confirmEmptyTrash = true;
      confirmPurgeId = null;
      return;
    }
    try {
      const removed = await api.emptyTrash();
      confirmEmptyTrash = false;
      confirmPurgeId = null;
      hasUnsyncedEdits = true;
      await refreshNotes();
      showToast(`Permanently deleted ${removed} note${removed === 1 ? "" : "s"}.`);
      scheduleAutoSync();
    } catch (err) {
      showToast(String(err), true);
    }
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
    if (isNewDraft) {
      if (!hasDraftContent()) {
        showToast("Type something first to export this note.");
        return;
      }
      await flushSave(false);
      if (isNewDraft || !activeNote) return;
    } else {
      await flushSave(false);
    }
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

  function handlePrint() {
    if (!activeNote) return;
    window.print();
  }

  async function handleDuplicate() {
    if (!activeNote) return;
    if (isNewDraft) {
      showToast("Save this draft first by typing a note.");
      return;
    }
    await flushSave(false);
    try {
      const copy = await api.duplicateNote(activeNote.id);
      activeNote = copy;
      draftTitle = copy.title;
      draftFolder = copy.folder ?? "";
      draftTags = [...copy.tags];
      tagInput = "";
      draftBody = copy.body;
      await refreshNotes();
      showToast(`Duplicated as "${copy.title}".`);
      scheduleAutoSync();
    } catch (err) {
      showToast(String(err), true);
    }
  }

  async function handleExportHtml() {
    if (!activeNote) return;
    await flushSave();
    const safeTitle = escapeHtml(activeNote.title || "Untitled note");
    const tagsHtml = draftTags
      .map((t) => `<span class="tag">#${escapeHtml(t)}</span>`)
      .join(" ");
    const folderHtml = draftFolder.trim()
      ? `<span class="folder">${escapeHtml(draftFolder.trim())}</span>`
      : "";
    const html = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>${safeTitle}</title>
<style>
  body{font-family:Georgia,Charter,serif;line-height:1.72;color:#1b1a17;background:#fdfcf9;max-width:74ch;margin:40px auto;padding:0 24px}
  h1{font-family:system-ui,-apple-system,sans-serif;font-size:2rem;letter-spacing:-0.025em;margin-bottom:8px}
  .meta{font-family:system-ui,sans-serif;font-size:13px;color:#6c675c;margin-bottom:24px;display:flex;gap:8px;flex-wrap:wrap}
  .tag,.folder{background:#ebe6dc;padding:2px 8px;border-radius:99px}
  code{font-family:ui-monospace,monospace;font-size:0.88em;background:#ebe6dc;padding:2px 5px;border-radius:4px}
  pre{background:#ebe6dc;padding:14px;border-radius:8px;overflow:auto}
  pre code{background:transparent;padding:0}
  blockquote{border-left:3px solid #2a594c;margin:1em 0;padding:2px 16px;color:#535047}
  img{max-width:100%;border-radius:8px}
  table{border-collapse:collapse;width:100%}th,td{border:1px solid #d5cfc3;padding:7px 10px;text-align:left}
</style>
</head>
<body>
<h1>${safeTitle}</h1>
<div class="meta">${folderHtml}${tagsHtml}</div>
<article>${renderedHtml}</article>
</body>
</html>`;
    const blob = new Blob([html], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safeName = (activeNote.title || "note")
      .toLowerCase()
      .replace(/[^a-z0-9-_]+/g, "-")
      .replace(/^-|-$/g, "");
    a.href = url;
    a.download = `${safeName || activeNote.id}.html`;
    a.click();
    URL.revokeObjectURL(url);
    showToast(`Exported ${a.download}`);
  }

  async function handleSync() {
    await flushSave();
    syncing = true;
    try {
      const report = await api.syncNow();
      keyMismatchBanner = "";
      hasUnsyncedEdits = false;
      lastSyncedAt = new Date().toISOString();
      await refreshNotes();
      if (activeNote && !isNewDraft) {
        try {
          const refreshed = await api.getNote(activeNote.id);
          activeNote = refreshed;
          draftTitle = refreshed.title;
          draftFolder = refreshed.folder ?? "";
          draftTags = [...refreshed.tags];
          draftBody = refreshed.body;
          await loadBacklinks(refreshed.id);
        } catch {
          activeNote = null;
          backlinks = [];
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
      const msg = String(err);
      if (/newer key version|rotated/i.test(msg)) {
        keyMismatchBanner =
          "Your passphrase was updated on another device. Tap Re-sync to safely pull the latest encrypted vault.";
      }
      showToast(msg, true);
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

<div class="app-shell">
  {#if isDesktop}
    <TitleBar
      version={appInfo?.version ?? ""}
      surface={!status || !status.unlocked ? "gate" : "workspace"}
    />
  {/if}
  {#if !status}
    <div class="gate-backdrop">
      <p style="color:var(--ink-muted);font-size:14px;">Loading Rust Notes…</p>
    </div>
  {:else if !status.unlocked}
    <VaultGate
      {status}
      mode={resolvedMode}
      appVersion={appInfo?.version ?? ""}
      initialMode={gateInitialMode}
      initialNotice={gateInitialNotice}
      onToggleTheme={toggleTheme}
      onUnlocked={handleUnlocked}
    />
  {:else}
    <main class={["workspace", { "mobile-editing": mobileEditing, "focus-mode": focusMode }]}>
      <aside class="sidebar" aria-label="Notes sidebar">
        <div class="sidebar-top">
          <div class="brand">
            <div class="brand-mark" aria-hidden="true">
              <img src={logoUrl} alt="" />
            </div>
            <div class="brand-text">
              <h1 class="brand-title" style="font-size:15.5px;">Rust Notes</h1>
              {#if appInfo}
                <span class="version-pill">v{appInfo.version}</span>
              {/if}
            </div>
          </div>
          <div class="toolbar-group">
            <button
              type="button"
              class="icon-btn"
              title="Toggle light/dark mode (keeps current theme)"
              aria-label="Toggle light/dark mode"
              onclick={toggleTheme}
            >
              <Icon name={resolvedMode === "dark" ? "sun" : "moon"} size={16} />
            </button>
          <button
            type="button"
            class="icon-btn"
            title="Lock vault (clears key from memory)"
            aria-label="Lock vault"
            onclick={() => handleLock(false)}
          >
            <Icon name="lock" size={16} />
          </button>
        </div>
      </div>

      <div class="sidebar-controls">
        <div class="new-note-group">
          <button
            id="new-note-btn"
            type="button"
            class="btn btn-primary new-note-main"
            onclick={() => createNewNote()}
          >
            <Icon name="plus" size={15} />
            New Note
          </button>
          <button
            type="button"
            class="btn btn-primary new-note-toggle"
            title="Create from template"
            aria-label="Create note from template"
            aria-expanded={showTemplateMenu}
            onclick={() => (showTemplateMenu = !showTemplateMenu)}
          >
            <Icon name="chevron-down" size={14} />
          </button>

          {#if showTemplateMenu}
            <div class="template-menu" role="menu" aria-label="Starter templates">
              <div class="template-menu-title">
                <Icon name="sparkles" size={12} />
                Starter Templates
              </div>
              {#each NOTE_TEMPLATES as tpl (tpl.id)}
                <button
                  type="button"
                  role="menuitem"
                  class="template-item"
                  onclick={() => createNewNote(tpl)}
                >
                  <span class="template-item-label">{tpl.label}</span>
                  <span class="template-item-desc">{tpl.description}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>

        <div class="segmented two" role="tablist" aria-label="Sidebar view">
          <button
            type="button"
            class={{ active: sidebarTab === "notes" }}
            onclick={() => (sidebarTab = "notes")}
          >
            Notes <span class="tab-num">({notes.length})</span>
          </button>
          <button
            type="button"
            class={{ active: sidebarTab === "trash" }}
            onclick={() => (sidebarTab = "trash")}
          >
            Trash{#if trash.length > 0} <span class="tab-num">({trash.length})</span>{/if}
          </button>
        </div>

        {#if sidebarTab === "notes"}
          <div class="search-sort-row">
            <div class="search-wrap" style="flex:1;min-width:0;">
              <span class="search-icon">
                <Icon name="search" size={14} />
              </span>
              <input
                id="search-notes-input"
                class="input search-input"
                type="search"
                placeholder="Search…"
                bind:value={searchQuery}
                oninput={onSearchInput}
              />
            </div>
            <button
              type="button"
              class={["btn filter-toggle-btn", showFilters || activeFilterCount > 0 ? "btn-active-tint" : "btn-secondary"]}
              title="Toggle filters & views"
              aria-label="Toggle filters"
              aria-expanded={showFilters}
              onclick={() => (showFilters = !showFilters)}
            >
              <Icon name="sliders" size={14} />
              {#if activeFilterCount > 0}
                <span class="filter-badge tab-num">{activeFilterCount}</span>
              {/if}
            </button>
            <select
              class="select sort-select"
              aria-label="Sort notes"
              title="Sort notes"
              bind:value={sortBy}
            >
              <option value="newest">Newest</option>
              <option value="oldest">Oldest</option>
              <option value="title">A → Z</option>
            </select>
          </div>

          {#if showFilters}
            <div class="filters-drawer">
              <div class="tag-strip" aria-label="Smart views">
                <button
                  type="button"
                  class={["smart-chip", { active: smartView === "all" }]}
                  onclick={() => (smartView = "all")}
                >
                  All
                </button>
                {#if smartViewCounts.tasks > 0 || smartView === "tasks"}
                  <button
                    type="button"
                    class={["smart-chip", { active: smartView === "tasks" }]}
                    onclick={() => (smartView = smartView === "tasks" ? "all" : "tasks")}
                  >
                    <Icon name="check-square" size={11} />
                    Tasks <span class="tab-num">{smartViewCounts.tasks}</span>
                  </button>
                {/if}
                {#if smartViewCounts.files > 0 || smartView === "files"}
                  <button
                    type="button"
                    class={["smart-chip", { active: smartView === "files" }]}
                    onclick={() => (smartView = smartView === "files" ? "all" : "files")}
                  >
                    <Icon name="paperclip" size={11} />
                    Files <span class="tab-num">{smartViewCounts.files}</span>
                  </button>
                {/if}
                {#if smartViewCounts.untagged > 0 || smartView === "untagged"}
                  <button
                    type="button"
                    class={["smart-chip", { active: smartView === "untagged" }]}
                    onclick={() => (smartView = smartView === "untagged" ? "all" : "untagged")}
                  >
                    Untagged <span class="tab-num">{smartViewCounts.untagged}</span>
                  </button>
                {/if}
                {#if activeFilterCount > 0}
                  <button
                    type="button"
                    class="clear-filter-chip"
                    onclick={() => {
                      smartView = "all";
                      activeFolder = null;
                      activeTag = null;
                    }}
                  >
                    Clear
                  </button>
                {/if}
              </div>

              {#if allFolders.length > 0}
                <div class="tag-strip" aria-label="Filter by folder">
                  <button
                    type="button"
                    class={["folder-chip", { active: activeFolder === null }]}
                    onclick={() => (activeFolder = null)}
                  >
                    <Icon name="folder" size={11} />
                    All
                  </button>
                  {#each allFolders as folder}
                    <button
                      type="button"
                      class={["folder-chip", { active: activeFolder === folder }]}
                      onclick={() => (activeFolder = activeFolder === folder ? null : folder)}
                    >
                      <Icon name="folder" size={11} />
                      {folder}
                    </button>
                  {/each}
                  {#if hasUnfiledNotes}
                    <button
                      type="button"
                      class={["folder-chip", { active: activeFolder === UNFILED_FOLDER }]}
                      onclick={() =>
                        (activeFolder = activeFolder === UNFILED_FOLDER ? null : UNFILED_FOLDER)}
                    >
                      Unfiled
                    </button>
                  {/if}
                </div>
              {/if}

              {#if allTags.length > 0}
                <div class="tag-strip" aria-label="Filter by tag">
                  <button
                    type="button"
                    class={["tag-chip", { active: activeTag === null }]}
                    onclick={() => (activeTag = null)}
                  >
                    All Tags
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
          {/if}
        {/if}
      </div>

      <div class={["note-list", { compact: cardDensity === "compact" }]} aria-label={sidebarTab === "notes" ? "Notes list" : "Trash list"}>
        {#if sidebarTab === "notes"}
          {#if filteredNotes.length === 0}
            <div class="sidebar-empty">
              {searchQuery.trim()
                ? "No matching notes found."
                : activeFolder || activeTag
                  ? "No notes match the selected filter."
                  : "No notes yet. Tap New Note to start writing."}
            </div>
          {:else}
            {#if pinnedNotes.length > 0}
              <div class="list-section-label">
                <Icon name="pin" size={11} filled={true} />
                Pinned ({pinnedNotes.length})
              </div>
              {#each pinnedNotes as n (n.id)}
                <button
                  type="button"
                  class={["note-item", { active: activeNote?.id === n.id }]}
                  onclick={() => openNote(n.id)}
                >
                  <span class="note-item-title">
                    <span class="pin-glyph" aria-hidden="true">
                      <Icon name="pin" size={11} filled={true} />
                    </span>
                    <span class="note-title-text">{n.title || "Untitled note"}</span>
                  </span>
                  {#if n.snippet}
                    <span class="note-item-snippet">{n.snippet}</span>
                  {/if}
                  <span class="note-item-meta">
                    <span class="note-item-meta-left">
                      <span class="tab-num">{formatRelative(n.updated_at)}</span>
                      {#if n.folder}
                        <span class="note-folder-badge">
                          <Icon name="folder" size={10} />
                          {n.folder}
                        </span>
                      {/if}
                    </span>
                    <span class="note-item-tags">
                      {n.tags.length > 0 ? n.tags.map((t) => `#${t}`).join(" ") : ""}
                    </span>
                  </span>
                </button>
              {/each}
            {/if}

            {#if regularNotes.length > 0}
              {#if pinnedNotes.length > 0}
                <div class="list-section-label">All Notes ({regularNotes.length})</div>
              {/if}
              {#each regularNotes as n (n.id)}
                <button
                  type="button"
                  class={["note-item", { active: activeNote?.id === n.id }]}
                  onclick={() => openNote(n.id)}
                >
                  <span class="note-item-title">
                    <span class="note-title-text">{n.title || "Untitled note"}</span>
                  </span>
                  {#if n.snippet}
                    <span class="note-item-snippet">{n.snippet}</span>
                  {/if}
                  <span class="note-item-meta">
                    <span class="note-item-meta-left">
                      <span class="tab-num">{formatRelative(n.updated_at)}</span>
                      {#if n.folder}
                        <span class="note-folder-badge">
                          <Icon name="folder" size={10} />
                          {n.folder}
                        </span>
                      {/if}
                    </span>
                    <span class="note-item-tags">
                      {n.tags.length > 0 ? n.tags.map((t) => `#${t}`).join(" ") : ""}
                    </span>
                  </span>
                </button>
              {/each}
            {/if}
          {/if}
        {:else if trash.length === 0}
          <div class="sidebar-empty">Trash is empty.</div>
        {:else}
          <div class="trash-header-bar">
            <span class="trash-count tab-num">{trash.length} in Trash</span>
            <button
              type="button"
              class={["btn", confirmEmptyTrash ? "btn-danger-solid" : "btn-ghost danger-text"]}
              onclick={handleEmptyTrash}
            >
              <Icon name="trash" size={13} />
              <span>{confirmEmptyTrash ? `Confirm (${trash.length})` : "Empty Trash"}</span>
            </button>
          </div>
          {#each trash as t (t.id)}
            <div class="trash-item anim-list-item">
              <div class="trash-item-info">
                <span class="note-item-title">{t.title || "Untitled note"}</span>
                <span class="note-item-meta tab-num">{formatRelative(t.updated_at)}</span>
              </div>
              <div class="trash-item-actions">
                <button
                  type="button"
                  class="btn btn-secondary trash-action-btn"
                  title="Restore note"
                  onclick={() => handleRestore(t.id)}
                >
                  <Icon name="restore" size={13} />
                  <span>Restore</span>
                </button>
                <button
                  type="button"
                  class={["icon-btn trash-purge-btn", { armed: confirmPurgeId === t.id }]}
                  title={confirmPurgeId === t.id ? "Tap again to delete forever" : "Delete forever"}
                  aria-label={confirmPurgeId === t.id ? "Confirm permanent delete" : "Delete forever"}
                  onclick={() => handlePurge(t.id)}
                >
                  {#if confirmPurgeId === t.id}
                    <span class="purge-confirm-label">Sure?</span>
                  {:else}
                    <Icon name="trash" size={14} />
                  {/if}
                </button>
              </div>
            </div>
          {/each}
        {/if}
      </div>

      <div class="sidebar-footer">
        <div class="sync-status-row">
          <span
            class={[
              "sync-status-dot",
              {
                unsynced: hasUnsyncedEdits,
                synced: !hasUnsyncedEdits && Boolean(lastSyncedAt),
              },
            ]}
          ></span>
          <span class="tab-num">
            {#if syncing}
              Syncing with {activeProvider === "koofr" ? "Koofr" : "B2"}…
            {:else if hasUnsyncedEdits}
              Unsynced local edits
            {:else if lastSyncedAt}
              Synced {formatRelative(lastSyncedAt)}
            {:else}
              Not synced yet
            {/if}
          </span>
        </div>

        {#if updateResult?.status === "update_available"}
          <button
            type="button"
            class="update-sidebar-pill"
            onclick={() => openSettings("updates")}
          >
            <Icon name="arrow-up-circle" size={14} />
            <span>Update v{updateResult.latest_version} available</span>
          </button>
        {/if}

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
            class="btn btn-secondary settings-icon-btn"
            title="Cloud sync, security & updates"
            aria-label="Settings"
            onclick={() => openSettings("cloud")}
          >
            <Icon name="settings" size={15} />
            {#if updateResult?.status === "update_available"}
              <span class="btn-update-dot" aria-hidden="true"></span>
            {/if}
          </button>
        </div>

        <div class="account-footer">
          <span class="account-email" title={status.account_label ?? ""}>
            {status.account_label}
          </span>
          <span class="vault-pill" title={`Encryption key version ${status.key_version}`}>
            <Icon name="shield" size={11} />
            E2EE · v{status.key_version}
          </span>
        </div>
      </div>

      <button
        type="button"
        class="mobile-fab"
        aria-label="New note"
        title="New note"
        onclick={() => createNewNote()}
      >
        <Icon name="plus" size={22} />
      </button>
    </aside>

    <section class="editor-pane" aria-label="Note editor">
      {#if updateResult?.status === "update_available" && !updateBannerDismissed}
        <div class="update-banner" role="status">
          <div class="update-banner-left">
            <Icon name="arrow-up-circle" size={16} />
            <span>
              <strong>Rust Notes v{updateResult.latest_version}</strong> is available
              {#if appInfo}
                <span class="update-banner-sub">(you're on v{appInfo.version})</span>
              {/if}
            </span>
          </div>
          <div class="toolbar-group">
            <button
              type="button"
              class="btn btn-primary"
              onclick={() => openSettings("updates")}
            >
              View Update
            </button>
            <button
              type="button"
              class="icon-btn"
              aria-label="Dismiss update banner"
              onclick={() => (updateBannerDismissed = true)}
            >
              <Icon name="x" size={14} />
            </button>
          </div>
        </div>
      {/if}

      {#if keyMismatchBanner}
        <div class="sync-warning-banner" role="alert">
          <span>{keyMismatchBanner}</span>
          <button
            type="button"
            class="btn btn-primary"
            onclick={() =>
              handleLock(
                true,
                "Your passphrase was rotated on another device. Enter the latest passphrase to re-sync safely.",
              )}
          >
            Re-sync Vault
          </button>
        </div>
      {/if}

      {#if !activeNote}
        <div class="editor-empty">
          <div class="empty-icon">
            <Icon name="file" size={24} />
          </div>
          <h2>Select or create a note</h2>
          <p>
            Encrypted locally with Argon2id + AES-256-GCM before syncing to your Koofr or Backblaze B2 cloud.
          </p>
          <div class="quick-start-grid">
            {#each NOTE_TEMPLATES.slice(0, 3) as tpl (tpl.id)}
              <button
                type="button"
                class="quick-start-card"
                onclick={() => createNewNote(tpl)}
              >
                <span class="quick-start-icon">
                  <Icon name={tpl.id === "blank" ? "plus" : "sparkles"} size={15} />
                </span>
                <span class="quick-start-label">{tpl.label}</span>
                <span class="quick-start-desc">{tpl.description}</span>
              </button>
            {/each}
          </div>
          <div class="shortcut-hints">
            <span><kbd>Ctrl</kbd>+<kbd>N</kbd> New</span>
            <span><kbd>Ctrl</kbd>+<kbd>K</kbd> Search</span>
            <span><kbd>Ctrl</kbd>+<kbd>S</kbd> Save</span>
            <span><kbd>Ctrl</kbd>+<kbd>P</kbd> Print</span>
            <span><kbd>Ctrl</kbd>+<kbd>\</kbd> Focus</span>
          </div>
        </div>
      {:else}
        <div class="editor-toolbar">
          <div class="toolbar-group">
            <button
              type="button"
              class={["icon-btn focus-toggle-btn", { active: focusMode }]}
              title={focusMode ? "Show sidebar (Ctrl+\\)" : "Focus mode (Ctrl+\\)"}
              aria-label={focusMode ? "Show sidebar" : "Toggle focus mode"}
              onclick={() => (focusMode = !focusMode)}
            >
              <Icon name="panel-left" size={16} />
            </button>
            <button
              type="button"
              class="btn btn-ghost mobile-back"
              onclick={async () => {
                await flushSave(true);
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
            {#if docOutline.length > 0 || showOutline}
              <button
                type="button"
                class={["icon-btn", { active: showOutline }]}
                title="Document outline"
                aria-label="Toggle outline"
                aria-expanded={showOutline}
                onclick={() => (showOutline = !showOutline)}
              >
                <Icon name="outline" size={16} />
              </button>
            {/if}

            <div class="display-menu-wrap">
              <button
                type="button"
                class={["btn", showDisplayMenu ? "btn-active-tint" : "btn-ghost"]}
                title="Appearance, theme & typography"
                aria-label="Appearance settings"
                aria-expanded={showDisplayMenu}
                onclick={() => {
                  showDisplayMenu = !showDisplayMenu;
                  showMoreMenu = false;
                }}
              >
                <span class="aa-glyph">Aa</span>
              </button>
              {#if showDisplayMenu}
                <div class="display-popover appearance-popover" role="dialog" aria-label="Appearance">
                  <div class="display-label">Mode</div>
                  <div class="segmented" style="width:100%;">
                    <button
                      type="button"
                      class={{ active: appearance.mode === "light" }}
                      onclick={() => updateAppearance({ mode: "light" })}
                    >
                      Light
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.mode === "dark" }}
                      onclick={() => updateAppearance({ mode: "dark" })}
                    >
                      Dark
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.mode === "system" }}
                      onclick={() => updateAppearance({ mode: "system" })}
                    >
                      Auto
                    </button>
                  </div>

                  <div class="display-label" style="margin-top:10px;">Theme</div>
                  <div class="theme-chips">
                    {#each THEME_OPTIONS as opt (opt.id)}
                      <button
                        type="button"
                        class={["theme-chip", { active: appearance.theme === opt.id }]}
                        onclick={() => updateAppearance({ theme: opt.id })}
                      >
                        {opt.label}
                      </button>
                    {/each}
                  </div>

                  {#if resolvedMode === "dark"}
                    <label class="checkbox-row" style="margin-top:8px;font-size:12px;">
                      <input
                        type="checkbox"
                        checked={appearance.oled}
                        onchange={(e) =>
                          updateAppearance({ oled: (e.currentTarget as HTMLInputElement).checked })}
                      />
                      <span>OLED pure black</span>
                    </label>
                  {/if}

                  <div class="display-label" style="margin-top:10px;">Accent</div>
                  <div class="accent-swatches">
                    {#each ACCENT_OPTIONS as opt (opt.id)}
                      <button
                        type="button"
                        class={["accent-swatch", { active: appearance.accent === opt.id }]}
                        title={opt.label}
                        aria-label={opt.label}
                        style={`background:${opt.swatch}`}
                        onclick={() => updateAppearance({ accent: opt.id })}
                      ></button>
                    {/each}
                  </div>

                  <div class="display-label" style="margin-top:10px;">Reading Font</div>
                  <div class="segmented" style="width:100%;">
                    <button
                      type="button"
                      class={{ active: appearance.readerFont === "serif" }}
                      onclick={() => updateAppearance({ readerFont: "serif" })}
                    >
                      Serif
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.readerFont === "sans" }}
                      onclick={() => updateAppearance({ readerFont: "sans" })}
                    >
                      Sans
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.readerFont === "mono" }}
                      onclick={() => updateAppearance({ readerFont: "mono" })}
                    >
                      Mono
                    </button>
                  </div>

                  <div class="display-label" style="margin-top:10px;">Text Size</div>
                  <div class="segmented" style="width:100%;">
                    <button
                      type="button"
                      class={{ active: appearance.readerSize === "sm" }}
                      onclick={() => updateAppearance({ readerSize: "sm" })}
                    >
                      Small
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.readerSize === "md" }}
                      onclick={() => updateAppearance({ readerSize: "md" })}
                    >
                      Normal
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.readerSize === "lg" }}
                      onclick={() => updateAppearance({ readerSize: "lg" })}
                    >
                      Large
                    </button>
                  </div>

                  <div class="display-label" style="margin-top:10px;">List Density</div>
                  <div class="segmented two" style="width:100%;">
                    <button
                      type="button"
                      class={{ active: appearance.density === "comfortable" }}
                      onclick={() => updateAppearance({ density: "comfortable" })}
                    >
                      Roomy
                    </button>
                    <button
                      type="button"
                      class={{ active: appearance.density === "compact" }}
                      onclick={() => updateAppearance({ density: "compact" })}
                    >
                      Compact
                    </button>
                  </div>
                </div>
              {/if}
            </div>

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

            <div class="more-menu-wrap">
              <button
                type="button"
                class={["icon-btn", { active: showMoreMenu }]}
                title="More note actions"
                aria-label="More actions"
                aria-expanded={showMoreMenu}
                onclick={() => {
                  showMoreMenu = !showMoreMenu;
                  showDisplayMenu = false;
                  confirmDelete = false;
                }}
              >
                <Icon name="more" size={18} />
              </button>
              {#if showMoreMenu}
                <div class="more-popover" role="menu" aria-label="Note actions">
                  <button
                    type="button"
                    role="menuitem"
                    class="more-item"
                    onclick={async () => {
                      showMoreMenu = false;
                      if (isNewDraft) {
                        showToast("Save this draft first by typing a note.");
                        return;
                      }
                      await flushSave(false);
                      showHistoryModal = true;
                    }}
                  >
                    <Icon name="history" size={14} />
                    <span>Version History</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    class="more-item"
                    onclick={() => {
                      showMoreMenu = false;
                      void handleDuplicate();
                    }}
                  >
                    <Icon name="copy" size={14} />
                    <span>Duplicate Note</span>
                  </button>
                  <hr class="section-divider" />
                  <button
                    type="button"
                    role="menuitem"
                    class="more-item"
                    onclick={() => {
                      showMoreMenu = false;
                      void handleExport();
                    }}
                  >
                    <Icon name="download" size={14} />
                    <span>Export Markdown (.md)</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    class="more-item"
                    onclick={() => {
                      showMoreMenu = false;
                      void handleExportHtml();
                    }}
                  >
                    <Icon name="file-code" size={14} />
                    <span>Export Styled HTML</span>
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    class="more-item print-btn"
                    onclick={() => {
                      showMoreMenu = false;
                      handlePrint();
                    }}
                  >
                    <Icon name="printer" size={14} />
                    <span>Print / Save as PDF</span>
                  </button>
                  <hr class="section-divider" />
                  <button
                    type="button"
                    role="menuitem"
                    class={["more-item danger", { armed: confirmDelete && !isNewDraft }]}
                    onclick={async () => {
                      if (isNewDraft) {
                        showMoreMenu = false;
                        await handleDelete();
                        return;
                      }
                      if (!confirmDelete) {
                        confirmDelete = true;
                        return;
                      }
                      showMoreMenu = false;
                      await handleDelete();
                    }}
                  >
                    <Icon name="trash" size={14} />
                    <span>
                      {#if isNewDraft}
                        Discard Draft
                      {:else if confirmDelete}
                        Tap again to Delete
                      {:else}
                        Move to Trash
                      {/if}
                    </span>
                  </button>
                </div>
              {/if}
            </div>
          </div>
        </div>

        <div class="editor-header">
          {#key editorAnimKey}
            <input
              id="note-title-input"
              class="title-input anim-note-enter"
              type="text"
              placeholder="Note title"
              bind:value={draftTitle}
              oninput={scheduleSave}
            />
          {/key}
          <div class="meta-editor-row">
            <div class="folder-editor" aria-label="Note folder">
              <Icon name="folder" size={13} />
              <input
                id="note-folder-input"
                class="folder-input"
                type="text"
                list="folder-suggestions"
                placeholder="Folder…"
                bind:value={draftFolder}
                onchange={commitFolder}
                onblur={commitFolder}
                onkeydown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    (e.currentTarget as HTMLInputElement).blur();
                  }
                }}
              />
              <datalist id="folder-suggestions">
                {#each allFolders as f}
                  <option value={f}></option>
                {/each}
              </datalist>
            </div>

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
            <button
              type="button"
              class="fmt-btn fmt-icon-btn"
              title="Insert [[Wiki Link]] to another note"
              onclick={() => insertMarkdown("[[", "]]", "Note Title")}
            >
              <Icon name="link" size={12} />
              Link
            </button>
            <button
              type="button"
              class="fmt-btn fmt-icon-btn"
              title="Attach encrypted image or file (max 5 MB)"
              onclick={() => fileInputEl?.click()}
            >
              <Icon name="paperclip" size={12} />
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

        <div class={["editor-body-wrap", { split: editorMode === "split", reading: editorMode === "preview", "has-outline": showOutline && docOutline.length > 0 }]}>
          {#if editorMode === "edit" || editorMode === "split"}
            <textarea
              id="note-body-textarea"
              bind:this={textareaEl}
              class={["markdown-textarea", `size-${readerSize}`]}
              placeholder="Start writing in Markdown… Use [[Title]] to link notes or - [ ] for checklists."
              bind:value={draftBody}
              oninput={scheduleSave}
            ></textarea>
          {/if}

          {#if editorMode === "preview" || editorMode === "split"}
            <article class={["markdown-preview", `font-${readerFont}`, `size-${readerSize}`]} bind:this={previewEl}>
              {#if draftBody.trim()}
                {@html renderedHtml}
              {:else}
                <p style="color:var(--ink-muted);font-family:var(--font-sans);font-size:14px;">
                  Markdown preview will appear here.
                </p>
              {/if}
            </article>
          {/if}

          {#if showOutline && docOutline.length > 0}
            <nav class="outline-panel" aria-label="Document outline">
              <div class="outline-title">Outline</div>
              {#each docOutline as h (h.id)}
                <button
                  type="button"
                  class={["outline-item", `lvl-${h.level}`]}
                  onclick={() => jumpToHeading(h)}
                >
                  {h.text}
                </button>
              {/each}
            </nav>
          {/if}
        </div>

        {#if backlinks.length > 0}
          <div class="backlinks-bar" aria-label="Linked from other notes">
            <span class="backlinks-label">
              <Icon name="link" size={12} />
              Linked from
            </span>
            {#each backlinks as bl (bl.id)}
              <button
                type="button"
                class="backlink-chip"
                onclick={() => openNote(bl.id)}
              >
                {bl.title || "Untitled note"}
              </button>
            {/each}
          </div>
        {/if}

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
          <div class="statusbar-left">
            <span class="tab-num">{wordCount} {wordCount === 1 ? "word" : "words"} · {draftBody.length} chars · {readTimeLabel}</span>
            {#if taskProgress}
              <span class="task-progress-pill" title={`${taskProgress.done} of ${taskProgress.total} tasks completed`}>
                <Icon name="check-square" size={11} />
                <span class="tab-num">{taskProgress.done}/{taskProgress.total}</span>
                <span class="task-progress-track" aria-hidden="true">
                  <span class="task-progress-fill" style={`width:${taskProgress.pct}%`}></span>
                </span>
              </span>
            {/if}
          </div>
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
      {appInfo}
      {updateResult}
      {appearance}
      {resolvedMode}
      initialTab={settingsInitialTab}
      onClose={() => (showCloudModal = false)}
      onToast={showToast}
      onAppearanceChange={updateAppearance}
      onMirrored={() => void refreshNotes()}
      onRotated={(next) => {
        status = next;
      }}
      onUpdateResult={(res) => {
        updateResult = res;
        if (res.status === "update_available") {
          updateBannerDismissed = false;
        }
      }}
      onSaved={(saved, mins) => {
        activeProvider = saved.active_provider;
        autoSyncOnUnlock = saved.auto_sync_on_unlock;
        autoSyncOnSave = saved.auto_sync_on_save;
        autoLockMinutes = mins;
        showToast("Settings saved.");
      }}
    />
  {/if}

  {#if showPalette}
    <CommandPalette
      {notes}
      onClose={() => (showPalette = false)}
      onOpenNote={(id) => void openNote(id)}
      onNewNote={(tpl) => void createNewNote(tpl)}
      onSync={() => void handleSync()}
      onToggleTheme={toggleTheme}
      onToggleFocus={() => (focusMode = !focusMode)}
      onOpenSettings={(tab) => openSettings(tab)}
      onLock={() => void handleLock(false)}
    />
  {/if}

  {#if showHistoryModal && activeNote}
    <HistoryModal
      noteId={activeNote.id}
      noteTitle={activeNote.title}
      onClose={() => (showHistoryModal = false)}
      onToast={showToast}
      onRestored={(restored) => {
        activeNote = restored;
        draftTitle = restored.title;
        draftFolder = restored.folder ?? "";
        draftTags = [...restored.tags];
        draftBody = restored.body;
        void refreshNotes();
        scheduleAutoSync();
      }}
    />
  {/if}

  {#if lightboxSrc}
    <div
      class="lightbox-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={lightboxAlt}
      tabindex="-1"
      onclick={(e) => e.target === e.currentTarget && (lightboxSrc = null)}
      onkeydown={(e) => e.key === "Escape" && (lightboxSrc = null)}
    >
      <button
        type="button"
        class="lightbox-close"
        aria-label="Close image preview"
        onclick={() => (lightboxSrc = null)}
      >
        <Icon name="x" size={20} />
      </button>
      <img src={lightboxSrc} alt={lightboxAlt} class="lightbox-img" />
    </div>
  {/if}

  {#if toast}
    <div class={["toast", { error: toast.isError }]} role="status" aria-live="polite">
      <Icon name={toast.isError ? "x" : "check"} size={14} />
      <span>{toast.message}</span>
    </div>
  {/if}
{/if}
</div>

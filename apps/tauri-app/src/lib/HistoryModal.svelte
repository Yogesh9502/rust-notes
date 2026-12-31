<script lang="ts">
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import type { Note, SnapshotMeta } from "./types";

  let {
    noteId,
    noteTitle,
    onClose,
    onRestored,
    onToast,
  }: {
    noteId: string;
    noteTitle: string;
    onClose: () => void;
    onRestored: (restored: Note) => void;
    onToast: (msg: string, isError?: boolean) => void;
  } = $props();

  let snapshots = $state<SnapshotMeta[]>([]);
  let loading = $state(true);
  let selectedId = $state<string | null>(null);
  let previewNote = $state<Note | null>(null);
  let loadingPreview = $state(false);
  let restoring = $state(false);
  let error = $state("");

  $effect(() => {
    const id = noteId;
    loading = true;
    error = "";
    api
      .listNoteHistory(id)
      .then((list) => {
        snapshots = list;
        if (list.length > 0) {
          void selectSnapshot(list[0].id);
        }
      })
      .catch((err) => {
        error = String(err);
      })
      .finally(() => {
        loading = false;
      });
  });

  async function selectSnapshot(snapId: string) {
    selectedId = snapId;
    loadingPreview = true;
    error = "";
    try {
      previewNote = await api.loadNoteSnapshot(noteId, snapId);
    } catch (err) {
      error = String(err);
      previewNote = null;
    } finally {
      loadingPreview = false;
    }
  }

  async function restoreSelected() {
    if (!selectedId) return;
    restoring = true;
    error = "";
    try {
      const restored = await api.restoreNoteSnapshot(noteId, selectedId);
      onRestored(restored);
      onToast("Restored previous version (current version saved to history).");
      onClose();
    } catch (err) {
      error = String(err);
    } finally {
      restoring = false;
    }
  }

  function formatStamp(iso: string): string {
    return new Date(iso).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      hour: "numeric",
      minute: "2-digit",
    });
  }
</script>

<div
  class="modal-backdrop"
  role="presentation"
  onclick={(e) => e.target === e.currentTarget && onClose()}
>
  <div class="modal-card history-modal" role="dialog" aria-modal="true" aria-labelledby="hist-title">
    <div class="modal-header">
      <div class="modal-title-group">
        <Icon name="history" size={17} />
        <h2 id="hist-title">Version History</h2>
      </div>
      <button type="button" class="icon-btn" aria-label="Close" onclick={onClose}>
        <Icon name="x" size={16} />
      </button>
    </div>

    <p class="rotate-tip">
      Encrypted local snapshots for <strong>{noteTitle || "Untitled note"}</strong> (keeps latest 10 versions).
    </p>

    {#if error}
      <div class="alert alert-error">{error}</div>
    {/if}

    {#if loading}
      <p style="font-size:13px;color:var(--ink-muted);">Loading encrypted history…</p>
    {:else if snapshots.length === 0}
      <div class="meta-box" style="text-align:center;padding:24px 16px;">
        No earlier snapshots yet. Edit and save this note over time to build local restore points.
      </div>
    {:else}
      <div class="history-layout">
        <div class="history-list" role="listbox" aria-label="Saved versions">
          {#each snapshots as snap (snap.id)}
            <button
              type="button"
              role="option"
              aria-selected={selectedId === snap.id}
              class={["history-item", { active: selectedId === snap.id }]}
              onclick={() => selectSnapshot(snap.id)}
            >
              <span class="history-stamp tab-num">{formatStamp(snap.saved_at)}</span>
              <span class="history-meta tab-num">{snap.word_count} words</span>
            </button>
          {/each}
        </div>

        <div class="history-preview">
          {#if loadingPreview}
            <p style="font-size:13px;color:var(--ink-muted);">Decrypting snapshot…</p>
          {:else if previewNote}
            <div class="history-preview-title">{previewNote.title || "Untitled note"}</div>
            <pre class="history-preview-body">{previewNote.body || "(Empty body)"}</pre>
          {/if}
        </div>
      </div>

      <div class="modal-actions" style="justify-content:flex-end;">
        <button type="button" class="btn btn-secondary" onclick={onClose}>Close</button>
        <button
          type="button"
          class="btn btn-primary"
          disabled={!selectedId || restoring}
          onclick={restoreSelected}
        >
          <Icon name="restore" size={14} />
          {restoring ? "Restoring…" : "Restore This Version"}
        </button>
      </div>
    {/if}
  </div>
</div>

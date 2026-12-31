import { invoke } from "@tauri-apps/api/core";
import type {
  AppInfo,
  AttachmentMeta,
  AttachmentPayload,
  CloudSettings,
  Note,
  NoteSummary,
  PairingPayload,
  SnapshotMeta,
  SyncReport,
  UpdateCheckResult,
  VaultStatus,
} from "./types";

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),

  checkForUpdates: (token?: string) =>
    invoke<UpdateCheckResult>("check_for_updates", {
      token: token?.trim() || null,
    }),

  exportPairingCode: (pin: string, settings?: CloudSettings) =>
    invoke<string>("export_pairing_code", { pin, settings: settings ?? null }),

  importPairingCode: (code: string, pin: string) =>
    invoke<PairingPayload>("import_pairing_code", { code, pin }),

  downloadUpdate: (url: string, assetName: string) =>
    invoke<{ path: string; size_bytes: number }>("download_update", { url, assetName }),

  launchDownloadedUpdate: (path: string) =>
    invoke<void>("launch_downloaded_update", { path }),

  revealDownloadedUpdate: (path: string) =>
    invoke<void>("reveal_downloaded_update", { path }),

  openReleaseUrl: (url: string) => invoke<void>("open_release_url", { url }),

  vaultStatus: () => invoke<VaultStatus>("vault_status"),

  createVault: (accountLabel: string, passphrase: string, userSalt?: string) =>
    invoke<VaultStatus>("create_vault", {
      accountLabel,
      passphrase,
      userSalt: userSalt?.trim() || null,
    }),

  unlockVault: (passphrase: string, userSalt?: string) =>
    invoke<VaultStatus>("unlock_vault", {
      passphrase,
      userSalt: userSalt?.trim() || null,
    }),

  loginFromCloud: (
    accountLabel: string,
    passphrase: string,
    userSalt: string | undefined,
    settings: CloudSettings,
    replaceExisting = false,
  ) =>
    invoke<[VaultStatus, SyncReport]>("login_from_cloud", {
      accountLabel,
      passphrase,
      userSalt: userSalt?.trim() || null,
      settings,
      replaceExisting,
    }),

  lockVault: () => invoke<VaultStatus>("lock_vault"),

  listNotes: () => invoke<NoteSummary[]>("list_notes"),

  listTrash: () => invoke<NoteSummary[]>("list_trash"),

  searchNotes: (query: string) => invoke<NoteSummary[]>("search_notes", { query }),

  getNote: (id: string) => invoke<Note>("get_note", { id }),

  createNote: (title: string, body: string, tags: string[]) =>
    invoke<Note>("create_note", { title, body, tags }),

  duplicateNote: (id: string) => invoke<Note>("duplicate_note", { id }),

  listNoteHistory: (id: string) => invoke<SnapshotMeta[]>("list_note_history", { id }),

  loadNoteSnapshot: (noteId: string, snapshotId: string) =>
    invoke<Note>("load_note_snapshot", { noteId, snapshotId }),

  restoreNoteSnapshot: (noteId: string, snapshotId: string) =>
    invoke<Note>("restore_note_snapshot", { noteId, snapshotId }),

  updateNote: (
    id: string,
    patch: { title?: string; body?: string; tags?: string[] },
  ) =>
    invoke<Note>("update_note", {
      id,
      title: patch.title ?? null,
      body: patch.body ?? null,
      tags: patch.tags ?? null,
    }),

  setNotePinned: (id: string, pinned: boolean) =>
    invoke<Note>("set_note_pinned", { id, pinned }),

  setNoteFolder: (id: string, folder: string | null) =>
    invoke<Note>("set_note_folder", { id, folder: folder?.trim() || null }),

  getBacklinks: (id: string) => invoke<NoteSummary[]>("get_backlinks", { id }),

  deleteNote: (id: string) => invoke<void>("delete_note", { id }),

  restoreNote: (id: string) => invoke<Note>("restore_note", { id }),

  purgeNote: (id: string) => invoke<void>("purge_note", { id }),

  emptyTrash: () => invoke<number>("empty_trash"),

  exportNoteMarkdown: (id: string) => invoke<string>("export_note_markdown", { id }),

  exportAllMarkdown: () => invoke<string>("export_all_markdown"),

  saveAttachment: (filename: string, mimeType: string, dataB64: string) =>
    invoke<AttachmentMeta>("save_attachment", { filename, mimeType, dataB64 }),

  loadAttachment: (id: string) =>
    invoke<AttachmentPayload>("load_attachment", { id }),

  listAttachments: () => invoke<AttachmentMeta[]>("list_attachments"),

  deleteAttachment: (id: string) => invoke<void>("delete_attachment", { id }),

  rotateCredentials: (
    currentPassphrase: string,
    currentUserSalt: string | undefined,
    newPassphrase: string,
    newUserSalt: string | undefined,
  ) =>
    invoke<VaultStatus>("rotate_credentials", {
      currentPassphrase,
      currentUserSalt: currentUserSalt?.trim() || null,
      newPassphrase,
      newUserSalt: newUserSalt?.trim() || null,
    }),

  getCloudSettings: () => invoke<CloudSettings>("get_cloud_settings"),

  saveCloudSettings: (settings: CloudSettings) =>
    invoke<void>("save_cloud_settings", { settings }),

  syncNow: (provider?: "koofr" | "b2") =>
    invoke<SyncReport>("sync_now", { provider: provider ?? null }),

  mirrorClouds: () => invoke<[SyncReport, SyncReport]>("mirror_clouds"),
};

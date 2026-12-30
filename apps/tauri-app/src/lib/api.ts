import { invoke } from "@tauri-apps/api/core";
import type { CloudSettings, Note, NoteSummary, SyncReport, VaultStatus } from "./types";

export const api = {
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
  ) =>
    invoke<[VaultStatus, SyncReport]>("login_from_cloud", {
      accountLabel,
      passphrase,
      userSalt: userSalt?.trim() || null,
      settings,
    }),

  lockVault: () => invoke<VaultStatus>("lock_vault"),

  listNotes: () => invoke<NoteSummary[]>("list_notes"),

  searchNotes: (query: string) => invoke<NoteSummary[]>("search_notes", { query }),

  getNote: (id: string) => invoke<Note>("get_note", { id }),

  createNote: (title: string, body: string, tags: string[]) =>
    invoke<Note>("create_note", { title, body, tags }),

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

  deleteNote: (id: string) => invoke<void>("delete_note", { id }),

  exportNoteMarkdown: (id: string) => invoke<string>("export_note_markdown", { id }),

  getCloudSettings: () => invoke<CloudSettings>("get_cloud_settings"),

  saveCloudSettings: (settings: CloudSettings) =>
    invoke<void>("save_cloud_settings", { settings }),

  syncNow: (provider?: "koofr" | "b2") =>
    invoke<SyncReport>("sync_now", { provider: provider ?? null }),
};

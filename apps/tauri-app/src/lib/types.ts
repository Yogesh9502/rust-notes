export interface VaultStatus {
  exists: boolean;
  unlocked: boolean;
  vault_dir: string;
  account_label: string | null;
  account_id: string | null;
  cloud_prefix: string | null;
  has_user_salt: boolean;
  key_version: number;
}

export interface AttachmentMeta {
  id: string;
  filename: string;
  mime_type: string;
  size_bytes: number;
  created_at: string;
}

export interface AttachmentPayload {
  meta: AttachmentMeta;
  data_b64: string;
}

export interface Note {
  id: string;
  title: string;
  folder: string | null;
  tags: string[];
  body: string;
  created_at: string;
  updated_at: string;
  deleted: boolean;
  pinned: boolean;
  content_hash: string;
}

export interface NoteSummary {
  id: string;
  title: string;
  folder: string | null;
  tags: string[];
  updated_at: string;
  snippet: string;
  pinned: boolean;
  open_tasks: number;
  has_attachments: boolean;
}

export interface SnapshotMeta {
  id: string;
  note_id: string;
  saved_at: string;
  title: string;
  word_count: number;
  content_hash: string;
}

export interface PairingPayload {
  account_label: string;
  has_user_salt: boolean;
  settings: CloudSettings;
}

export interface KoofrSettings {
  base_url: string;
  email: string;
  app_password: string;
}

export interface B2Settings {
  endpoint: string;
  region: string;
  bucket: string;
  key_id: string;
  application_key: string;
}

export interface AppInfo {
  version: string;
  platform: string;
  repo: string;
}

export interface UpdateCheckResult {
  status: "update_available" | "up_to_date" | "unavailable";
  current_version: string;
  latest_version: string | null;
  release_url: string | null;
  download_url: string | null;
  asset_name: string | null;
  published_at: string | null;
  release_notes: string | null;
  message: string;
}

export interface CloudSettings {
  active_provider: "koofr" | "b2";
  auto_sync_on_unlock: boolean;
  auto_sync_on_save: boolean;
  auto_check_updates: boolean;
  github_update_token: string;
  koofr: KoofrSettings;
  b2: B2Settings;
}

export interface SyncReport {
  provider: string;
  uploaded: number;
  downloaded: number;
  conflicts: number;
  unchanged: number;
  attachments_uploaded: number;
  attachments_downloaded: number;
  meta_uploaded: boolean;
}

export function defaultCloudSettings(): CloudSettings {
  return {
    active_provider: "koofr",
    auto_sync_on_unlock: false,
    auto_sync_on_save: false,
    auto_check_updates: true,
    github_update_token: "",
    koofr: {
      base_url: "https://app.koofr.net/dav/Koofr",
      email: "",
      app_password: "",
    },
    b2: {
      endpoint: "",
      region: "",
      bucket: "",
      key_id: "",
      application_key: "",
    },
  };
}

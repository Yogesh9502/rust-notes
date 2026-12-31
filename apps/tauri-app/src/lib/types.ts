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

export interface CloudSettings {
  active_provider: "koofr" | "b2";
  auto_sync_on_unlock: boolean;
  auto_sync_on_save: boolean;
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

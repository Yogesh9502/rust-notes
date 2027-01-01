/// <reference types="vite/client" />

interface RustNotesAndroidBridge {
  openUrl(url: string): void;
  openDownloads(): void;
  getDownloadFolderLabel(): string;
  downloadAndInstallApk(url: string, fileName: string): void;
}

interface Window {
  RustNotesAndroid?: RustNotesAndroidBridge;
}

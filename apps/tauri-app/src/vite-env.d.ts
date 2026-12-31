/// <reference types="vite/client" />

interface RustNotesAndroidBridge {
  openUrl(url: string): void;
  downloadAndInstallApk(url: string, fileName: string): void;
}

interface Window {
  RustNotesAndroid?: RustNotesAndroidBridge;
}

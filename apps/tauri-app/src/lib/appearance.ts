export type ThemeId = "paper" | "sepia" | "rust" | "forest" | "slate" | "ocean";
export type ColorMode = "light" | "dark" | "system";
export type ResolvedMode = "light" | "dark";
export type AccentId = "theme" | "teal" | "terracotta" | "indigo" | "amber";
export type CardDensity = "comfortable" | "compact";
export type ReaderFont = "serif" | "sans" | "mono";
export type ReaderSize = "sm" | "md" | "lg";

export interface ThemeMeta {
  id: ThemeId;
  label: string;
  description: string;
  lightSwatch: [string, string, string]; // [bg, surface, accent]
  darkSwatch: [string, string, string];  // [bg, surface, accent]
}

export const THEME_OPTIONS: ThemeMeta[] = [
  {
    id: "paper",
    label: "Paper",
    description: "Warm neutral & ink",
    lightSwatch: ["#f3f0e8", "#fdfcf9", "#2a594c"],
    darkSwatch: ["#111110", "#1b1b18", "#5ba993"],
  },
  {
    id: "rust",
    label: "Rust",
    description: "Matches logo copper",
    lightSwatch: ["#f5ebe6", "#fdf8f6", "#9f4637"],
    darkSwatch: ["#18100f", "#231716", "#e08e7d"],
  },
  {
    id: "sepia",
    label: "Sepia",
    description: "Classic book pages",
    lightSwatch: ["#efe5d1", "#fbf5e7", "#7c5832"],
    darkSwatch: ["#17130e", "#221c15", "#d4a96a"],
  },
  {
    id: "forest",
    label: "Forest",
    description: "Calm pine & sage",
    lightSwatch: ["#ebf0eb", "#f7faf7", "#2d644c"],
    darkSwatch: ["#0e1411", "#161f1a", "#68b58f"],
  },
  {
    id: "slate",
    label: "Slate",
    description: "Cool studio indigo",
    lightSwatch: ["#edf0f5", "#fafbfd", "#3a538f"],
    darkSwatch: ["#0f1218", "#171c26", "#83a1ea"],
  },
  {
    id: "ocean",
    label: "Ocean",
    description: "Crisp mineral blue",
    lightSwatch: ["#e9f1f4", "#f6fbfd", "#1c6b82"],
    darkSwatch: ["#0c1418", "#131f25", "#5cb6cf"],
  },
];

export const ACCENT_OPTIONS: { id: AccentId; label: string; swatch: string }[] = [
  { id: "theme", label: "Theme Default", swatch: "conic-gradient(#2a594c, #b04a32, #364f8a, #9f6415, #2a594c)" },
  { id: "teal", label: "Forest Teal", swatch: "#2a594c" },
  { id: "terracotta", label: "Terracotta", swatch: "#b04a32" },
  { id: "indigo", label: "Indigo Ink", swatch: "#364f8a" },
  { id: "amber", label: "Warm Amber", swatch: "#9f6415" },
];

export interface AppearanceState {
  theme: ThemeId;
  mode: ColorMode;
  oled: boolean;
  accent: AccentId;
  density: CardDensity;
  readerFont: ReaderFont;
  readerSize: ReaderSize;
}

const VALID_THEMES = new Set<string>(THEME_OPTIONS.map((t) => t.id));
const VALID_MODES = new Set<string>(["light", "dark", "system"]);
const VALID_ACCENTS = new Set<string>(ACCENT_OPTIONS.map((a) => a.id));

/** Loads saved appearance preferences and seamlessly migrates legacy v1.4.x theme values. */
export function loadAppearance(): AppearanceState {
  if (typeof localStorage === "undefined") {
    return {
      theme: "paper",
      mode: "light",
      oled: false,
      accent: "theme",
      density: "comfortable",
      readerFont: "serif",
      readerSize: "md",
    };
  }

  const rawTheme = localStorage.getItem("rust-notes-theme") || "";
  let rawMode = localStorage.getItem("rust-notes-mode") || "";
  let oled = localStorage.getItem("rust-notes-oled") === "true";
  let theme: ThemeId = "paper";

  if (VALID_THEMES.has(rawTheme)) {
    theme = rawTheme as ThemeId;
  } else if (rawTheme === "dark") {
    theme = "paper";
    if (!rawMode) rawMode = "dark";
  } else if (rawTheme === "oled") {
    theme = "paper";
    if (!rawMode) rawMode = "dark";
    oled = true;
  } else if (rawTheme === "light" || !rawTheme) {
    theme = "paper";
  }

  const mode: ColorMode = VALID_MODES.has(rawMode) ? (rawMode as ColorMode) : "light";
  const rawAccent = localStorage.getItem("rust-notes-accent") || "theme";
  const accent: AccentId = VALID_ACCENTS.has(rawAccent) ? (rawAccent as AccentId) : "theme";
  const density: CardDensity =
    localStorage.getItem("rust-notes-density") === "compact" ? "compact" : "comfortable";
  const rawFont = localStorage.getItem("rust-notes-font") || "serif";
  const readerFont: ReaderFont =
    rawFont === "sans" || rawFont === "mono" ? rawFont : "serif";
  const rawSize = localStorage.getItem("rust-notes-font-size") || "md";
  const readerSize: ReaderSize = rawSize === "sm" || rawSize === "lg" ? rawSize : "md";

  return { theme, mode, oled, accent, density, readerFont, readerSize };
}

export function resolveColorMode(mode: ColorMode, systemDark: boolean): ResolvedMode {
  if (mode === "system") return systemDark ? "dark" : "light";
  return mode;
}

export function applyAppearanceToDom(state: AppearanceState, resolvedMode: ResolvedMode): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.setAttribute("data-theme", state.theme);
  root.setAttribute("data-mode", resolvedMode);
  root.setAttribute("data-oled", resolvedMode === "dark" && state.oled ? "true" : "false");
  root.setAttribute("data-accent", state.accent);
}

export function persistAppearance(state: AppearanceState): void {
  if (typeof localStorage === "undefined") return;
  localStorage.setItem("rust-notes-theme", state.theme);
  localStorage.setItem("rust-notes-mode", state.mode);
  localStorage.setItem("rust-notes-oled", state.oled ? "true" : "false");
  localStorage.setItem("rust-notes-accent", state.accent);
  localStorage.setItem("rust-notes-density", state.density);
  localStorage.setItem("rust-notes-font", state.readerFont);
  localStorage.setItem("rust-notes-font-size", state.readerSize);
}

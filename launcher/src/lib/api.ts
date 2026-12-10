import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Card = { name: string; vendor: "AMD" | "NVIDIA" | "Intel" | "Other"; vramGb: number; driver: string };

/** The package folder as the files in it stand: the launcher derives every choice from these. */
export type View = {
  root: string;
  /** bin\launch.ps1 and bin\larp.exe are both there. */
  packageOk: boolean;
  /** First line of BUILD.txt, or "". */
  build: string;
  appVersion: string;
  gameDir: string | null;
  /** game_scarlett_master.exe is in gameDir. */
  gameFound: boolean;
  /** No launcher.ini yet. */
  firstRun: boolean;
  console: "x" | "s";
  intro: boolean;
  /** options.ini: keys and values lowercased, comments stripped. */
  options: Record<string, string>;
  /** data\7952987A\settings.ini: keys lowercased, values as written. */
  settings: Record<string, string>;
  /** bindings.ini: keys as the file names them (MoveUp, RT, ...), values as written. */
  bindings: Record<string, string>;
  bindingsExist: boolean;
  card: Card | null;
  cpu: string;
  ramGb: number;
  /** RAM plus page file. */
  commitGb: number;
  os: string;
  /** The game is running (not a shader build). */
  running: boolean;
  /** larp.exe is building shaders without the game. */
  building: boolean;
};

/** Every map holds only the keys to set; lines for other keys, and all comments, are kept. */
export type Save = {
  console: "x" | "s";
  intro: boolean;
  options: Record<string, string>;
  settings: Record<string, string>;
  /** An empty value removes the key's line. */
  bindings: Record<string, string>;
};

export type Progress = { finished: number; total: number; etaSeconds: number | null };

/** `build` is true for the shader build's statuses; `progress` comes with "building" once larp.exe reports it. */
export type Status = { state: "idle" | "running" | "building" | "error"; message: string; build?: boolean; progress?: Progress };

/** What cache\shaders and cache\pipelines\blobs hold. */
export type CacheSize = { bytes: number; files: number };
/** `failed`: files that could not be removed. */
export type Cleared = { freedBytes: number; files: number; failed: number };

export const api = {
  state: () => invoke<View>("state"),
  setGameDir: (path: string) => invoke<View>("set_game_dir", { path }),
  save: (save: Save) => invoke<View>("save", { save }),
  start: () => invoke<void>("start"),
  /** Ends the game or a shader build. */
  stop: () => invoke<void>("stop"),
  /** Whether bin\larp.exe can build shaders without the game; null if it could not be asked. */
  preloadSupported: () => invoke<boolean | null>("preload_supported"),
  /** Runs launch.ps1 with RX6800_PRELOAD=1; progress and the end come as `status` events. */
  buildShaders: () => invoke<void>("build_shaders"),
  cacheSize: () => invoke<CacheSize>("cache_size"),
  /** Refused while the game or a build runs. */
  clearCache: () => invoke<Cleared>("clear_cache"),
  openFolder: (which: "logs" | "package" | "game") => invoke<void>("open_folder", { which }),
  /** Makes the zip in the package folder, shows it in Explorer, returns its path. */
  zipLogs: () => invoke<string>("zip_logs"),
  exportSettings: (path: string) => invoke<void>("export_settings", { path }),
  importSettings: (path: string) => invoke<View>("import_settings", { path }),
};

export const onStatus = (f: (s: Status) => void) => listen<Status>("status", (e) => f(e.payload));

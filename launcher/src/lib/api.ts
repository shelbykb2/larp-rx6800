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
  running: boolean;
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

export type Status = { state: "idle" | "running" | "error"; message: string };

export const api = {
  state: () => invoke<View>("state"),
  setGameDir: (path: string) => invoke<View>("set_game_dir", { path }),
  save: (save: Save) => invoke<View>("save", { save }),
  start: () => invoke<void>("start"),
  stop: () => invoke<void>("stop"),
  openFolder: (which: "logs" | "package" | "game") => invoke<void>("open_folder", { which }),
  /** Makes the zip in the package folder, shows it in Explorer, returns its path. */
  zipLogs: () => invoke<string>("zip_logs"),
  exportSettings: (path: string) => invoke<void>("export_settings", { path }),
  importSettings: (path: string) => invoke<View>("import_settings", { path }),
};

export const onStatus = (f: (s: Status) => void) => listen<Status>("status", (e) => f(e.payload));

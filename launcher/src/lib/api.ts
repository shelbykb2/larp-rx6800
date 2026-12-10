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
  /** A runtime or launcher update, or a roll back, is being installed. */
  updating: boolean;
  /** launcher.ini's update_check: look for a new release when the launcher starts. */
  updateCheck: boolean;
  /** The runtime release tag in bin\rx6800-release.txt; null when unknown (never updated by the launcher). */
  installedRelease: string | null;
  /** What Roll back would restore; null when there is no backup of the installed release. */
  rollback: Rollback | null;
  /** The releases have been looked at in this run; the two below are null until then. */
  checked: boolean;
  /** The newest runtime (rx6800-*) release, whether or not it is installed. */
  latestRuntime: Release | null;
  /** The newest launcher release above appVersion. */
  latestLauncher: Release | null;
  /** The launcher version a self-update put in place, waiting for a restart. */
  launcherUpdated: string | null;
  /** This run can replace its own exe (it is the package's bin\larp-launcher.exe). */
  selfUpdate: boolean;
};

/** A release on github.com/shelbykb2/larp-rx6800. */
export type Release = {
  tag: string;
  /** The tag without rx6800- or launcher-. */
  version: string;
  /** https://github.com/shelbykb2/larp-rx6800/releases/tag/<tag> */
  pageUrl: string;
  asset: string;
  size: number;
  /** GitHub gives a SHA-256 for the zip; without one it is not installed. */
  hasDigest: boolean;
};

/** `to` is null when the version before was unknown. */
export type Rollback = { from: string; to: string | null };

export type UpdateKind = "runtime" | "launcher";
export type UpdateProgress = { kind: UpdateKind; phase: "downloading" | "verifying" | "installing"; done: number; total: number };

/** Every map holds only the keys to set; lines for other keys, and all comments, are kept. */
export type Save = {
  console: "x" | "s";
  intro: boolean;
  updateCheck: boolean;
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
  /** One request to api.github.com; fills latestRuntime and latestLauncher. */
  checkUpdates: () => invoke<View>("check_updates"),
  /** Downloads, verifies and installs the release the last check found; progress comes as `update` events. Returns the message to show. */
  installUpdate: (kind: UpdateKind) => invoke<string>("install_update", { kind }),
  /** Restores the backup made when the installed runtime release was put in. */
  rollBack: () => invoke<string>("roll_back"),
  /** After a launcher update: starts the new exe and closes this one. */
  restartLauncher: () => invoke<void>("restart_launcher"),
};

export const onStatus = (f: (s: Status) => void) => listen<Status>("status", (e) => f(e.payload));
export const onUpdate = (f: (p: UpdateProgress) => void) => listen<UpdateProgress>("update", (e) => f(e.payload));

const RELEASES = "https://github.com/shelbykb2/larp-rx6800/";
/** Only the fork's own pages are opened from release data. */
export const isForkPage = (url: string) => url.startsWith(RELEASES) && !url.includes("..");

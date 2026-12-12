import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** The three builds: separate projects by different people. */
export type BuildId = "rx6800" | "larp-amd" | "larpcity";

export type Card = { name: string; vendor: "AMD" | "NVIDIA" | "Intel" | "Other"; vramGb: number; driver: string };

/** The package folder as the files in it stand: the launcher derives every choice from these. */
export type View = {
  root: string;
  /** bin\launch.ps1 and bin\larp.exe are both there. */
  packageOk: boolean;
  /** First line of BUILD.txt, or "". */
  build: string;
  /** The build the folder holds (bin\launcher-build.txt, else guessed from its files); null when not recognised. */
  buildId: BuildId | null;
  /** bin\launcher-build.txt exists. */
  buildMarker: boolean;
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
  /** bin\launch.ps1's LARP_PRESENT_SIZE (largest without a line); null when the launcher cannot change it there. */
  presentSize: string | null;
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
  /** A runtime or launcher update, a roll back, a build install or a switch is under way. */
  updating: boolean;
  /** launcher.ini's update_check: look for a new release when the launcher starts. */
  updateCheck: boolean;
  /** The installed release of the folder's build: rx6800's from bin\rx6800-release.txt, the others' from bin\launcher-build.txt; null when unknown. */
  installedRelease: string | null;
  /** What Roll back would restore; null when there is no backup of the installed release. */
  rollback: Rollback | null;
  /** The releases have been looked at in this run; the two below are null until then. */
  checked: boolean;
  /** The newest release of the folder's build (rx6800-*, amd-* or LarpCity's UPDATE zip), whether or not it is installed; null for an unknown build. */
  latestRuntime: Release | null;
  /** The newest launcher release above appVersion. */
  latestLauncher: Release | null;
  /** The launcher version a self-update put in place, waiting for a restart. */
  launcherUpdated: string | null;
  /** This run can replace its own exe (it is the package's bin\larp-launcher.exe). */
  selfUpdate: boolean;
};

/** A release of one of the three projects. */
export type Release = {
  tag: string;
  /** The tag without its prefix (rx6800-, launcher-, amd-, v). */
  version: string;
  /** https://github.com/<owner>/<repo>/releases/tag/<tag> */
  pageUrl: string;
  asset: string;
  size: number;
  /** GitHub gives a SHA-256 for the zip; without one it is not installed. */
  hasDigest: boolean;
};

/** `to` is null when the version before was unknown. */
export type Rollback = { from: string; to: string | null };

export type UpdateKind = "runtime" | "launcher";
/** `file`: the zip being downloaded. */
export type UpdateProgress = { kind: UpdateKind | "build"; phase: "downloading" | "verifying" | "installing"; done: number; total: number; file: string };

/** One build on the Builds tab. */
export type BuildEntry = {
  id: BuildId;
  label: string;
  projectUrl: string;
  /** What an install puts in: rx6800's release, larp-amd's zip, LarpCity's FULL zip. */
  latest: Release | null;
  /** rx6800 only: the larp-amd release it is laid over. */
  base: Release | null;
  /** Bytes an install downloads. */
  downloadSize: number | null;
  /** The folder holding it, user name taken out; null when not installed. */
  installedAt: string | null;
  /** This launcher runs from that folder. */
  current: boolean;
  /** Where an install would go. */
  target: string | null;
  /** Why its releases could not be read (rate limit, offline). */
  error: string | null;
};
export type BuildsView = { entries: BuildEntry[]; suggested: BuildId | null };

/** Every map holds only the keys to set; lines for other keys, and all comments, are kept. */
export type Save = {
  console: "x" | "s";
  intro: boolean;
  updateCheck: boolean;
  options: Record<string, string>;
  settings: Record<string, string>;
  /** An empty value removes the key's line. */
  bindings: Record<string, string>;
  /** bin\launch.ps1's LARP_PRESENT_SIZE line; left out, the script is not touched. */
  presentSize?: string;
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
  /** The installed builds and their releases; asks api.github.com only for what this run has not asked, or everything again with `again`. */
  builds: (again: boolean) => invoke<BuildsView>("builds", { again }),
  /** Downloads and installs a build into its own folder; progress comes as `update` events of kind "build". Returns the message to show. */
  installBuild: (id: BuildId, copyData: boolean) => invoke<string>("install_build", { id, copyData }),
  /** Starts the launcher of another installed build and closes this one. */
  switchBuild: (id: BuildId) => invoke<void>("switch_build", { id }),
};

export const onStatus = (f: (s: Status) => void) => listen<Status>("status", (e) => f(e.payload));
export const onUpdate = (f: (p: UpdateProgress) => void) => listen<UpdateProgress>("update", (e) => f(e.payload));

const PROJECT_PAGE = /^https:\/\/github\.com\/(shelbykb2\/larp-rx6800|iceboerg00\/larp-amd|larpcity\/larp)(\/releases(\/[A-Za-z0-9._\/-]*)?)?$/;
/** Only the three projects' own pages and their release pages are opened. */
export const isProjectPage = (url: string) => PROJECT_PAGE.test(url) && !url.includes("..");

export const BUILDS: Record<BuildId, { label: string; about: string }> = {
  rx6800: {
    label: "larp-rx6800",
    about:
      "A personal fork of larp-amd, tuned and tested on one Radeon RX 6800 at 1440p. It is larp-amd with its own larp.exe and replacement shaders laid over it; other cards may or may not gain from it.",
  },
  "larp-amd": {
    label: "larp-amd",
    about: "The AMD Radeon fork of larp by iceboerg00, which larp-rx6800 is based on. For Radeon cards in general.",
  },
  larpcity: {
    label: "LarpCity",
    about:
      "The upstream larp project's stable Windows build, made for NVIDIA cards. Its upscaler, frame generation and keys are set in the game (F10), not in this launcher.",
  },
};

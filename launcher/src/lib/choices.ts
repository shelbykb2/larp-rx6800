import type { Card, Save, View } from "./api";

/**
 * The launcher's settings, ported from the PowerShell launcher (bin\launcher.ps1): which choices each
 * control offers, how the current choice is read from options.ini / settings.ini / bindings.ini, how the
 * settings depend on each other, the recommendation, and which keys are written to which file.
 */

export type Option = { label: string; value: string };

export type SelectKey =
  | "console"
  | "language"
  | "resolution"
  | "present"
  | "display"
  | "rate"
  | "upscaler"
  | "mode"
  | "sharpening"
  | "framegen"
  | "lowLatency"
  | "texture"
  | "blur"
  | "mouse"
  | "prompts"
  | "firstPerson"
  | "wait"
  | "hold"
  | "cores"
  | "proxy"
  | "hud"
  | "taa"
  | "debug"
  | "heap"
  | "fsrVersion"
  | "threads"
  | "waves"
  | "budget";

export type Choices = Record<SelectKey, string> & {
  intro: boolean;
  /** launcher.ini's update_check: look for a new release at start. */
  updateCheck: boolean;
  bindingsOnly: boolean;
  /** The key boxes as typed, by binding name (MoveUp, RT, ...). */
  keys: Record<string, string>;
};

export type Setting = { key: SelectKey; label: string; hint: string; choices: Option[] };
export type Settings = Record<SelectKey, Setting>;

type Vendor = Card["vendor"];

export const KEYS: { id: string; label: string }[] = [
  { id: "MoveUp", label: "Move forward" },
  { id: "MoveDown", label: "Move back" },
  { id: "MoveLeft", label: "Move left" },
  { id: "MoveRight", label: "Move right" },
  { id: "RT", label: "RT (right trigger)" },
  { id: "LT", label: "LT (left trigger)" },
  { id: "A", label: "A button" },
  { id: "B", label: "B button" },
  { id: "X", label: "X button" },
  { id: "Y", label: "Y button" },
  { id: "LB", label: "LB (left bumper)" },
  { id: "RB", label: "RB (right bumper)" },
  { id: "LS", label: "Left stick click" },
  { id: "RS", label: "Right stick click" },
  { id: "Menu", label: "Menu button" },
  { id: "View", label: "View button (map)" },
  { id: "DpadUp", label: "D-pad up" },
  { id: "DpadDown", label: "D-pad down" },
  { id: "DpadLeft", label: "D-pad left" },
  { id: "DpadRight", label: "D-pad right" },
  { id: "LookUp", label: "Right stick up" },
  { id: "LookDown", label: "Right stick down" },
  { id: "LookLeft", label: "Right stick left" },
  { id: "LookRight", label: "Right stick right" },
];

/** The keys larp uses while a package has no bindings.ini (larp-hle's `DEFAULT_BINDINGS`), shown then. */
export const DEFAULT_KEYS: Record<string, string> = {
  MoveUp: "W",
  MoveDown: "S",
  MoveLeft: "A",
  MoveRight: "D",
  RT: "Mouse1",
  LT: "Mouse2",
  A: "Shift, Enter",
  B: "R, Backspace",
  X: "Space",
  Y: "F",
  LB: "Tab",
  RB: "Q",
  LS: "Ctrl",
  RS: "Mouse3",
  Menu: "Esc",
  View: "V",
  DpadUp: "Up",
  DpadDown: "Down",
  DpadLeft: "Left",
  DpadRight: "Right",
};

export const KEYS_NOTE =
  "Each gamepad button and which keys press it. Record takes the next key or mouse button you press. Several keys: separate with commas. Keys: letters, digits, Space, Enter, Esc, Tab, Shift, Ctrl, Alt, Backspace, Up, Down, Left, Right, Mouse1 to Mouse5. An empty box: larp's own key.";
export const KEYS_OFF_NOTE = 'The keys are used only with "Mouse and keyboard" on (above).';
export const BINDINGS_ONLY = {
  label: "Only these keys (turn off the built-in extra keys)",
  hint: "larp also has extra keys of its own; tick this when they get in the way of yours.",
};
export const CITY_RECOMMEND_NOTE = "Sets the console for your card's video memory and 60 frames a second.";
export const RECOMMEND_NOTE =
  "Sets the console, texture detail, upscaler, frame generation and low latency for your card, and every fix on the Problems tab back to its default. Fine-tune afterwards on the Graphics and Controls tabs.";

const KEY_NAME = /^([A-Za-z0-9]|Space|Enter|Esc|Tab|Shift|Ctrl|Alt|Backspace|Up|Down|Left|Right|Mouse[1-5])$/i;

const META: Record<SelectKey, { label: string; hint: string }> = {
  console: { label: "Console", hint: "Which Xbox larp acts as. The game picks its detail, its memory use and its own resolution from it." },
  language: { label: "Menu language", hint: "The language of the game's menus and subtitles." },
  resolution: {
    label: "Resolution",
    hint: "The size of the picture larp shows. Higher is sharper and slower. An ultrawide size fills a 21:9 or 32:9 monitor without black bars (with borderless fullscreen).",
  },
  present: {
    label: "Window picture size",
    hint: "The size the window's picture and frame generation work at. Largest: the game's interface size, usually 3840x2160. At the resolution: the Resolution above, with the interface scaled down to it (faster). Kept in bin\\launch.ps1.",
  },
  display: { label: "Display", hint: "Borderless fullscreen covers the whole monitor; Alt+Tab still works." },
  rate: { label: "Frame-rate cap", hint: "The most frames the game makes per second. Frame generation shows more pictures on top of these." },
  upscaler: { label: "Upscaler", hint: "Renders fewer pixels and fills in the rest: more frames per second. Frame generation needs FSR or DLSS here." },
  mode: { label: "Upscaler quality", hint: "How many pixels are rendered: Quality is sharper, Performance is faster." },
  sharpening: { label: "Sharpening", hint: "Makes an upscaled picture crisper. 0.2 to 0.4 is usually enough." },
  framegen: {
    label: "Frame generation",
    hint: "Shows an extra picture between the game's frames: smoother motion, slightly more input lag. XeSS downloads Intel's files once (77 MB).",
  },
  lowLatency: { label: "Low latency", hint: "Shortens the time from a key press to the picture. Use your card's own." },
  texture: { label: "Texture detail", hint: "Lower it on cards with 8 GB, or when the game stutters or crashes with too little video memory." },
  blur: { label: "Motion blur", hint: "Blurs fast movement like a camera does." },
  mouse: { label: "Mouse and keyboard", hint: "Play with mouse and keyboard instead of a gamepad. A connected gamepad keeps working." },
  prompts: { label: "Button prompts", hint: "Which buttons the game shows in its hints. Auto follows mouse and keyboard and a connected PlayStation pad." },
  firstPerson: { label: "First-person view", hint: "Plays from the character's eyes instead of behind them." },
  wait: { label: "Pipeline wait", hint: "For: short stutters while driving or turning. Try 8 ms. Side effect: something new can be missing for one frame." },
  hold: { label: "Start waits for", hint: "For: a long wait before the title screen. The rest is built while you play (some stutter at first)." },
  cores: { label: "CPU cores", hint: "For: stutter on Intel CPUs with E-cores. Try Free." },
  proxy: { label: "Frame generation pacing", hint: "Only with FSR frame generation. For: stutter, flicker or black frames with it: try larp's pacing." },
  hud: {
    label: "HUD in frame generation",
    hint: "For: a crash in a cutscene with frame generation on. Left out, the HUD stays still when you turn; in the generated frames it smears.",
  },
  taa: { label: "Game's anti-aliasing", hint: "For: a soft picture. Off makes thin lines jagged and the picture flicker under FSR or XeSS; keep it on." },
  debug: {
    label: "GPU crash data",
    hint: 'For: crashes ("device removed"). On lets larp learn from a crash and name the cause in the log; costs no measurable fps.',
  },
  heap: { label: "AMD crash fix", hint: "Keep Auto. A change builds all shaders again." },
  fsrVersion: {
    label: "FSR frame generation version",
    hint: "Only with FSR frame generation. Auto: 3.1 with AMD's swap chain (4.0 took an RX 9070 XT down there), else the newest the FidelityFX files in bin\\fsr offer. 4.0 needs FidelityFX files that offer it; without them the newest is used.",
  },
  threads: {
    label: "Shader build threads",
    hint: "How many CPU threads build the shaders at the first start. For: a crash while the shaders are built (amdxc64 in the log): try Fewer.",
  },
  waves: { label: "Shader wave width", hint: "Keep Auto. A change builds all shaders again." },
  budget: {
    label: "Stream budget",
    hint: "The game's memory for streamed textures and geometry. Lower it when the card's memory fills (the VRAM row of F9): the game drops texture detail to fit. Too low and textures load and drop in turn.",
  },
};

const o = (label: string, value: string): Option => ({ label, value });

function baseChoices(vendor: Vendor): Record<SelectKey, Option[]> {
  const amd = vendor === "AMD";
  const nvidia = vendor === "NVIDIA";
  return {
    console: [o("Xbox Series X (best picture; cards with 12 GB or more)", "x"), o("Xbox Series S (lower detail; cards with 8 to 10 GB)", "s")],
    language: [
      o("English (default)", "default"),
      o("Deutsch", "de"),
      o("Francais", "fr"),
      o("Polski", "pl"),
      o("Turkce", "tr"),
      o("Chinese (simplified)", "zh-CN"),
      o("Chinese (traditional)", "zh-TW"),
    ],
    resolution: [
      o("The game's (default)", "default"),
      o("3840x2160", "3840x2160"),
      o("2560x1440", "2560x1440"),
      o("1920x1080", "1920x1080"),
      o("1664x936", "1664x936"),
      o("1280x720", "1280x720"),
      o("3440x1440 (ultrawide 21:9)", "3440x1440"),
      o("2560x1080 (ultrawide 21:9)", "2560x1080"),
      o("3840x1600 (ultrawide 21:9)", "3840x1600"),
      o("5120x1440 (super ultrawide 32:9)", "5120x1440"),
    ],
    present: [o("Largest (default)", "largest"), o("At the resolution (faster)", "game")],
    display: [o("Window", "off"), o("Borderless fullscreen", "on")],
    rate: [o("30 (the game's own)", "30"), o("40", "40"), o("60 (default)", "60")],
    upscaler: [o("FSR (AMD; works on every card)", "fsr"), o("DLSS (NVIDIA cards only)", "dlss"), o("The game's own (no frame generation)", "off")],
    mode: [
      o("Native (full resolution, only smooths edges)", "native"),
      o("Quality", "quality"),
      o("Balanced (default)", "balanced"),
      o("Performance", "performance"),
      o("Ultra performance (blurry)", "ultra performance"),
    ],
    sharpening: [o("Off (default)", "off"), o("0.2", "0.2"), o("0.4", "0.4"), o("0.6", "0.6"), o("0.8", "0.8"), o("1.0", "1")],
    framegen: [
      o("Intel XeSS 2x (default; every card)", "xess2"),
      o("Off", "off"),
      o("Intel XeSS 3x (Intel Arc)", "xess3"),
      o("Intel XeSS 4x (Intel Arc)", "xess4"),
      o(amd ? "FSR 2x (with AMD's even pacing)" : "FSR 2x", "fsr2"),
      o("FSR 3x (where the card offers it; else 2x)", "fsr3"),
      o("FSR 4x (where the card offers it; else 2x)", "fsr4"),
      o("DLSS 2x (NVIDIA cards only)", "dlss2"),
      o("DLSS 3x (NVIDIA RTX 50)", "dlss3"),
      o("DLSS 4x (NVIDIA RTX 50)", "dlss4"),
    ],
    lowLatency: [
      o(nvidia ? "AMD Anti-Lag 2 (AMD cards only)" : "AMD Anti-Lag 2 (default)", "antilag2"),
      o(nvidia ? "NVIDIA Reflex (default)" : "NVIDIA Reflex (NVIDIA cards only)", "reflex"),
      o("NVIDIA Reflex + Boost (NVIDIA cards only)", "boost"),
      o("Off", "off"),
    ],
    texture: [o("Full (default)", "full"), o("1 level down (8 GB cards)", "1 level down"), o("2 levels down", "2 levels down")],
    blur: [o("The game's (default)", "default"), o("Off", "off"), o("On", "on")],
    mouse: [o("Off (gamepad)", "off"), o("On (1:1 mouse camera, the keys below)", "on")],
    prompts: [
      o("Auto (key caps with mouse and keyboard, else PlayStation/Xbox)", "auto"),
      o("Keyboard key caps", "keys"),
      o("PlayStation symbols", "playstation"),
      o("Xbox (the game's own)", "xbox"),
    ],
    firstPerson: [o("Off (default)", "off"), o("On", "on")],
    wait: [o("Full (default; always right)", "full"), o("8 ms (smoother)", "8"), o("4 ms (smoothest)", "4")],
    hold: [o("All shaders (default)", "all"), o("Only those used before (faster)", "drawn")],
    cores: [o("Fast cores (default)", "fast"), o("Free (Windows decides)", "free")],
    proxy: [o("AMD swap chain (default; AMD's own even pacing)", "on"), o("larp (try it if FSR frame generation stutters, flickers or shows black frames)", "off")],
    hud: [o("Left out (default)", "on"), o("In the generated frames", "off")],
    taa: [o("Keep the game's own (default)", "keep"), o("Off while FSR, XeSS or DLSS upscales", "auto")],
    debug: [o("On (default)", "on"), o("Off", "off")],
    heap: [o("Auto (on for AMD cards)", "default"), o("On", "on"), o("Off", "off")],
    fsrVersion: [o("Auto (3.1 with AMD's swap chain, else the newest)", "default"), o("3.1", "3.1"), o("4.0 (only if the FidelityFX files offer it; untested)", "4.0")],
    threads: [o("Max (default; all of the CPU)", "max"), o("Fewer (3/4 of the CPU, at most 8 on AMD)", "default")],
    waves: [o("Auto", "default"), o("32", "32"), o("64", "64")],
    budget: [o("The game's (default)", "default"), o("5000 MB", "5000"), o("4000 MB", "4000"), o("3000 MB", "3000"), o("2000 MB", "2000")],
  };
}

/** LarpCity's launch.ps1 reads only frame_rate (30, 40 or 60) and stream_budget from options.ini; the rest is set in the game (F10). */
export const gameOwnsGraphics = (view: View) => view.buildId === "larpcity";
const CITY_RATES = ["30", "40", "60"];
const BUDGET = /^(default|[1-9][0-9]{0,6})$/;
export const F10_NOTE =
  "LarpCity sets the upscaler, frame generation, low latency, the other graphics settings and the keys in the game: press F10 there. They are kept in its data folder, so this launcher leaves them alone.";

/** LARP_PRESENT_SIZE is larp-rx6800's: larp-amd's and LarpCity's larp.exe do not read it. */
export const setsPresentSize = (view: View) => view.buildId === "rx6800" && view.presentSize !== null;

const vendorOf = (view: View): Vendor => view.card?.vendor ?? "Other";
const ownUpscaler = (v: Vendor) => (v === "NVIDIA" ? "dlss" : "fsr");
const lagDefault = (v: Vendor) => (v === "NVIDIA" ? "reflex" : v === "AMD" ? "antilag2" : "off");

/** The choices for other makers' cards (`$notHere`); a choice that is set now always stays. */
function notHere(v: Vendor): string[] {
  const hide: string[] = [];
  if (v === "AMD" || v === "Intel") hide.push("dlss", "dlss2", "dlss3", "dlss4", "reflex", "boost");
  if (v === "NVIDIA" || v === "Intel") hide.push("antilag2");
  if (v === "AMD" || v === "NVIDIA") hide.push("xess3", "xess4");
  return hide;
}

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

/** A value no choice holds (a number typed into the file, say) stays as a choice of its own. */
export const customLabel = (value: string) => `${value} (custom)`;

/** Every control with the choices it offers on this card, given what is chosen now. */
export function settingsFor(view: View, choices: Choices): Settings {
  const vendor = vendorOf(view);
  const base = baseChoices(vendor);
  const hide = notHere(vendor);
  const out = {} as Settings;
  for (const key of Object.keys(base) as SelectKey[]) {
    const now = choices[key];
    let list = base[key];
    if (key === "upscaler" || key === "framegen" || key === "lowLatency") list = list.filter((c) => !hide.includes(c.value) || c.value === now);
    if (!list.some((c) => c.value === now)) list = [...list, o(customLabel(now), now)];
    out[key] = { key, ...META[key], choices: list };
  }
  return out;
}

export const labelOf = (s: Setting, value: string) => s.choices.find((c) => c.value === value)?.label ?? value;

/** `Index-Of`: a value the list does not hold gives its first entry. */
const pick = (list: Option[], value: string) => (list.some((c) => c.value === value) ? value : list[0].value);

/** The choices as the files hold them now (the `Get-Opt` / `Get-Set` reads of the PowerShell launcher). */
export function fromView(view: View): Choices {
  const vendor = vendorOf(view);
  const base = baseChoices(vendor);
  const opts = view.options;
  const game = view.settings;
  const opt = (k: string, fallback: string) => (opts[k] !== undefined && opts[k] !== "" ? opts[k] : fallback);
  const set = (k: string, fallback: string) => {
    const v = game[k];
    return v !== undefined && v !== "" && !same(v, "default") ? v : fallback;
  };
  const canon = (key: SelectKey, v: string) => base[key].find((c) => same(c.value, v))?.value ?? v;

  const xess = opt("xess_fg", "2");
  let framegen: string;
  if (/^[234]$/.test(xess)) framegen = "xess" + xess;
  else {
    const m = /^([234])x$/i.exec(set("frame_generation", "off"));
    framegen = m ? (same(set("frame_generator", "fsr"), "dlss") ? "dlss" : "fsr") + m[1] : "off";
  }

  const antilag = set("antilag2", "").toLowerCase();
  const reflex = set("reflex", "").toLowerCase();
  const lowLatency =
    antilag === "on"
      ? "antilag2"
      : reflex === "on" || reflex === "boost"
        ? same(game.reflex ?? "", "boost")
          ? "boost"
          : "reflex"
        : antilag === "off" || reflex === "off"
          ? "off"
          : lagDefault(vendor);

  const darner = opt("darner_mouse", "default").toLowerCase();
  const mouse = darner === "on" || darner === "off" ? darner : set("darner_mouse", "off");

  const keys: Record<string, string> = {};
  const bindingNames = Object.keys(view.bindings);
  for (const { id } of KEYS) {
    const name = bindingNames.find((n) => same(n, id));
    keys[id] = name ? view.bindings[name].replace(/#.*$/, "").trim() : view.bindingsExist ? "" : (DEFAULT_KEYS[id] ?? "");
  }

  return {
    console: view.console,
    intro: view.intro,
    updateCheck: view.updateCheck,
    language: canon("language", game.language !== undefined && game.language !== "" ? game.language : "default"),
    resolution: canon("resolution", set("resolution", "default")),
    present: canon("present", view.presentSize ?? "largest"),
    display: canon("display", set("borderless", "off")),
    rate: canon("rate", set("frame_rate", "60")),
    upscaler: canon("upscaler", set("upscaler", ownUpscaler(vendor))),
    mode: canon("mode", set("upscaler_mode", "balanced")),
    sharpening: canon("sharpening", set("upscaler_sharpening", "off")),
    framegen,
    lowLatency,
    texture: canon("texture", set("texture_detail", "full")),
    blur: canon("blur", game.motion_blur !== undefined && game.motion_blur !== "" ? game.motion_blur : "default"),
    mouse: canon("mouse", mouse),
    prompts: canon("prompts", opt("prompts", "auto")),
    firstPerson: canon("firstPerson", set("first_person", "off")),
    keys,
    bindingsOnly: same(opt("bindings_only", "off"), "on"),
    wait: canon("wait", opt("pipeline_wait", "full")),
    hold: canon("hold", opt("pipeline_hold", "all")),
    cores: canon("cores", opt("cpu_cores", "fast")),
    proxy: canon("proxy", opt("fg_proxy", "on")),
    hud: canon("hud", opt("fg_hudless", "on")),
    taa: canon("taa", opt("game_taa", "keep")),
    debug: canon("debug", opt("gpu_debug", "on")),
    heap: canon("heap", opt("heap_first_lane", "default")),
    fsrVersion: canon("fsrVersion", opt("fsr_fg_version", "default")),
    threads: canon("threads", opt("compile_threads", "max")),
    waves: canon("waves", opt("wave_lanes", "default")),
    budget: canon("budget", BUDGET.test(opt("stream_budget", "default")) ? opt("stream_budget", "default") : "default"),
    ...(gameOwnsGraphics(view) ? { rate: opts.frame_rate && CITY_RATES.includes(opts.frame_rate) ? opts.frame_rate : "60" } : {}),
  };
}

const KEY_ALIASES: Record<string, string> = {
  lmb: "Mouse1", "left click": "Mouse1", "left mouse": "Mouse1", "mouse left": "Mouse1",
  rmb: "Mouse2", "right click": "Mouse2", "right mouse": "Mouse2", "mouse right": "Mouse2",
  mmb: "Mouse3", "middle click": "Mouse3", "middle mouse": "Mouse3", "mouse middle": "Mouse3",
  escape: "Esc", control: "Ctrl", return: "Enter", spacebar: "Space",
};

/** A key as the user wrote it, in bindings.ini's spelling where it is a known other spelling of one. */
export function keyName(written: string): string {
  const k = written.trim().replace(/\s+/g, " ").toLowerCase();
  const button = /^(?:mouse|mb|mouse button|button) ?([1-5])$/.exec(k);
  return button ? `Mouse${button[1]}` : (KEY_ALIASES[k] ?? written.trim());
}

const splitKeys = (text: string) =>
  text
    .split(",")
    .map(keyName)
    .filter(Boolean);

const CODE_KEYS: Record<string, string> = {
  Space: "Space", Enter: "Enter", NumpadEnter: "Enter", Escape: "Esc", Tab: "Tab", Backspace: "Backspace",
  ShiftLeft: "Shift", ShiftRight: "Shift", ControlLeft: "Ctrl", ControlRight: "Ctrl", AltLeft: "Alt", AltRight: "Alt",
  ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
};

/** bindings.ini's name of a pressed key (`KeyboardEvent.code`), or undefined where it has none. */
export function keyOfCode(code: string): string | undefined {
  const plain = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(code);
  return plain ? (plain[1] ?? plain[2]) : CODE_KEYS[code];
}

/** bindings.ini's name of a pressed mouse button (`MouseEvent.button`). */
export function keyOfButton(button: number): string | undefined {
  return ["Mouse1", "Mouse3", "Mouse2", "Mouse4", "Mouse5"][button];
}

/** Each key box that holds something that is not a key, with the message to show next to it. */
export function keyErrors(choices: Choices): Record<string, string> {
  const errors: Record<string, string> = {};
  for (const { id } of KEYS) {
    const bad = splitKeys(choices.keys[id] ?? "").filter((k) => !KEY_NAME.test(k));
    if (bad.length) errors[id] = `Not a key: ${bad.join(", ")}`;
  }
  return errors;
}

/** The maps to save, as `Save-Choices` writes them. A key box with a mistake in it is left as the file has it. */
export function toSave(choices: Choices, view: View): Save {
  const console = choices.console === "s" ? "s" : "x";
  if (gameOwnsGraphics(view)) {
    const options = {
      frame_rate: CITY_RATES.includes(choices.rate) ? choices.rate : "60",
      stream_budget: BUDGET.test(choices.budget) ? choices.budget : "default",
    };
    return { console, intro: choices.intro, updateCheck: choices.updateCheck, options, settings: {}, bindings: {} };
  }
  const vendor = vendorOf(view);
  const fg = choices.framegen;

  const bindings: Record<string, string> = {};
  const typed = KEYS.some(({ id }) => splitKeys(choices.keys[id] ?? "").join(", ") !== (DEFAULT_KEYS[id] ?? ""));
  // No bindings.ini and the keys as larp's defaults: nothing is written, larp keeps them itself.
  if (view.bindingsExist || typed) {
    const errors = keyErrors(choices);
    for (const { id } of KEYS) if (!errors[id]) bindings[id] = splitKeys(choices.keys[id] ?? "").join(", ");
  }

  const xess = /^xess([234])$/.exec(fg);
  const options: Record<string, string> = {
    heap_first_lane: choices.heap,
    wave_lanes: choices.waves,
    fsr_fg_version: choices.fsrVersion,
    gpu_debug: choices.debug,
    pipeline_wait: choices.wait,
    cpu_cores: choices.cores,
    compile_threads: choices.threads,
    pipeline_hold: choices.hold,
    fg_proxy: choices.proxy,
    xess_fg: xess ? xess[1] : "off",
    game_taa: choices.taa,
    fg_hudless: choices.hud,
    bindings_only: choices.bindingsOnly ? "on" : "off",
    prompts: choices.prompts,
    // options.ini no longer fixes what the game's settings hold (it would win over F10 and this launcher).
    frame_rate: "default",
    darner_mouse: "default",
    antilag2: "menu",
  };

  let upscaler = choices.upscaler;
  if (fg !== "off" && upscaler === "off") upscaler = ownUpscaler(vendor);
  const lag = choices.lowLatency;
  const generated = /^(fsr|dlss)([234])$/.exec(fg);
  const settings: Record<string, string> = {
    resolution: choices.resolution,
    borderless: choices.display,
    frame_rate: choices.rate,
    upscaler,
    upscaler_mode: choices.mode,
    upscaler_sharpening: choices.sharpening,
    frame_generation: generated ? generated[2] + "x" : "off",
    frame_generator: fg.startsWith("dlss") ? "dlss" : "fsr",
    antilag2: lag === "antilag2" ? "on" : "off",
    reflex: lag === "reflex" ? "on" : lag === "boost" ? "boost" : "off",
    texture_detail: choices.texture,
    motion_blur: choices.blur,
    first_person: choices.firstPerson,
    darner_mouse: choices.mouse,
    language: choices.language,
  };

  const present = setsPresentSize(view) ? { presentSize: choices.present } : {};
  return { console, intro: choices.intro, updateCheck: choices.updateCheck, options, settings, bindings, ...present };
}

export type Changed = "upscaler" | "framegen" | "mouse" | "start";

/**
 * Frame generation takes its inputs from larp's upscaler: picking frame generation sets FSR (or DLSS),
 * and the game's own upscaler turns frame generation off. Returns the note to show under the controls.
 */
export function sync(choices: Choices, changed: Changed, view: View): { choices: Choices; note: string } {
  if (choices.framegen === "off" || choices.upscaler !== "off") return { choices, note: "" };
  if (changed === "upscaler") return { choices: { ...choices, framegen: "off" }, note: "Frame generation is off: it needs FSR or DLSS as upscaler." };
  const f = choices.framegen;
  const want = f.startsWith("dlss") ? "dlss" : f.startsWith("fsr") ? "fsr" : ownUpscaler(vendorOf(view));
  const list = settingsFor(view, choices).upscaler.choices;
  const upscaler = pick(list, want);
  return { choices: { ...choices, upscaler }, note: `Upscaler set to ${list.find((c) => c.value === upscaler)!.label}: frame generation needs it.` };
}

/** Which controls do anything with the other choices as they are (they are saved either way). */
export function enabled(choices: Choices) {
  const upscaled = choices.upscaler !== "off";
  const fsr = choices.framegen.startsWith("fsr");
  return { mode: upscaled, sharpening: upscaled, proxy: fsr, fsrVersion: fsr, keys: choices.mouse === "on" };
}

export function summary(choices: Choices, view: View): string {
  const console = choices.console === "s" ? "Xbox Series S" : "Xbox Series X";
  if (gameOwnsGraphics(view)) {
    const budget = choices.budget === "default" ? "the game's stream budget" : `a ${choices.budget} MB stream budget`;
    return `Starts as ${console}, ${choices.rate} frames a second, ${budget}. The rest is set in the game with F10.`;
  }
  const res = choices.resolution === "default" ? "the game's resolution" : choices.resolution;
  const display = choices.display === "on" ? "borderless" : "window";
  const up = choices.upscaler;
  const upText = up === "off" ? "the game's own upscaling" : `${up.toUpperCase()} ${choices.mode}`;
  const f = choices.framegen;
  let fgText =
    f === "off"
      ? "no frame generation"
      : "frame generation " + f.replace(/^(xess|fsr|dlss)(\d)$/, "$1 $2x").replace("xess", "XeSS").replace("fsr", "FSR").replace("dlss", "DLSS");
  if (f.startsWith("fsr")) fgText += choices.proxy === "on" ? " (AMD's pacing)" : " (larp's pacing)";
  const input = choices.mouse === "on" ? "mouse and keyboard" : "gamepad";
  return `Starts as ${console}, ${res} in a ${display}, ${upText}, ${fgText}, ${choices.rate} fps cap, ${input}.`;
}

/** Every fix on the Problems tab at its default. */
export function resetProblems(choices: Choices): Choices {
  return {
    ...choices,
    wait: "full",
    hold: "all",
    cores: "fast",
    proxy: "on",
    taa: "keep",
    debug: "on",
    hud: "on",
    heap: "default",
    fsrVersion: "default",
    threads: "max",
    waves: "default",
  };
}

/**
 * Series X from 12 GB on (11 GB cards report a little less), Series S below; textures one level down
 * on 8 GB; the card's own upscaler and low latency; XeSS 2x frame generation; every fix at its default.
 */
export function recommended(view: View, choices: Choices): Choices {
  const vendor = vendorOf(view);
  const vram = view.card?.vramGb ?? 0;
  if (gameOwnsGraphics(view)) return { ...choices, console: vram === 0 || vram >= 11 ? "x" : "s", rate: "60" };
  const lists = settingsFor(view, choices);
  const next: Choices = resetProblems({
    ...choices,
    console: vram === 0 || vram >= 11 ? "x" : "s",
    texture: vram > 0 && vram <= 8 ? "1 level down" : "full",
    upscaler: pick(lists.upscaler.choices, ownUpscaler(vendor)),
    mode: "balanced",
    framegen: "xess2",
    lowLatency: pick(lists.lowLatency.choices, lagDefault(vendor)),
    rate: "60",
  });
  return sync(next, "framegen", view).choices;
}

/** What `recommended` chose, in words. */
export function recommendedNote(view: View, choices: Choices): string {
  const s = settingsFor(view, choices);
  const vram = view.card?.vramGb ?? 0;
  const memory = vram ? `${vram} GB` : "unknown video memory";
  if (gameOwnsGraphics(view)) return `Set for ${view.card?.name ?? "unknown"} (${memory}): ${labelOf(s.console, choices.console)}, 60 frames a second.`;
  let fgText = labelOf(s.framegen, choices.framegen);
  if (choices.framegen.startsWith("fsr") && choices.proxy === "on") fgText = "FSR 2x through AMD's swap chain";
  return `Set for ${view.card?.name ?? "unknown"} (${memory}): ${labelOf(s.console, choices.console)}, textures ${choices.texture}, ${labelOf(
    s.upscaler,
    choices.upscaler,
  )} balanced, frame generation ${fgText}, ${labelOf(s.lowLatency, choices.lowLatency)}.`;
}

/** What the RX 9000 preset sets, and how the note names each. */
const RX9000: { key: SelectKey; value: string; name: string }[] = [
  { key: "upscaler", value: "fsr", name: "upscaler" },
  { key: "framegen", value: "fsr2", name: "frame generation" },
  { key: "fsrVersion", value: "default", name: "FSR frame generation version" },
  { key: "present", value: "game", name: "window picture size" },
];

const rx9000Keys = (view: View) => RX9000.filter((p) => p.key !== "present" || setsPresentSize(view));

const PICTURE_NOT_HERE = "only in a larp-rx6800 folder whose bin\\launch.ps1 the launcher can change";

export function rx9000Intro(view: View): string {
  const picture = setsPresentSize(view) ? ", and the window's picture at the resolution instead of 4K" : `. The window picture size is not set here: ${PICTURE_NOT_HERE}`;
  return `For an AMD Radeon RX 9070, 9070 XT or 9060 XT: FSR upscaling (FSR 4 on these cards), FSR 2x frame generation, FSR frame generation version Auto${picture}. Everything else stays as it is.`;
}

/** The RX 9000 preset: only its own settings change. */
export function rx9000(view: View, choices: Choices): Choices {
  const next = { ...choices };
  for (const p of rx9000Keys(view)) next[p.key] = p.value;
  return next;
}

/** What `rx9000` changed, in words. */
export function rx9000Note(view: View, before: Choices): string {
  const s = settingsFor(view, before);
  const short = (key: SelectKey, value: string) => labelOf(s[key], value).replace(/ \(.*\)$/, "");
  const parts = rx9000Keys(view).map(({ key, value, name }) =>
    before[key] === value ? `${name}: ${short(key, value)} (already)` : `${name}: ${short(key, value)} (was ${short(key, before[key])})`,
  );
  if (!setsPresentSize(view)) parts.push(`window picture size: not set (${PICTURE_NOT_HERE})`);
  return `Set for an RX 9000 card: ${parts.join("; ")}. Nothing else changed.`;
}

/** RX 5000 (RDNA 1) and older cards have no mesh shaders: the game draws no world on them (larp-amd issue 207). */
export const noMeshShaders = (gpu: string) => /RX\s*5\d{3}|RX\s*[45]\d0\b|Vega|GTX\s*1\d{3}/i.test(gpu);

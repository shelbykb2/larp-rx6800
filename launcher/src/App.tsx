import { open, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { FolderOpen, X } from "lucide-react";
import { AnimatePresence, motion, MotionConfig } from "motion/react";
import { KeyboardEvent, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Backdrop } from "./components/Backdrop";
import { ButtonEffects } from "./components/ButtonEffects";
import { Dialog } from "./components/Dialog";
import { TitleBar } from "./components/TitleBar";
import type { UpdateResult, UpdateState } from "./components/Updates";
import { api, BuildId, isProjectPage, onStatus, onUpdate, Status, UpdateKind, UpdateProgress, View } from "./lib/api";
import { Changed, Choices, fromView, recommended, recommendedNote, rx9000, rx9000Note, SelectKey, settingsFor, sync, toSave } from "./lib/choices";
import { About } from "./screens/About";
import { Builds } from "./screens/Builds";
import { Controls } from "./screens/Controls";
import { Graphics } from "./screens/Graphics";
import { Home } from "./screens/Home";
import { Problems } from "./screens/Problems";

const TABS = ["Home", "Graphics", "Controls", "Problems", "Builds", "About"] as const;
type Tab = (typeof TABS)[number];

type Notice = { text: string; error?: boolean; logs?: boolean };
type Launch = "game" | "build";

const SAVE_DELAY_MS = 350;
const SYNCED: Partial<Record<SelectKey, Changed>> = { upscaler: "upscaler", framegen: "framegen", mouse: "mouse" };
const BINDING_ERROR = /not a key|binding/i;

const today = () => {
  const d = new Date();
  return `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, "0")}${String(d.getDate()).padStart(2, "0")}`;
};

export default function App() {
  const [view, setView] = useState<View | null>(null);
  const [loadError, setLoadError] = useState("");
  const [choices, setChoices] = useState<Choices | null>(null);
  const [tab, setTab] = useState<Tab>("Home");
  const [status, setStatus] = useState<Status>({ state: "idle", message: "" });
  const [starting, setStarting] = useState<Launch | null>(null);
  /** undefined while larp.exe is being asked. */
  const [canBuild, setCanBuild] = useState<boolean | null | undefined>(undefined);
  const [buildResult, setBuildResult] = useState<Status | null>(null);
  const [fgNote, setFgNote] = useState("");
  const [recommendText, setRecommendText] = useState("");
  const [rx9000Text, setRx9000Text] = useState("");
  const [browseError, setBrowseError] = useState("");
  const [saveError, setSaveError] = useState("");
  const [notice, setNotice] = useState<Notice | null>(null);
  const [importPath, setImportPath] = useState<string | null>(null);
  const [installing, setInstalling] = useState<UpdateKind | null>(null);
  const [buildInstalling, setBuildInstalling] = useState<BuildId | null>(null);
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [updateResults, setUpdateResults] = useState<Partial<Record<UpdateKind, UpdateResult>>>({});
  const [checking, setChecking] = useState(false);
  const [checkError, setCheckError] = useState("");

  const viewRef = useRef<View | null>(null);
  viewRef.current = view;
  const pending = useRef<Choices | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);

  /** Takes the files' state as the choices: on load, after an import and after the game ran (F10 may have changed settings.ini). */
  const adopt = useCallback((v: View) => {
    setView(v);
    let c = fromView(v);
    if (v.firstRun) {
      c = recommended(v, c);
      setRecommendText(recommendedNote(v, c));
      setFgNote("");
    } else {
      const synced = sync(c, "start", v);
      c = synced.choices;
      setFgNote(synced.note);
    }
    setChoices(c);
  }, []);

  const flush = useCallback(async () => {
    window.clearTimeout(timer.current);
    const c = pending.current;
    const v = viewRef.current;
    pending.current = null;
    if (!c || !v) return "";
    try {
      setView(await api.save(toSave(c, v)));
      setSaveError("");
      return "";
    } catch (e) {
      setSaveError(String(e));
      return String(e);
    }
  }, []);

  const change = useCallback(
    (next: Choices) => {
      setChoices(next);
      pending.current = next;
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => void flush(), SAVE_DELAY_MS);
    },
    [flush],
  );

  const askCanBuild = useCallback(() => {
    api
      .preloadSupported()
      .then(setCanBuild)
      .catch(() => setCanBuild(null));
  }, []);

  useEffect(() => {
    api
      .state()
      .then((v) => {
        adopt(v);
        if (v.updateCheck)
          api
            .checkUpdates()
            .then(setView)
            .catch(() => undefined);
        if (v.running) setStatus({ state: "running", message: "" });
        else if (v.building) setStatus({ state: "building", message: "", build: true });
      })
      .catch((e) => setLoadError(String(e)));
    askCanBuild();
    const off = onStatus((s) => {
      setStatus(s);
      if (s.state === "running" || s.state === "building") return;
      setStarting(null);
      if (s.build) setBuildResult(s);
      if (s.state === "error") setNotice({ text: s.message, error: true, logs: true });
      api.state().then(adopt).catch(() => undefined);
      askCanBuild();
    });
    const offUpdate = onUpdate(setProgress);
    const block = (e: MouseEvent) => e.preventDefault();
    document.addEventListener("contextmenu", block, true);
    return () => {
      void off.then((f) => f());
      void offUpdate.then((f) => f());
      document.removeEventListener("contextmenu", block, true);
    };
  }, [adopt, askCanBuild]);

  // A minimised WebView2 window can miss the event that ends a run, which would leave the launcher
  // locked: the backend's own state is asked while a run shows.
  const busy = status.state === "running" || status.state === "building";
  useEffect(() => {
    if (!busy) return;
    const t = window.setInterval(() => {
      api
        .state()
        .then((v) => {
          if (v.running || v.building) return;
          setStatus((s) => {
            if (s.state !== "running" && s.state !== "building") return s;
            return { state: "idle", message: s.state === "building" ? "The shader build ended. Its log is logs\\shader-build.log." : "Ready" };
          });
          setStarting(null);
          adopt(v);
          askCanBuild();
        })
        .catch(() => undefined);
    }, 3000);
    return () => window.clearInterval(t);
  }, [busy, adopt, askCanBuild]);

  useEffect(() => {
    if (!notice || notice.error) return;
    const t = window.setTimeout(() => setNotice(null), 4000);
    return () => window.clearTimeout(t);
  }, [notice]);

  const settings = useMemo(() => (view && choices ? settingsFor(view, choices) : null), [view, choices]);
  const updating = installing !== null || buildInstalling !== null || (view?.updating ?? false);
  const locked = status.state === "running" || status.state === "building" || starting !== null || updating;

  const set = (key: SelectKey, value: string) => {
    if (!choices || !view) return;
    const next = { ...choices, [key]: value };
    const trigger = SYNCED[key];
    if (trigger) {
      const synced = sync(next, trigger, view);
      setFgNote(synced.note);
      change(synced.choices);
    } else change(next);
  };

  const fail = (e: unknown) => setNotice({ text: String(e), error: true });

  /** Saves the settings, then starts the game or a shader build with them. */
  const launch = async (what: Launch) => {
    if (!view || !choices) return;
    setStarting(what);
    setNotice(null);
    if (what === "build") setBuildResult(null);
    pending.current = choices;
    const error = await flush();
    if (error) {
      setStarting(null);
      setNotice({ text: `Not started: the settings could not be saved: ${error}`, error: true });
      return;
    }
    try {
      await (what === "game" ? api.start() : api.buildShaders());
      const v = await api.state();
      setView(v);
      if (v.running) setStatus((s) => (s.state === "running" ? s : { state: "running", message: "" }));
      else if (v.building) setStatus((s) => (s.state === "building" ? s : { state: "building", message: "", build: true }));
    } catch (e) {
      setNotice({ text: String(e), error: true, logs: true });
    } finally {
      setStarting(null);
    }
  };

  const browse = async () => {
    setBrowseError("");
    const dir = await open({ directory: true, title: "The game's folder: the one with game_scarlett_master.exe" });
    if (typeof dir !== "string") return;
    try {
      setView(await api.setGameDir(dir));
    } catch (e) {
      setBrowseError(String(e));
    }
  };

  const recommend = () => {
    if (!view || !choices) return;
    const c = recommended(view, choices);
    setFgNote("");
    setRecommendText(recommendedNote(view, c));
    setRx9000Text("");
    change(c);
  };

  const applyRx9000 = () => {
    if (!view || !choices) return;
    setFgNote("");
    setRecommendText("");
    setRx9000Text(rx9000Note(view, choices));
    change(rx9000(view, choices));
  };

  const exportSettings = async () => {
    if (!choices) return;
    pending.current = choices;
    const error = await flush();
    if (error) return setNotice({ text: `Not exported: the settings could not be saved: ${error}`, error: true });
    const path = await save({ defaultPath: `larp-rx6800-settings-${today()}.zip`, filters: [{ name: "larp-rx6800 settings", extensions: ["zip"] }] });
    if (!path) return;
    try {
      await api.exportSettings(path);
      setNotice({ text: `Settings saved to: ${path}` });
    } catch (e) {
      setNotice({ text: `Not exported: ${String(e)}`, error: true });
    }
  };

  const pickImport = async () => {
    const path = await open({ multiple: false, filters: [{ name: "larp-rx6800 settings", extensions: ["zip"] }] });
    if (typeof path === "string") setImportPath(path);
  };

  const confirmImport = async () => {
    const path = importPath;
    setImportPath(null);
    if (!path) return;
    window.clearTimeout(timer.current);
    pending.current = null;
    try {
      adopt(await api.importSettings(path));
      setNotice({ text: "Settings imported." });
    } catch (e) {
      setNotice({ text: `Not imported: ${String(e)}`, error: true });
    }
  };

  const openLogs = () => void api.openFolder("logs").catch(fail);

  const refresh = () => {
    api.state().then(setView).catch(() => undefined);
    askCanBuild();
  };

  const checkUpdates = async () => {
    setChecking(true);
    setCheckError("");
    try {
      setView(await api.checkUpdates());
    } catch (e) {
      setCheckError(String(e));
    } finally {
      setChecking(false);
    }
  };

  const runUpdate = async (kind: UpdateKind, work: () => Promise<string>) => {
    setInstalling(kind);
    setProgress(null);
    const done = (r: UpdateResult) => setUpdateResults((all) => ({ ...all, [kind]: r }));
    setUpdateResults((all) => ({ ...all, [kind]: undefined }));
    try {
      done({ kind, text: await work() });
    } catch (e) {
      done({ kind, text: String(e), error: true });
    } finally {
      setInstalling(null);
      setProgress(null);
      refresh();
    }
  };

  const updateActions = {
    install: (kind: UpdateKind) => void runUpdate(kind, () => api.installUpdate(kind)),
    rollBack: () => void runUpdate("runtime", api.rollBack),
    whatsNew: (url: string) => {
      if (isProjectPage(url)) void openUrl(url);
    },
    restart: () => void api.restartLauncher().catch(fail),
    check: () => void checkUpdates(),
  };

  const zipLogs = async () => {
    try {
      const path = await api.zipLogs();
      setNotice({ text: `Logs zipped: ${path}` });
    } catch (e) {
      fail(e);
    }
  };

  const onTabKey = (e: KeyboardEvent<HTMLButtonElement>, i: number) => {
    const to = e.key === "ArrowRight" ? (i + 1) % TABS.length : e.key === "ArrowLeft" ? (i - 1 + TABS.length) % TABS.length : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    setTab(TABS[to]);
    tabRefs.current[to]?.focus();
  };

  const props = view && choices && settings ? { view, choices, settings, set, change, locked } : null;
  const updates: UpdateState | null = view ? { view, locked, installing, progress, results: [updateResults.launcher, updateResults.runtime].filter((r) => r !== undefined), actions: updateActions } : null;
  const bindingError = BINDING_ERROR.test(saveError) ? saveError : "";

  return (
    <MotionConfig reducedMotion="user">
      <div className="app">
        <Backdrop />
        <ButtonEffects />
        <TitleBar />
        <nav className="tabbar" role="tablist" aria-label="Launcher sections">
          {TABS.map((t, i) => (
            <button
              key={t}
              ref={(el) => {
                tabRefs.current[i] = el;
              }}
              id={`tab-${t}`}
              role="tab"
              type="button"
              aria-selected={tab === t}
              aria-controls="tab-panel"
              tabIndex={tab === t ? 0 : -1}
              onClick={() => setTab(t)}
              onKeyDown={(e) => onTabKey(e, i)}
            >
              {t}
              {tab === t && <motion.i className="tab-mark" layoutId="tab-mark" transition={{ duration: 0.18 }} />}
            </button>
          ))}
          {locked && (
            <span className="tab-status">
              {starting
                ? "Starting"
                : buildInstalling
                  ? "Installing a build"
                  : updating
                    ? "Updating: settings locked"
                    : status.state === "building"
                      ? "Building shaders: settings locked"
                      : "Game running: settings locked"}
            </span>
          )}
        </nav>

        <main id="tab-panel" role="tabpanel" aria-labelledby={`tab-${tab}`} className="stage">
          {(notice || (saveError && !bindingError)) && (
            <div className={`app-notice ${notice?.error || (!notice && saveError) ? "error" : ""}`} role={notice?.error || saveError ? "alert" : "status"}>
              <span>{notice ? notice.text : `Settings not saved: ${saveError}`}</span>
              <div className="button-row">
                {(notice?.logs ?? false) && (
                  <button type="button" className="secondary-button" onClick={openLogs}>
                    <FolderOpen size={14} aria-hidden="true" /> Open logs folder
                  </button>
                )}
                {notice && (
                  <button type="button" className="icon-button" aria-label="Dismiss" onClick={() => setNotice(null)}>
                    <X size={14} />
                  </button>
                )}
              </div>
            </div>
          )}
          {loadError && (
            <div className="page">
              <p className="inline-notice error" role="alert">
                The launcher could not read the package folder: {loadError}
              </p>
            </div>
          )}
          <AnimatePresence mode="wait" initial={false}>
            <motion.div key={tab} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.12 }}>
              {props &&
                updates &&
                (tab === "Home" ? (
                  <Home
                    {...props}
                    status={status}
                    starting={starting}
                    canBuild={canBuild}
                    buildResult={buildResult}
                    recommendNote={recommendText}
                    rx9000Note={rx9000Text}
                    browseError={browseError}
                    updates={updates}
                    actions={{
                      start: () => void launch("game"),
                      build: () => void launch("build"),
                      stop: () => void api.stop().catch(fail),
                      browse: () => void browse(),
                      recommend,
                      rx9000: applyRx9000,
                      exportSettings: () => void exportSettings(),
                      importSettings: () => void pickImport(),
                      openLogs,
                      zipLogs: () => void zipLogs(),
                    }}
                  />
                ) : tab === "Graphics" ? (
                  <Graphics {...props} note={fgNote} />
                ) : tab === "Controls" ? (
                  <Controls {...props} bindingError={bindingError} />
                ) : tab === "Problems" ? (
                  <Problems {...props} goHome={() => setTab("Home")} />
                ) : tab === "Builds" ? (
                  <Builds
                    view={props.view}
                    locked={locked}
                    progress={progress}
                    installing={buildInstalling}
                    setInstalling={setBuildInstalling}
                    refresh={refresh}
                  />
                ) : (
                  <About
                    view={props.view}
                    updates={updates}
                    checking={checking}
                    checkError={checkError}
                    updateCheck={props.choices.updateCheck}
                    setUpdateCheck={(on) => change({ ...props.choices, updateCheck: on })}
                  />
                ))}
            </motion.div>
          </AnimatePresence>
        </main>

        {importPath && (
          <Dialog title="Import settings" onClose={() => setImportPath(null)}>
            <div className="dialog-body">
              <p>Replace your settings with the files of this zip?</p>
              <p className="muted">
                <code>{importPath}</code>
              </p>
              <p className="muted">A copy of your current settings is kept in the package folder.</p>
              <div className="button-row">
                <button type="button" className="primary-button" onClick={() => void confirmImport()}>
                  Replace my settings
                </button>
                <button type="button" className="secondary-button" onClick={() => setImportPath(null)}>
                  Cancel
                </button>
              </div>
            </div>
          </Dialog>
        )}
      </div>
    </MotionConfig>
  );
}

import { Cpu, Download, FileArchive, FolderOpen, FolderSearch, Gauge, Play, Square, Upload, Wand2 } from "lucide-react";
import { Choice, Section, Toggle } from "../components/Controls";
import { GlowCard } from "../components/GlowCard";
import { UpdateBanner, type UpdateState } from "../components/Updates";
import { BUILDS, type Progress, type Status } from "../lib/api";
import { CITY_RECOMMEND_NOTE, F10_NOTE, gameOwnsGraphics, noMeshShaders, RECOMMEND_NOTE, rx9000Intro, summary } from "../lib/choices";
import type { SettingsProps } from "./props";

export type HomeActions = {
  start: () => void;
  build: () => void;
  stop: () => void;
  browse: () => void;
  recommend: () => void;
  rx9000: () => void;
  exportSettings: () => void;
  importSettings: () => void;
  openLogs: () => void;
  zipLogs: () => void;
};

const BUILD_NOTE =
  "Does the long first-start work ahead of time. It uses the graphics card fully for about a quarter of an hour; worth doing after updating the build or the graphics driver.";

function BuildProgress({ progress }: { progress?: Progress }) {
  const share = progress && progress.total > 0 ? Math.min(1, progress.finished / progress.total) : 0;
  return (
    <div className="build-progress">
      <div
        className="build-bar"
        role="progressbar"
        aria-label="Shader build"
        aria-valuemin={0}
        aria-valuemax={progress?.total ?? 0}
        aria-valuenow={progress?.finished ?? 0}
      >
        <span style={{ width: `${share * 100}%` }} />
      </div>
      <p className="build-count">
        {progress
          ? `${progress.finished.toLocaleString()} of ${progress.total.toLocaleString()} · it moves in bursts, and pauses of a few minutes are normal`
          : "larp.exe is reading the list of shaders"}
      </p>
    </div>
  );
}

export function Home({
  view,
  choices,
  settings: s,
  set,
  change,
  locked,
  status,
  starting,
  canBuild,
  buildResult,
  recommendNote,
  rx9000Note,
  browseError,
  actions,
  updates,
}: SettingsProps & {
  status: Status;
  starting: "game" | "build" | null;
  /** undefined while larp.exe is being asked; null if it could not be. */
  canBuild: boolean | null | undefined;
  buildResult: Status | null;
  recommendNote: string;
  rx9000Note: string;
  browseError: string;
  actions: HomeActions;
  updates: UpdateState;
}) {
  const updating = updates.installing !== null || view.updating;
  const city = gameOwnsGraphics(view);
  const label = view.buildId ? BUILDS[view.buildId].label : "larp";
  const running = status.state === "running";
  const building = status.state === "building";
  const card = view.card;
  const title = running ? "Running" : building ? "Building shaders" : starting ? "Starting" : !view.gameFound ? "Choose the game's folder" : "Ready to play";
  const line = running
    ? status.message || "The game is running."
    : building
      ? "larp.exe is building the shaders and pipelines of earlier runs; the game does not start. Stop keeps what is built so far."
    : starting
      ? starting === "build"
        ? "Saving the settings and starting the shader build."
        : "Saving the settings and starting the game."
      : !view.packageOk
        ? "The launcher is not in the larp package folder."
        : !view.gameFound
          ? "Press Browse below and pick the folder with game_scarlett_master.exe."
          : "Changes save as you make them.";

  const cardText = card
    ? `Graphics card: ${card.name}${card.vramGb ? `, ${card.vramGb} GB video memory` : ""}${card.driver ? ` (driver ${card.driver})` : ""}`
    : "Graphics card: unknown";
  const lowMemory = view.ramGb > 0 && view.ramGb <= 24 && view.commitGb < 48;

  return (
    <div className="page">
      {!view.packageOk && (
        <div className="inline-notice error" role="alert">
          <span>
            This launcher must sit in the larp package folder, next to bin\launch.ps1 and bin\larp.exe. Move it there and start it again. It is now in:{" "}
            <code>{view.root}</code>
          </span>
        </div>
      )}

      <UpdateBanner {...updates} />

      <GlowCard className="hero">
        <div className="hero-body">
          <div>
            <span className="section-label">{running ? "In game" : label}</span>
            <h1 className="hero-title">{title}</h1>
            <p className="hero-line" role="status">
              {line}
            </p>
          </div>
          {running || building ? (
            <button type="button" className="start-button stop" onClick={actions.stop}>
              <Square size={16} fill="currentColor" aria-hidden="true" /> Stop
            </button>
          ) : (
            <button type="button" className="start-button" disabled={!view.packageOk || !view.gameFound || starting !== null || updating} onClick={actions.start}>
              <Play size={18} fill="currentColor" aria-hidden="true" /> {starting === "game" ? "Starting" : "Start"}
            </button>
          )}
        </div>
        {building && <BuildProgress progress={status.progress} />}
        <div className="build-row">
          <button
            type="button"
            className="secondary-button"
            disabled={!view.packageOk || !view.gameFound || canBuild !== true || running || building || starting !== null || updating}
            onClick={actions.build}
          >
            <Cpu size={14} aria-hidden="true" /> {building || starting === "build" ? "Building shaders" : "Build shaders"}
          </button>
          <div className="build-text">
            <p>{BUILD_NOTE}</p>
            {canBuild === false && (
              <p className="build-result bad">
                {view.buildId === "rx6800"
                  ? "Needs a newer larp.exe: this one cannot build shaders without starting the game."
                  : `Only larp-rx6800's larp.exe can build shaders without starting the game; with ${view.buildId ? label : "this build"} the first start does that work.`}
              </p>
            )}
            {canBuild === null && view.packageOk && <p className="build-result bad">Could not ask bin\larp.exe whether it can build shaders.</p>}
            {buildResult && !building && (
              <p className={`build-result ${buildResult.state === "error" ? "bad" : "ok"}`} role="status">
                {buildResult.message}
              </p>
            )}
          </div>
        </div>
        <p className="hero-summary">{summary(choices, view)}</p>
      </GlowCard>

      <Section title="This PC">
        <p className="card-line">{cardText}</p>
        {card && noMeshShaders(card.name) && (
          <p className="inline-notice error">
            {card.name} has no mesh shaders, which the game needs to draw its world: only the sky and the HUD would show. An RX 6000 / RTX 2000 or newer card is
            needed.
          </p>
        )}
        {lowMemory && (
          <p className="inline-notice">
            This PC has {view.ramGb} GB RAM and {view.commitGb} GB with the page file. larp needs about 11 GB: set Windows' page file to "System managed" (or 32
            GB) or it can run out of memory.
          </p>
        )}
      </Section>

      <fieldset className="lock" disabled={locked}>
        <Section title="The game's folder">
          <div className="folder-row">
            <input className="text-input" readOnly value={view.gameDir ?? ""} aria-label="The game's folder" placeholder="Not chosen yet" />
            <button type="button" className="secondary-button" onClick={actions.browse}>
              <FolderSearch size={14} aria-hidden="true" /> Browse...
            </button>
          </div>
          <p className={`folder-state ${view.gameFound ? "ok" : "bad"}`}>
            {view.gameFound
              ? "Found: game_scarlett_master.exe is in this folder."
              : "Not chosen yet: press Browse and pick the folder with game_scarlett_master.exe."}
          </p>
          {browseError && (
            <p className="inline-notice error" role="alert">
              {browseError}
            </p>
          )}
        </Section>

        <Section title="Settings for this PC">
          <div className="recommend">
            <button type="button" className="primary-button" onClick={actions.recommend}>
              <Wand2 size={14} aria-hidden="true" /> Use the recommended settings for this PC
            </button>
            <p className={recommendNote ? "recommend-note done" : "recommend-note"} role="status">
              {recommendNote || (city ? CITY_RECOMMEND_NOTE : RECOMMEND_NOTE)}
            </p>
          </div>
          {!city && (
            <div className="recommend">
              <button type="button" className="secondary-button" onClick={actions.rx9000}>
                <Gauge size={14} aria-hidden="true" /> Use the RX 9000 preset
              </button>
              <p className={rx9000Note ? "recommend-note done" : "recommend-note"} role="status">
                {rx9000Note || rx9000Intro(view)}
              </p>
            </div>
          )}
          <Choice setting={s.console} value={choices.console} onChange={(v) => set("console", v)} />
          <Toggle label="Play the intro video" hint="The game's opening video at each start." checked={choices.intro} onChange={(v) => change({ ...choices, intro: v })} />
          {city ? (
            <>
              <Choice setting={s.rate} value={choices.rate} onChange={(v) => set("rate", v)} />
              <Choice setting={s.budget} value={choices.budget} onChange={(v) => set("budget", v)} />
              <p className="row-note">{F10_NOTE}</p>
            </>
          ) : (
            <Choice setting={s.language} value={choices.language} onChange={(v) => set("language", v)} />
          )}
        </Section>
      </fieldset>

      <Section title="Start">
        <p className="body-text">
          Press Start. The first start after an update builds the shaders once, which takes a while; later starts take seconds.
          {view.buildId === "rx6800" && " Build shaders does that work without starting the game."}
          {city
            ? " In the game: F10 opens the graphics and controls settings, F9 shows the frame rate and memory use."
            : " In the game: F10 opens the graphics settings (the same as the Graphics tab), F9 shows the frame rate and memory use."}
        </p>
        <p className="body-text">
          {city
            ? "Something goes wrong? See LarpCity's README.txt in the package folder."
            : "Something goes wrong? Open the Problems tab: each fix there says which symptom it is for."}{" "}
          For a bug report press "Zip logs for a report" and attach
          the zip.
        </p>
      </Section>

      <Section
        title="Your settings in one file"
        description={
          city
            ? "Export saves the launcher's settings, options.ini and controls.ini in a zip; the game keeps its F10 settings in its data folder. Import puts such a zip back, on this PC or another (no saves, no game folder). A copy of the settings before an import is kept in the package folder."
            : "Export saves every setting in a zip: the launcher's, options.ini, your keys and the game's settings (F10). Import puts such a zip back, on this PC or another (no saves, no game folder). A copy of the settings before an import is kept in the package folder."
        }
      >
        <div className="button-row">
          <button type="button" className="secondary-button" onClick={actions.exportSettings}>
            <Download size={14} aria-hidden="true" /> Export settings...
          </button>
          <button type="button" className="secondary-button" disabled={locked} onClick={actions.importSettings}>
            <Upload size={14} aria-hidden="true" /> Import settings...
          </button>
        </div>
      </Section>

      <Section title="Logs">
        <div className="button-row">
          <button type="button" className="secondary-button" onClick={actions.openLogs}>
            <FolderOpen size={14} aria-hidden="true" /> Open logs folder
          </button>
          <button type="button" className="secondary-button" onClick={actions.zipLogs}>
            <FileArchive size={14} aria-hidden="true" /> Zip logs for a report
          </button>
        </div>
        <p className="body-text muted">Puts the logs and settings in one zip (your Windows user name taken out) to attach to an issue.</p>
      </Section>
    </div>
  );
}

import { Download, ExternalLink, RefreshCw, RotateCcw, Undo2 } from "lucide-react";
import { useState } from "react";
import { BUILDS, type Release, type UpdateKind, type UpdateProgress, type View } from "../lib/api";
import { Section, Toggle } from "./Controls";
import { Dialog } from "./Dialog";

export type UpdateResult = { kind: UpdateKind; text: string; error?: boolean };

export type UpdateActions = {
  install: (kind: UpdateKind) => void;
  whatsNew: (url: string) => void;
  restart: () => void;
  check: () => void;
  rollBack: () => void;
};

export type UpdateState = {
  view: View;
  /** Game, build, clear or update running. */
  locked: boolean;
  installing: UpdateKind | null;
  progress: UpdateProgress | null;
  /** The last result of each kind, the launcher's first. */
  results: UpdateResult[];
  actions: UpdateActions;
};

const mb = (bytes: number) => (bytes / (1024 * 1024)).toFixed(1);

export function progressText(p: UpdateProgress | null) {
  if (!p || p.phase === "downloading") return p ? `Downloading ${p.file}: ${mb(p.done)} of ${mb(p.total)} MB` : "Starting the download";
  return p.phase === "verifying" ? "Checking the download's size and SHA-256" : "Installing";
}

export function Progress({ progress }: { progress: UpdateProgress | null }) {
  const share = progress?.phase === "downloading" && progress.total > 0 ? Math.min(1, progress.done / progress.total) : progress ? 1 : 0;
  return (
    <div className="build-progress">
      <div className="build-bar" role="progressbar" aria-label="Update" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(share * 100)}>
        <span style={{ width: `${share * 100}%` }} />
      </div>
      <p className="build-count">{progressText(progress)}</p>
    </div>
  );
}

function WhatsNew({ release, actions }: { release: Release; actions: UpdateActions }) {
  return (
    <button type="button" className="link-button" onClick={() => actions.whatsNew(release.pageUrl)}>
      What's new <ExternalLink size={12} aria-hidden="true" />
    </button>
  );
}

/** The runtime release to offer: the newest one when it is not the installed one. */
export function runtimeOffer(view: View) {
  const r = view.latestRuntime;
  return r && r.tag !== view.installedRelease ? r : null;
}

function Offer({ kind, release, title, blocked, state }: { kind: UpdateKind; release: Release; title: string; blocked: string; state: UpdateState }) {
  const { locked, installing, progress, actions } = state;
  const mine = installing === kind;
  return (
    <div className="update-offer">
      <div className="update-text">
        <strong>{title}</strong>
        {blocked && <span className="muted">{blocked}</span>}
        {mine && <Progress progress={progress?.kind === kind ? progress : null} />}
      </div>
      <div className="button-row">
        <WhatsNew release={release} actions={actions} />
        <button type="button" className="primary-button" disabled={!!blocked || locked || installing !== null} onClick={() => actions.install(kind)}>
          <Download size={14} aria-hidden="true" /> {mine ? "Updating" : "Update"}
        </button>
      </div>
    </div>
  );
}

function launcherBlocked(view: View) {
  if (!view.latestLauncher?.hasDigest) return "GitHub gives no SHA-256 for this release's zip, so it is not installed from here.";
  if (!view.selfUpdate) return "This run cannot replace its own exe (it is not the package's bin\\larp-launcher.exe): get it from the releases page.";
  return "";
}

function runtimeBlocked(release: Release) {
  return release.hasDigest ? "" : "GitHub gives no SHA-256 for this release's zip, so it is not installed from here.";
}

/** The compact offers on Home: the launcher's first, then the runtime's. */
export function UpdateBanner(state: UpdateState) {
  const { view, actions } = state;
  const results = state.results.filter((r) => r.error || r.kind !== "launcher" || !view.launcherUpdated);
  const runtime = runtimeOffer(view);
  const launcher = view.launcherUpdated ? null : view.latestLauncher;
  if (!runtime && !launcher && !view.launcherUpdated && results.length === 0) return null;
  return (
    <div className="update-banner">
      {view.launcherUpdated && (
        <div className="inline-notice" role="status">
          <strong>Launcher updated to {view.launcherUpdated}. Restart to use it.</strong>
          <button type="button" className="primary-button" disabled={state.locked} onClick={actions.restart}>
            <RotateCcw size={14} aria-hidden="true" /> Restart now
          </button>
        </div>
      )}
      {launcher && (
        <div className="inline-notice">
          <Offer kind="launcher" release={launcher} title={`Launcher update available: ${launcher.version}`} blocked={launcherBlocked(view)} state={state} />
        </div>
      )}
      {runtime && (
        <div className="inline-notice">
          <Offer
            kind="runtime"
            release={runtime}
            title={view.installedRelease ? `Update available: ${runtime.tag}` : `Latest release: ${runtime.tag}`}
            blocked={runtimeBlocked(runtime)}
            state={state}
          />
        </div>
      )}
      {results.map((r) => (
        <p key={r.kind} className={`inline-notice ${r.error ? "error" : ""}`} role={r.error ? "alert" : "status"}>
          {r.text}
        </p>
      ))}
    </div>
  );
}

/** The Updates section of About. */
export function UpdatesSection({
  state,
  checking,
  checkError,
  updateCheck,
  setUpdateCheck,
}: {
  state: UpdateState;
  checking: boolean;
  checkError: string;
  updateCheck: boolean;
  setUpdateCheck: (on: boolean) => void;
}) {
  const { view, locked, installing, actions } = state;
  const [confirming, setConfirming] = useState(false);
  const latest = view.latestRuntime;
  const runtime = runtimeOffer(view);
  const launcher = view.launcherUpdated ? null : view.latestLauncher;
  const back = view.rollback;
  const label = view.buildId ? BUILDS[view.buildId].label : null;
  const description = label
    ? `The launcher can install new ${label} releases from that project's GitHub releases, and new launcher releases from github.com/shelbykb2/larp-rx6800. It never installs anything without you pressing Update.`
    : "This folder's build is not recognised, so the launcher offers only its own updates (from github.com/shelbykb2/larp-rx6800). It never installs anything without you pressing Update.";
  return (
    <Section title="Updates" description={description}>
      <ul className="credit-list">
        <li>
          <span>Launcher</span>
          <span>
            {view.appVersion}
            {view.launcherUpdated ? `, ${view.launcherUpdated} waiting for a restart` : launcher ? `, ${launcher.version} available` : view.checked ? ", the newest" : ""}
          </span>
        </li>
        {label && (
          <>
            <li>
              <span>Installed {label} release</span>
              <span>{view.installedRelease ?? "unknown (not installed by the launcher)"}</span>
            </li>
            <li>
              <span>Latest {label} release</span>
              <span>{latest ? latest.tag : view.checked ? "none found" : "not looked for yet"}</span>
            </li>
          </>
        )}
      </ul>
      <div className="button-row">
        <button type="button" className="secondary-button" disabled={checking || installing !== null} onClick={actions.check}>
          <RefreshCw size={14} aria-hidden="true" /> {checking ? "Checking" : "Check for updates"}
        </button>
        {back && (
          <button type="button" className="secondary-button" disabled={locked || installing !== null} onClick={() => setConfirming(true)}>
            <Undo2 size={14} aria-hidden="true" /> Roll back
          </button>
        )}
        {view.checked && !runtime && !launcher && !checkError && <span className="muted">Everything is up to date.</span>}
      </div>
      {checkError && (
        <p className="inline-notice error" role="alert">
          {checkError}
        </p>
      )}
      <UpdateBanner {...state} />
      <Toggle
        label="Look for a new release when the launcher starts"
        hint="One request to api.github.com at start (two in a larp-amd or LarpCity folder), with nothing but a generic user agent."
        checked={updateCheck}
        onChange={setUpdateCheck}
      />
      {!view.selfUpdate && (
        <p className="body-text muted">This run cannot replace its own exe, so a new launcher is put in by hand from the releases page.</p>
      )}
      {confirming && back && (
        <Dialog title="Roll back" onClose={() => setConfirming(false)}>
          <div className="dialog-body">
            <p>
              Put back the files that were there before {back.from}
              {back.to ? ` (${back.to})` : ""}?
            </p>
            <p className="muted">
              {view.buildId === "rx6800"
                ? "bin\\larp.exe, larp.pdb and bin\\shader-replace come back from the backup the update made."
                : "bin\\larp.exe, larp.pdb, bin\\launch.ps1 and bin\\shader-replace come back from the backup the update made; the update's other files stay."}{" "}
              The first start after it rebuilds shaders.
            </p>
            <div className="button-row">
              <button
                type="button"
                className="primary-button"
                onClick={() => {
                  setConfirming(false);
                  actions.rollBack();
                }}
              >
                Roll back
              </button>
              <button type="button" className="secondary-button" onClick={() => setConfirming(false)}>
                Cancel
              </button>
            </div>
          </div>
        </Dialog>
      )}
    </Section>
  );
}

import { Home, RotateCcw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Choice, Section } from "../components/Controls";
import { Dialog } from "../components/Dialog";
import { api, CacheSize, Cleared } from "../lib/api";
import { enabled, gameOwnsGraphics, resetProblems } from "../lib/choices";
import type { SettingsProps } from "./props";

const UNITS = ["bytes", "KB", "MB", "GB", "TB"];

function sizeText(bytes: number) {
  let n = bytes;
  let unit = 0;
  while (n >= 1024 && unit < UNITS.length - 1) {
    n /= 1024;
    unit++;
  }
  return unit === 0 ? `${n} bytes` : `${n.toFixed(n < 10 ? 1 : 0)} ${UNITS[unit]}`;
}

function ShaderCache({ locked, goHome, canBuild }: { locked: boolean; goHome: () => void; canBuild: boolean }) {
  const [size, setSize] = useState<CacheSize | null>(null);
  const [sizeError, setSizeError] = useState("");
  const [confirming, setConfirming] = useState(false);
  const [clearing, setClearing] = useState(false);
  const [cleared, setCleared] = useState<Cleared | null>(null);
  const [error, setError] = useState("");

  const measure = useCallback(() => {
    setSizeError("");
    api
      .cacheSize()
      .then(setSize)
      .catch((e) => setSizeError(String(e)));
  }, []);

  useEffect(measure, [measure]);

  const clear = async () => {
    setConfirming(false);
    setClearing(true);
    setError("");
    setCleared(null);
    try {
      setCleared(await api.clearCache());
    } catch (e) {
      setError(String(e));
    } finally {
      setClearing(false);
      measure();
    }
  };

  const files = size?.files ?? 0;
  return (
    <Section
      title="Shader cache"
      description="Translations of the game's shaders from earlier builds pile up in cache\shaders and the blobs folders in cache\pipelines, and nothing removes them. Clearing is safe: the lists of what you played stay, and the next start makes the translations again."
    >
      <p className="card-line" role="status">
        {sizeError
          ? `Could not measure the cache: ${sizeError}`
          : clearing
            ? "Clearing the cache"
            : size
              ? files === 0
                ? "The cache is empty."
                : `${sizeText(size.bytes)} in ${files.toLocaleString()} files`
              : "Measuring the cache"}
      </p>
      <div className="button-row">
        <button type="button" className="secondary-button" disabled={locked || clearing || !size || files === 0} onClick={() => setConfirming(true)}>
          <Trash2 size={14} aria-hidden="true" /> Clear shader cache...
        </button>
        {locked && <span className="muted">Not while the game or a shader build is running.</span>}
      </div>
      {error && (
        <p className="inline-notice error" role="alert">
          {error}
        </p>
      )}
      {cleared && (
        <div className="inline-notice" role="status">
          <span>
            Freed {sizeText(cleared.freedBytes)} ({cleared.files.toLocaleString()} files).
            {cleared.failed > 0 && ` ${cleared.failed.toLocaleString()} files were in use and stay.`}
            {canBuild ? " Press Build shaders on the Home tab to redo the work now instead of at the next start." : " The next start makes them again."}
          </span>
          {canBuild && (
            <button type="button" className="secondary-button" onClick={goHome}>
              <Home size={14} aria-hidden="true" /> Home
            </button>
          )}
        </div>
      )}
      {confirming && size && (
        <Dialog title="Clear shader cache" onClose={() => setConfirming(false)}>
          <div className="dialog-body">
            <p>
              Delete {files.toLocaleString()} files ({sizeText(size.bytes)}) in cache\shaders and the blobs folders of cache\pipelines?
            </p>
            <p className="muted">
              The lists of what you played stay, so {canBuild ? "Build shaders (or the next start)" : "the next start"} can make everything again. That takes as long
              as a first start.
            </p>
            <div className="button-row">
              <button type="button" className="primary-button" onClick={() => void clear()}>
                Clear the cache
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

export function Problems({ view, choices, settings: s, set, change, locked, goHome }: SettingsProps & { goHome: () => void }) {
  const on = enabled(choices);
  const canBuild = view.buildId === "rx6800";
  if (gameOwnsGraphics(view))
    return (
      <div className="page">
        <p className="page-intro strong">
          LarpCity's launch script takes no fixes from options.ini besides the frame rate and the stream budget (Home tab). For a problem, see "Reporting a
          problem" in its README.txt. The shader cache can be cleared here.
        </p>
        <ShaderCache locked={locked} goHome={goHome} canBuild={false} />
      </div>
    );
  return (
    <div className="page">
      <fieldset className="lock" disabled={locked}>
        <p className="page-intro strong">
          Only for when something goes wrong. Each setting names the symptom it is for. Change one at a time, play a few minutes, and set it back if it does
          not help. The defaults are right for most PCs.
        </p>
        <Section title="Common fixes">
          <Choice setting={s.wait} value={choices.wait} onChange={(v) => set("wait", v)} />
          <Choice setting={s.hold} value={choices.hold} onChange={(v) => set("hold", v)} />
          <Choice setting={s.cores} value={choices.cores} onChange={(v) => set("cores", v)} />
          <Choice setting={s.proxy} value={choices.proxy} onChange={(v) => set("proxy", v)} disabled={!on.proxy} />
          <Choice setting={s.hud} value={choices.hud} onChange={(v) => set("hud", v)} />
          <Choice setting={s.taa} value={choices.taa} onChange={(v) => set("taa", v)} />
          <Choice setting={s.debug} value={choices.debug} onChange={(v) => set("debug", v)} />
        </Section>
        <Section title="Expert" description="Change only when asked to in an issue.">
          <Choice setting={s.heap} value={choices.heap} onChange={(v) => set("heap", v)} />
          <Choice setting={s.fsrVersion} value={choices.fsrVersion} onChange={(v) => set("fsrVersion", v)} disabled={!on.fsrVersion} />
          <Choice setting={s.threads} value={choices.threads} onChange={(v) => set("threads", v)} />
          <Choice setting={s.waves} value={choices.waves} onChange={(v) => set("waves", v)} />
        </Section>
        <button type="button" className="secondary-button" onClick={() => change(resetProblems(choices))}>
          <RotateCcw size={14} /> Set every fix back to its default
        </button>
      </fieldset>
      <ShaderCache locked={locked} goHome={goHome} canBuild={canBuild} />
    </div>
  );
}

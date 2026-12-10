import { openUrl } from "@tauri-apps/plugin-opener";
import { Download, ExternalLink, RefreshCw, Repeat } from "lucide-react";
import { useCallback, useEffect, useId, useState } from "react";
import { Section } from "../components/Controls";
import { Dialog } from "../components/Dialog";
import { Progress } from "../components/Updates";
import { api, BUILDS, isProjectPage, type BuildEntry, type BuildId, type BuildsView, type UpdateProgress, type View } from "../lib/api";

const mb = (bytes: number) => Math.round(bytes / (1024 * 1024)).toLocaleString();

function open(url: string) {
  if (isProjectPage(url)) void openUrl(url);
}

function PageLink({ url, children }: { url: string; children: React.ReactNode }) {
  return (
    <button type="button" className="link-button" onClick={() => open(url)}>
      {children} <ExternalLink size={12} aria-hidden="true" />
    </button>
  );
}

function releaseLine(b: BuildEntry, loading: boolean) {
  if (b.error) return <span className="warn-text">Could not look: {b.error}</span>;
  if (!b.latest) return <span>{loading ? "Looking" : "None found"}</span>;
  return (
    <span>
      <PageLink url={b.latest.pageUrl}>{b.latest.tag}</PageLink>
      {b.base && (
        <>
          {" "}
          laid over larp-amd <PageLink url={b.base.pageUrl}>{b.base.tag}</PageLink>
        </>
      )}
    </span>
  );
}

function installBlocked(b: BuildEntry) {
  if (!b.latest) return "No release to install.";
  if (!b.latest.hasDigest || (b.base && !b.base.hasDigest)) return "GitHub gives no SHA-256 for a zip of this release, so it is not installed from here.";
  if (!b.target) return "No folder to install into next to this one.";
  return "";
}

export function Builds({
  view,
  locked,
  progress,
  installing,
  setInstalling,
  refresh,
}: {
  view: View;
  /** Game, build, clear or update running. */
  locked: boolean;
  progress: UpdateProgress | null;
  installing: BuildId | null;
  setInstalling: (id: BuildId | null) => void;
  /** Reads the package folder again after an install. */
  refresh: () => void;
}) {
  const [data, setData] = useState<BuildsView | null>(null);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState("");
  const [confirm, setConfirm] = useState<BuildEntry | null>(null);
  const [copyData, setCopyData] = useState(false);
  const [switchTo, setSwitchTo] = useState<BuildEntry | null>(null);
  const [result, setResult] = useState<{ id: BuildId; text: string; error?: boolean } | null>(null);
  const copyId = useId();

  const load = useCallback((again: boolean) => {
    setLoading(true);
    setLoadError("");
    api
      .builds(again)
      .then(setData)
      .catch((e) => setLoadError(String(e)))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => load(false), [load]);

  const install = async (b: BuildEntry, withData: boolean) => {
    setConfirm(null);
    setResult(null);
    setInstalling(b.id);
    try {
      setResult({ id: b.id, text: await api.installBuild(b.id, withData) });
    } catch (e) {
      setResult({ id: b.id, text: String(e), error: true });
    } finally {
      setInstalling(null);
      load(false);
      refresh();
    }
  };

  const doSwitch = async (b: BuildEntry) => {
    setSwitchTo(null);
    setResult(null);
    try {
      await api.switchBuild(b.id);
    } catch (e) {
      setResult({ id: b.id, text: String(e), error: true });
    }
  };

  const busy = locked || installing !== null;
  return (
    <div className="page">
      <p className="page-intro">
        Three separate projects by different people, each a build of larp for different graphics cards. This launcher belongs to larp-rx6800 and is not
        affiliated with or endorsed by larp-amd or LarpCity: their builds are downloaded unmodified from their own GitHub release pages and checked against the
        SHA-256 GitHub gives for each zip. Each build goes into a folder of its own next to this one, with its own shader cache; the game's folder and the
        console choice come along.
      </p>
      <div className="button-row">
        <button type="button" className="secondary-button" disabled={loading} onClick={() => load(true)}>
          <RefreshCw size={14} aria-hidden="true" /> {loading ? "Looking" : "Look again"}
        </button>
        {data?.suggested && <span className="muted">Suggested for {view.card?.name ?? "this card"}: {BUILDS[data.suggested].label}.</span>}
      </div>
      {loadError && (
        <p className="inline-notice error" role="alert">
          {loadError}
        </p>
      )}
      {(data?.entries ?? []).map((b) => {
        const blocked = installBlocked(b);
        const mine = installing === b.id;
        return (
          <Section key={b.id} title={b.label} description={BUILDS[b.id].about}>
            <div className="build-tags">
              {data?.suggested === b.id && <span className="build-tag accent">Suggested for your card</span>}
              {b.current && <span className="build-tag">This folder</span>}
            </div>
            <ul className="credit-list">
              <li>
                <span>Project</span>
                <PageLink url={b.projectUrl}>{b.projectUrl.replace("https://", "")}</PageLink>
              </li>
              <li>
                <span>Latest release</span>
                {releaseLine(b, loading)}
              </li>
              <li>
                <span>Installed</span>
                <span>{b.current ? "Yes: this folder" : b.installedAt ? <code>{b.installedAt}</code> : "No"}</span>
              </li>
            </ul>
            {mine && <Progress progress={progress?.kind === "build" ? progress : null} />}
            {result?.id === b.id && (
              <p className={`inline-notice ${result.error ? "error" : ""}`} role={result.error ? "alert" : "status"}>
                {result.text}
              </p>
            )}
            <div className="button-row">
              {!b.installedAt && (
                <button type="button" className="primary-button" disabled={busy || !!blocked} onClick={() => {
                    setCopyData(false);
                    setConfirm(b);
                  }}>
                  <Download size={14} aria-hidden="true" /> {mine ? "Installing" : "Install..."}
                </button>
              )}
              {b.installedAt && !b.current && (
                <button type="button" className="primary-button" disabled={busy} onClick={() => setSwitchTo(b)}>
                  <Repeat size={14} aria-hidden="true" /> Switch...
                </button>
              )}
              {!b.installedAt && blocked && b.latest && <span className="muted">{blocked}</span>}
            </div>
          </Section>
        );
      })}

      {confirm && (
        <Dialog title={`Install ${confirm.label}`} onClose={() => setConfirm(null)}>
          <div className="dialog-body">
            <p>
              Install {confirm.label} {confirm.latest?.tag} into a new folder:
              <br />
              <code>{confirm.target}</code>
            </p>
            <p className="muted">
              Downloads {mb(confirm.downloadSize ?? 0)} MB from {confirm.projectUrl.replace("https://", "")}/releases
              {confirm.base ? ` and github.com/iceboerg00/larp-amd/releases (larp-amd ${confirm.base.tag}, which it is laid over)` : ""}, checks each zip
              against GitHub's SHA-256 and unpacks it unmodified. The game's folder and the console choice are copied over and this launcher is put in its bin
              folder. The shader cache is not copied: the first start there builds its own.
            </p>
            <div className="check-row">
              <input id={copyId} type="checkbox" checked={copyData} onChange={(e) => setCopyData(e.target.checked)} />
              <label htmlFor={copyId}>
                Copy my saves and in-game settings (data folder)
                <span className="muted">
                  {" "}
                  A copy: saves made afterwards in one build do not appear in the other. Left out, the new build starts with no saves.
                </span>
              </label>
            </div>
            <div className="button-row">
              <button type="button" className="primary-button" onClick={() => void install(confirm, copyData)}>
                Install
              </button>
              <button type="button" className="secondary-button" onClick={() => setConfirm(null)}>
                Cancel
              </button>
            </div>
          </div>
        </Dialog>
      )}

      {switchTo && (
        <Dialog title={`Switch to ${switchTo.label}`} onClose={() => setSwitchTo(null)}>
          <div className="dialog-body">
            <p>
              Close this launcher and open the one in:
              <br />
              <code>{switchTo.installedAt}</code>
            </p>
            <p className="muted">That folder keeps its own settings, shader cache and saves. Switch back from its Builds tab.</p>
            <div className="button-row">
              <button type="button" className="primary-button" onClick={() => void doSwitch(switchTo)}>
                Switch
              </button>
              <button type="button" className="secondary-button" onClick={() => setSwitchTo(null)}>
                Cancel
              </button>
            </div>
          </div>
        </Dialog>
      )}
    </div>
  );
}

import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink } from "lucide-react";
import { Section } from "../components/Controls";
import { UpdatesSection, type UpdateState } from "../components/Updates";
import { Wordmark } from "../components/Wordmark";
import { BUILDS, type View } from "../lib/api";
import { LARP, LARP_AMD, LEILA, THIS_FORK } from "../lib/links";

function Link({ href, children }: { href: string; children: React.ReactNode }) {
  return (
    <button type="button" className="link-button" onClick={() => void openUrl(href)}>
      {children} <ExternalLink size={12} aria-hidden="true" />
    </button>
  );
}

export function About({
  view,
  updates,
  checking,
  checkError,
  updateCheck,
  setUpdateCheck,
}: {
  view: View;
  updates: UpdateState;
  checking: boolean;
  checkError: string;
  updateCheck: boolean;
  setUpdateCheck: (on: boolean) => void;
}) {
  return (
    <div className="page">
      <div className="about-head">
        <Wordmark size={30} />
        <div>
          <strong>larp-rx6800 launcher</strong>
          <span>
            Launcher {view.appVersion || "unknown"} / {view.buildId ? `${BUILDS[view.buildId].label} folder` : "build not recognised"}
            {view.build ? ` / ${view.build}` : ""}
          </span>
        </div>
      </div>
      <Section title="What this is">
        <p className="body-text">
          larp runs an Xbox Series title on Windows. This launcher comes with larp-rx6800, a personal fork of larp-amd tuned on one Radeon RX 6800, and can also
          install and start larp-amd and LarpCity: three separate projects by different people (Builds tab). It sets the folder's options, the game's settings
          and your keys where that build takes them from the launcher, and starts the game as a Series X or Series S.
        </p>
        {!view.buildId && (
          <p className="body-text muted">
            The build in this folder is not recognised (no bin\launcher-build.txt, and its files match none of the three). The launcher treats it like larp-amd and
            offers no update for it.
          </p>
        )}
      </Section>
      <UpdatesSection state={updates} checking={checking} checkError={checkError} updateCheck={updateCheck} setUpdateCheck={setUpdateCheck} />
      <Section title="Credits">
        <ul className="credit-list">
          <li>
            <span>larp and the LarpCity builds, by the LarpCity project (GPL-3.0)</span>
            <Link href={LARP}>github.com/larpcity/larp</Link>
          </li>
          <li>
            <span>larp-amd, by iceboerg00 (GPL-3.0)</span>
            <Link href={LARP_AMD}>github.com/iceboerg00/larp-amd</Link>
          </li>
          <li>
            <span>larp-rx6800 and this launcher, a fork of larp-amd (GPL-3.0)</span>
            <Link href={THIS_FORK}>github.com/shelbykb2/larp-rx6800</Link>
          </li>
          <li>
            <span>The launcher window is based on the Leila launcher by tshado (GPLv3)</span>
            <Link href={LEILA}>github.com/tshadofr/Leila</Link>
          </li>
        </ul>
      </Section>
      <Section title="License">
        <p className="body-text">GPL-3.0-or-later.</p>
        <p className="body-text muted">
          Not affiliated with or endorsed by AMD, Microsoft, Rockstar Games or Take-Two. Not affiliated with or endorsed by NVIDIA, LarpCity or larp-amd either:
          their builds are downloaded unmodified from their own GitHub release pages. The game is not included: use your own copy.
        </p>
      </Section>
    </div>
  );
}

import { RotateCcw } from "lucide-react";
import { Choice, Section } from "../components/Controls";
import { enabled, resetProblems } from "../lib/choices";
import type { SettingsProps } from "./props";

export function Problems({ choices, settings: s, set, change, locked }: SettingsProps) {
  const on = enabled(choices);
  return (
    <fieldset className="page lock" disabled={locked}>
      <p className="page-intro strong">
        Only for when something goes wrong. Each setting names the symptom it is for. Change one at a time, play a few minutes, and set it back if it does not
        help. The defaults are right for most PCs.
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
  );
}

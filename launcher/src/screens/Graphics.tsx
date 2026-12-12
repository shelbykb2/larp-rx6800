import { Choice, Section } from "../components/Controls";
import { enabled, F10_NOTE, gameOwnsGraphics, setsPresentSize } from "../lib/choices";
import type { SettingsProps } from "./props";

export function Graphics({ view, choices, settings: s, set, locked, note }: SettingsProps & { note: string }) {
  const on = enabled(choices);
  if (gameOwnsGraphics(view))
    return (
      <div className="page">
        <p className="page-intro">{F10_NOTE} The frame rate and the stream budget are on the Home tab.</p>
      </div>
    );
  return (
    <fieldset className="page lock" disabled={locked}>
      <p className="page-intro">The same settings as F10 in the game: a change in either shows in the other.</p>
      <Section title="Screen">
        <Choice setting={s.resolution} value={choices.resolution} onChange={(v) => set("resolution", v)} />
        {setsPresentSize(view) && <Choice setting={s.present} value={choices.present} onChange={(v) => set("present", v)} />}
        <Choice setting={s.display} value={choices.display} onChange={(v) => set("display", v)} />
        <Choice setting={s.rate} value={choices.rate} onChange={(v) => set("rate", v)} />
      </Section>
      <Section title="Upscaling and frame generation">
        <Choice setting={s.upscaler} value={choices.upscaler} onChange={(v) => set("upscaler", v)} />
        <Choice setting={s.mode} value={choices.mode} onChange={(v) => set("mode", v)} disabled={!on.mode} />
        <Choice setting={s.sharpening} value={choices.sharpening} onChange={(v) => set("sharpening", v)} disabled={!on.sharpening} />
        <Choice setting={s.framegen} value={choices.framegen} onChange={(v) => set("framegen", v)} />
        <Choice setting={s.lowLatency} value={choices.lowLatency} onChange={(v) => set("lowLatency", v)} />
        {note && (
          <p className="row-note" role="status">
            {note}
          </p>
        )}
      </Section>
      <Section title="Detail">
        <Choice setting={s.texture} value={choices.texture} onChange={(v) => set("texture", v)} />
        <Choice setting={s.blur} value={choices.blur} onChange={(v) => set("blur", v)} />
      </Section>
    </fieldset>
  );
}

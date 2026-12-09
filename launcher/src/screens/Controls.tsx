import { useId } from "react";
import { Choice, Section, Toggle } from "../components/Controls";
import { BINDINGS_ONLY, enabled, keyErrors, KEYS, KEYS_NOTE, KEYS_OFF_NOTE } from "../lib/choices";
import type { SettingsProps } from "./props";

export function Controls({ choices, settings: s, set, change, locked, bindingError }: SettingsProps & { bindingError: string }) {
  const on = enabled(choices).keys;
  const errors = keyErrors(choices);
  const base = useId();
  return (
    <fieldset className="page lock" disabled={locked}>
      <Section title="Input">
        <Choice setting={s.mouse} value={choices.mouse} onChange={(v) => set("mouse", v)} />
        <Choice setting={s.prompts} value={choices.prompts} onChange={(v) => set("prompts", v)} />
        <Choice setting={s.firstPerson} value={choices.firstPerson} onChange={(v) => set("firstPerson", v)} />
      </Section>
      <Section title="Keys" description={<span className={on ? "" : "warn-text"}>{on ? KEYS_NOTE : KEYS_OFF_NOTE}</span>}>
        {bindingError && (
          <p className="inline-notice error" role="alert">
            {bindingError}
          </p>
        )}
        <div className="key-grid">
          {KEYS.map(({ id, label }) => {
            const input = `${base}-${id}`;
            const error = errors[id];
            return (
              <div key={id} className="key-row">
                <label htmlFor={input}>{label}</label>
                <div>
                  <input
                    id={input}
                    className="text-input"
                    spellCheck={false}
                    autoComplete="off"
                    value={choices.keys[id] ?? ""}
                    disabled={!on}
                    aria-invalid={Boolean(error)}
                    aria-describedby={error ? `${input}-error` : undefined}
                    onChange={(e) => change({ ...choices, keys: { ...choices.keys, [id]: e.target.value } })}
                  />
                  {error && (
                    <small id={`${input}-error`} className="key-error">
                      {error}
                    </small>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        <Toggle
          label={BINDINGS_ONLY.label}
          hint={BINDINGS_ONLY.hint}
          checked={choices.bindingsOnly}
          disabled={!on}
          onChange={(v) => change({ ...choices, bindingsOnly: v })}
        />
      </Section>
    </fieldset>
  );
}

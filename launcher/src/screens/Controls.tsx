import { useEffect, useId, useState } from "react";
import { Choice, Section, Toggle } from "../components/Controls";
import { BINDINGS_ONLY, enabled, F10_NOTE, gameOwnsGraphics, keyErrors, keyOfButton, keyOfCode, KEYS, KEYS_NOTE, KEYS_OFF_NOTE } from "../lib/choices";
import type { SettingsProps } from "./props";

export function Controls({ view, choices, settings: s, set, change, locked, bindingError }: SettingsProps & { bindingError: string }) {
  const on = enabled(choices).keys;
  const errors = keyErrors(choices);
  const base = useId();
  const [recording, setRecording] = useState<string | null>(null);
  useEffect(() => {
    if (!recording) return;
    const take = (key: string | undefined) => {
      setRecording(null);
      if (key) change({ ...choices, keys: { ...choices.keys, [recording]: key } });
    };
    const stop = (e: Event) => {
      e.preventDefault();
      e.stopPropagation();
    };
    const onKey = (e: KeyboardEvent) => {
      stop(e);
      take(keyOfCode(e.code));
    };
    const onButton = (e: MouseEvent) => {
      stop(e);
      take(keyOfButton(e.button));
    };
    // The click that ends a recording would otherwise press whatever is under the pointer.
    const swallow = (e: Event) => {
      stop(e);
      window.removeEventListener("click", swallow, true);
      window.removeEventListener("auxclick", swallow, true);
    };
    const timeout = window.setTimeout(() => setRecording(null), 8000);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("mousedown", onButton, true);
    window.addEventListener("contextmenu", stop, true);
    window.addEventListener("click", swallow, true);
    window.addEventListener("auxclick", swallow, true);
    return () => {
      window.clearTimeout(timeout);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("mousedown", onButton, true);
      window.setTimeout(() => {
        window.removeEventListener("contextmenu", stop, true);
        window.removeEventListener("click", swallow, true);
        window.removeEventListener("auxclick", swallow, true);
      }, 300);
    };
  }, [recording, choices, change]);
  if (gameOwnsGraphics(view))
    return (
      <div className="page">
        <p className="page-intro">
          {F10_NOTE} Its own keys file is controls.ini in the package folder: controls.example.ini there shows how to write one.
        </p>
      </div>
    );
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
                  <div className="key-field">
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
                  <button
                    type="button"
                    className={recording === id ? "secondary-button key-record recording" : "secondary-button key-record"}
                    disabled={!on}
                    aria-label={`Record a key for ${label}`}
                    onClick={() => setRecording(id)}
                  >
                    {recording === id ? "Press…" : "Record"}
                  </button>
                  </div>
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

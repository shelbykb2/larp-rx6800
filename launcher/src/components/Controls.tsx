import { ReactNode, useId } from "react";
import type { Setting } from "../lib/choices";

export function Section({ title, description, children }: { title: string; description?: ReactNode; children: ReactNode }) {
  const id = useId();
  return (
    <section className="settings-card" aria-labelledby={id}>
      <h3 id={id} className="section-label">
        {title}
      </h3>
      {description && <p className="card-description">{description}</p>}
      {children}
    </section>
  );
}

const SEGMENT_MAX = 3;
const SEGMENT_LABEL_MAX = 24;

/** A setting row: its name and what it does on the left, the choices on the right. */
export function Choice({ setting, value, onChange, disabled }: { setting: Setting; value: string; onChange: (v: string) => void; disabled?: boolean }) {
  const id = useId();
  const short = setting.choices.length <= SEGMENT_MAX && setting.choices.every((c) => c.label.length <= SEGMENT_LABEL_MAX);
  return (
    <div className={`setting-row ${disabled ? "is-off" : ""}`}>
      <div className="setting-text">
        <label id={`${id}-label`} htmlFor={short ? undefined : id}>
          {setting.label}
        </label>
        <p id={`${id}-hint`}>{setting.hint}</p>
      </div>
      {short ? (
        <div className="segment-control" role="group" aria-labelledby={`${id}-label`} aria-describedby={`${id}-hint`}>
          {setting.choices.map((c) => (
            <button key={c.value} type="button" aria-pressed={c.value === value} disabled={disabled} onClick={() => onChange(c.value)}>
              {c.label}
            </button>
          ))}
        </div>
      ) : (
        <select id={id} className="select" value={value} disabled={disabled} aria-describedby={`${id}-hint`} onChange={(e) => onChange(e.target.value)}>
          {setting.choices.map((c) => (
            <option key={c.value} value={c.value}>
              {c.label}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}

export function Toggle({ label, hint, checked, onChange, disabled }: { label: string; hint?: string; checked: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  const id = useId();
  return (
    <div className={`setting-row ${disabled ? "is-off" : ""}`}>
      <div className="setting-text">
        <label id={`${id}-label`} htmlFor={id}>
          {label}
        </label>
        {hint && <p id={`${id}-hint`}>{hint}</p>}
      </div>
      <button
        id={id}
        type="button"
        className="toggle"
        role="switch"
        aria-checked={checked}
        aria-describedby={hint ? `${id}-hint` : undefined}
        disabled={disabled}
        onClick={() => onChange(!checked)}
      >
        <span />
      </button>
    </div>
  );
}

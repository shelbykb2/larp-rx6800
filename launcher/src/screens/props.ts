import type { View } from "../lib/api";
import type { Choices, SelectKey, Settings } from "../lib/choices";

export type SettingsProps = {
  view: View;
  choices: Choices;
  settings: Settings;
  set: (key: SelectKey, value: string) => void;
  change: (next: Choices) => void;
  locked: boolean;
};

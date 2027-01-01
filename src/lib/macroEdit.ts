// Debounced macro persistence. Edits mutate the local macro immediately for a
// responsive UI, then update_macro is sent after a short quiet period.

import { updateMacro } from "../api";
import { activeProfileName, currentMacro, emit, replaceMacro, state } from "../state";
import { deepClone } from "./actions";
import { toast } from "../ui/toast";
import { errorMessage } from "../api";

let saveTimer: number | null = null;
let revision = 0;
let savedRevision = 0;

export function markMacroEdited(topics: string[] = ["macro", "table"], scheduleSave = true): void {
  revision += 1;
  state.dirty = true;
  emit(...topics, "titlebar", "sidebar");
  if (scheduleSave) {
    scheduleMacroSave();
  }
}

export function scheduleMacroSave(delayMs = 250): void {
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
  }
  saveTimer = window.setTimeout(() => {
    saveTimer = null;
    void flushMacroSave();
  }, delayMs);
}

export function cancelScheduledMacroSave(): void {
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
}

export async function flushMacroSave(): Promise<void> {
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  const profileName = activeProfileName();
  const macro = currentMacro();
  if (!profileName || !macro) {
    return;
  }
  if (revision === savedRevision) {
    return;
  }
  const snapshot = deepClone(macro);
  const requestRevision = revision;
  try {
    const updated = await updateMacro(profileName, snapshot);
    savedRevision = requestRevision;
    if (requestRevision === revision && updated.name === macro.name) {
      replaceMacro(updated);
      emit("macro", "table", "actions");
    }
  } catch (error) {
    toast(`Could not save macro: ${errorMessage(error)}`, "error");
  }
}

export function bumpEditRevision(): void {
  revision += 1;
}

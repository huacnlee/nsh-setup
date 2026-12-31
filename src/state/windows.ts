// The windows as the installer last sent them.

import { setColorScheme, signal } from "nsh";
import { Installer, type Form, type ViewNode, type Windows } from "setup-native";
import { applyTheme } from "./theme";

const shown = signal<Form[]>([]);

/** The windows, the last one in front. */
export const forms = () => shown();

/** Whether two values hold the same. */
function isSame(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  const [left, right] = [a as Record<string, unknown>, b as Record<string, unknown>];
  const keys = Object.keys(left);
  return keys.length === Object.keys(right).length && keys.every((key) => isSame(left[key], right[key]));
}

/** Keeps the objects of controls that did not change, so that only the others are drawn again. */
function keepSame(before: Form | undefined, form: Form): Form {
  if (!before) return form;
  const known = new Map(before.nodes.map((node) => [node.id, node]));
  const nodes = form.nodes.map((node): ViewNode => {
    const old = known.get(node.id);
    return old && isSame(old, node) ? old : node;
  });
  return { ...form, nodes };
}

/** Starts to follow the installer. */
export function watchInstaller() {
  let appearance: Windows["appearance"] | null = null;
  Installer.watch((windows) => {
    if (appearance === null) applyTheme();
    if (windows.appearance !== appearance) {
      appearance = windows.appearance;
      setColorScheme(appearance);
    }
    const before = new Map(shown().map((form) => [form.id, form]));
    shown.set(windows.forms.map((form) => keepSame(before.get(form.id), form)));
  });
}

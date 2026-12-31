// The events of keys and the mouse that scripts listen to, with the numbers that Windows has for them.

import type { KeyEvent, Modifiers, MouseButton, MouseEvent, PressEvent } from "nsh";
import { Installer, type ViewNode } from "setup-native";

const KEYS: Record<string, number> = {
  Backspace: 8,
  Tab: 9,
  Shift: 16,
  Control: 17,
  Alt: 18,
  Pause: 19,
  CapsLock: 20,
  " ": 32,
  PageUp: 33,
  PageDown: 34,
  End: 35,
  Home: 36,
  ArrowLeft: 37,
  ArrowUp: 38,
  ArrowRight: 39,
  ArrowDown: 40,
  Insert: 45,
  Delete: 46,
};

/** The number of a key, or null for one that has another number on each keyboard. */
function codeOf(key: string): number | null {
  if (/^[a-z0-9]$/i.test(key)) return key.toUpperCase().charCodeAt(0);
  const number = /^F(\d{1,2})$/.exec(key)?.[1];
  return number ? 111 + Number(number) : (KEYS[key] ?? null);
}

const BUTTONS: Partial<Record<MouseButton, number>> = { left: 0, right: 1, middle: 2 };
const LEFT = 8;
const DOUBLE = 64;

const held = (keys: Modifiers) => (keys.shift ? 1 : 0) + (keys.alt ? 2 : 0) + (keys.control ? 4 : 0);

/** Tells of the keys of a list. The fields for text only tell of letters. */
export function listKeys(node: ViewNode) {
  if (node.kind !== "list" && node.kind !== "checkList") return {};
  const tell = (e: KeyEvent, isDown: boolean) => {
    const code = codeOf(e.key);
    if (code !== null) Installer.key(node.id, isDown, code, held(e.modifiers));
  };
  return {
    onKeyDown:
      node.hearsKeys || node.hearsLetters
        ? (e: KeyEvent) => {
            if (node.hearsKeys) tell(e, true);
            if (node.hearsLetters && e.key.length === 1 && !e.modifiers.control) Installer.letters(node.id, e.key, false);
          }
        : undefined,
    onKeyUp: node.hearsKeys ? (e: KeyEvent) => tell(e, false) : undefined,
  };
}

/** Tells of the letters that are typed into a field, before they change its text. */
export function fieldLetters(node: ViewNode) {
  if (!node.hearsLetters) return undefined;
  return (e: { key: string }) => {
    Installer.letters(node.id, e.key === "Backspace" ? "\b" : e.key === "Enter" ? "\r" : e.key, true);
  };
}

/** Tells of the mouse above a control. The other buttons are only known when they come up, so both come then. */
export function mouse(node: ViewNode, click: ((e: PressEvent) => void) | undefined) {
  if (!node.hearsMouse || !node.enabled) return { onPress: click };
  const tell = (action: "down" | "up" | "move", e: MouseEvent | PressEvent, button: number, bits: number) =>
    Installer.mouse(node.id, action, button, held(e.modifiers) + bits, e.position.x, e.position.y);
  return {
    onPressDown: (e: PressEvent) => tell("down", e, 0, LEFT + (e.clickCount === 2 ? DOUBLE : 0)),
    onPress: click,
    // NSH tells of the click after this, and Windows before it.
    onPressUp: (e: PressEvent) => void setTimeout(() => tell("up", e, 0, 0), 0),
    onMouseUp: (e: MouseEvent) => {
      const button = e.button === null ? undefined : BUTTONS[e.button];
      if (!button) return;
      tell("down", e, button, LEFT << button);
      tell("up", e, button, 0);
    },
    onMouseMove: (e: MouseEvent) => {
      const button = e.pressedButton === null ? undefined : BUTTONS[e.pressedButton];
      tell("move", e, 0, button === undefined ? 0 : LEFT << button);
    },
  };
}

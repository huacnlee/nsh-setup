import { Scrollbar } from "nsh/base";

let isMirrored = false;

/** Puts the scroll bars at the left, where the lines of a language that reads from right to left end. */
export function mirrorScrollBars() {
  if (isMirrored) return;
  isMirrored = true;
  Scrollbar.setTheme({
    mode: "always",
    vertical: { class: "absolute inset-y-0 left-0 w-2 p-0.5", thumbClass: "rounded-full bg-fg-secondary opacity-60" },
  });
}

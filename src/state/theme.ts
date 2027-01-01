// The theme that the author of an installer gives it, over the one of this app.

import { setTheme, type Theme } from "nsh";
import { Installer } from "setup-native";
import own from "../../theme.json";

/** Takes the theme of the installer's author, if there is one. */
export function applyTheme() {
  const text = Installer.theme();
  if (!text) return;
  // The compiler has checked it. But an installer with its own look is better than one without a window.
  const problem = tryTheme(text);
  if (problem) Installer.refuseTheme(problem);
}

/** Puts a theme over that of this app. Returns what is wrong with one that cannot be used, and then nothing changes. */
export function tryTheme(text: string): string | null {
  try {
    setOver(text);
    return null;
  } catch (error) {
    return String(error);
  }
}

function setOver(text: string) {
  const { cssVars } = JSON.parse(text) as Theme;
  const base: Theme["cssVars"] = own.cssVars;
  setTheme({
    cssVars: {
      theme: { ...base.theme, ...cssVars.theme },
      light: { ...base.light, ...cssVars.light },
      dark: { ...base.dark, ...cssVars.dark },
    },
  });
}

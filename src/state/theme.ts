// The theme that the author of an installer gives it, over the one of this app.

import { setTheme, type Theme } from "nsh";
import { Installer } from "setup-native";
import own from "../../theme.json";

/** Takes the theme of the installer's author, if there is one. The compiler has checked it. */
export function applyTheme() {
  const text = Installer.theme();
  if (!text) return;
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

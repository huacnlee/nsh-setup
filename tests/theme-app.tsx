// Tries themes, for theme.test.tsx.

import { mount, Text, View } from "nsh";
import { tryTheme } from "../src/state/theme";

const themes = {
  good: '{"cssVars":{"dark":{"menu-border":"#2a2a2d"}}}',
  // The theme of the app has a popover-border that names menu-border.
  circle: '{"cssVars":{"light":{"menu-border":"var(--popover-border)"}}}',
  broken: '{"cssVars":',
};

mount(() => (
  <View>
    {Object.entries(themes).map(([name, text]) => (
      <Text>{`${name}: ${tryTheme(text) === null ? "taken" : "refused"}`}</Text>
    ))}
  </View>
));

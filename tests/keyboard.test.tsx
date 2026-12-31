// The keys that Windows has for the controls of a window.

import { expect, open, test } from "nsh/test";

test("the wizard can be used with the keyboard alone", async () => {
  const app = await open("../App.tsx", { width: 640, height: 480 });
  await app.waitFor("Welcome to the My Program Setup Wizard\n");
  // Enter presses the default button.
  await app.keyboard.press("Enter");
  await app.waitFor("License Agreement");
  expect(app.enabled("id:NextButton")).toBe(false);
  // Alt and the marked letter press a control.
  await app.keyboard.press("Alt+a");
  await app.waitUntil(() => app.enabled("id:NextButton"));
  await app.keyboard.press("Alt+n");
  await app.waitFor("Select Destination Location");
  // Enter in a field presses the default button too, and once.
  await app.keyboard.press("Enter");
  await app.waitFor("Select Components");
  await app.keyboard.press("Alt+b");
  await app.waitFor("Select Destination Location");
});

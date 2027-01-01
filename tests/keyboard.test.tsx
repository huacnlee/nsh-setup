// The keys that Windows has for the controls of a window.

import { expect, open, test } from "nsh/test";

test("the wizard can be used with the keyboard alone", async () => {
  const app = await open("../App.tsx", { width: 800, height: 600 });
  await app.waitFor("Welcome to the My Program Setup Wizard\n");
  // Enter presses the default button.
  await app.keyboard.press("Enter");
  await app.waitFor("License Agreement");
  expect(app.enabled("id:NextButton")).toBe(false);
  // Alt and the marked letter press a control.
  await app.keyboard.press("Alt+a");
  await app.waitUntil(() => app.enabled("id:NextButton"));
  // The arrow keys go to the other radio button, and check it.
  await app.keyboard.press("ArrowDown");
  await app.waitUntil(() => !app.enabled("id:NextButton"));
  await app.keyboard.press("ArrowUp");
  await app.waitUntil(() => app.enabled("id:NextButton"));
  await app.keyboard.press("Alt+n");
  await app.waitFor("Select Destination Location");
  // Enter in a field presses the default button too, and once.
  await app.keyboard.press("Enter");
  await app.waitFor("Select Components");
  // And one of an item in a list, whose text has no mark.
  for (const page of ["Select Start Menu Folder", "Select Additional Tasks"]) {
    await app.keyboard.press("Alt+n");
    await app.waitFor(page);
  }
  const isChecked = () => app.accessibility("id:TasksList-1")?.checked === "true";
  expect(isChecked()).toBe(false);
  await app.keyboard.press("Alt+d");
  await app.waitUntil(isChecked);
  // Enter is for the default button also where a box has the keyboard.
  await app.keyboard.press("Enter");
  await app.waitFor("Nothing done");
  await app.keyboard.press("Alt+b");
  await app.waitFor("Select Additional Tasks");
  expect(isChecked()).toBe(true);
  for (const page of ["Select Start Menu Folder", "Select Components"]) {
    await app.keyboard.press("Alt+b");
    await app.waitFor(page);
  }
  await app.keyboard.press("Alt+b");
  await app.waitFor("Select Destination Location");
});

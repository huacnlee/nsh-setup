// The sample installer of `setup-native`, from the first page to the last.

import { expect, open, test } from "nsh/test";

test("the wizard goes from page to page", async () => {
  // The headless runner places the folder dialog below the wizard.
  const app = await open("../App.tsx", { width: 800, height: 960 });
  await app.waitFor("Welcome to the My Program Setup Wizard\n");
  await app.press("id:NextButton");

  // Next waits for the license to be accepted.
  await app.waitFor("License Agreement");
  expect(app.enabled("id:NextButton")).toBe(false);
  await app.press("I accept the agreement");
  await app.press("id:NextButton");

  await app.waitFor("Select Destination Location");
  await app.clear("id:DirEdit");
  await app.type("id:DirEdit", "D:\\Apps");
  expect(app.value("id:DirEdit")).toBe("D:\\Apps");
  await app.press("Browse...");
  await app.waitFor("Select a folder in the list below, then click OK.");
  await app.keyboard.press("Escape");
  await app.waitUntil(() => !app.shows("Select a folder in the list below, then click OK."));

  // The new folder gets the keyboard. Enter and Escape go to its name first.
  await app.press("Browse...");
  await app.waitFor("id:NewFolderButton");
  await app.press("id:NewFolderButton");
  const editor = "id:FolderTreeView-name";
  await app.waitFor(editor);
  expect(app.value(editor)).toBe("New Folder");
  for (const letter of "tools") await app.keyboard.press(letter);
  expect(app.value(editor)).toBe("tools");
  await app.keyboard.press("Enter");
  await app.waitUntil(() => !app.shows(editor));
  expect(app.shows("tools")).toBe(true);
  expect(app.value("id:PathEdit")).toBe("D:\\Apps\\tools");
  await app.keyboard.press("F2");
  await app.waitFor(editor);
  await app.type(editor, "Discard");
  await app.keyboard.press("Escape");
  await app.waitUntil(() => !app.shows(editor));
  expect(app.shows("tools")).toBe(true);
  expect(app.value("id:PathEdit")).toBe("D:\\Apps\\tools");
  await app.press("id:OKButton");
  await app.waitUntil(() => app.value("id:DirEdit") === "D:\\Apps\\tools");
  await app.press("id:NextButton");

  // Unchecking the only child unchecks its parent.
  await app.waitFor("Select Components");
  await app.press("id:ComponentsList-2");
  await app.press("id:NextButton");

  await app.waitFor("Select Start Menu Folder");
  await app.press("Don't create a Start menu folder");
  await app.press("id:NextButton");

  await app.waitFor("Select Additional Tasks");
  await app.press("Create a desktop shortcut");
  await app.press("id:BackButton");
  await app.waitFor("Select Start Menu Folder");
  await app.press("id:NextButton");
  await app.waitFor("Select Additional Tasks");
  await app.press("id:NextButton");

  await app.waitFor("Nothing done");
  await app.press("id:NextButton");

  await app.waitFor("Ready to Install");
  await app.press("Install");
  await app.waitFor("Completing the My Program Setup Wizard\n", { timeout: 60_000 });
  await app.waitFor("Finish");
});

// The controls that only scripts use, on a page of the sample installer of `setup-native`.

import { expect, open, test, type App } from "nsh/test";

/** Opens the page with these controls. */
async function start(): Promise<App> {
  const app = await open("../App.tsx", { width: 800, height: 600 });
  await app.waitFor("Welcome to the My Program Setup Wizard\n");
  await app.press("id:NextButton");
  await app.waitFor("I accept the agreement");
  await app.press("I accept the agreement");
  for (const page of ["Select Destination Location", "Select Components", "Select Start Menu Folder", "Select Additional Tasks"]) {
    await app.press("id:NextButton");
    await app.waitFor(page);
  }
  await app.press("id:NextButton");
  await app.waitFor("Nothing done");
  return app;
}

// The sample starts once for each file, so this is one test.
test("the controls of scripts work", async () => {
  const app = await start();

  // Labels and pictures are pressed where a script listens.
  await app.press("id:ClickLabel");
  await app.waitFor("ClickLabel let go of button 0");
  await app.press("id:Picture");
  await app.waitFor("Picture clicked");

  // A combo box takes any text, and those of its list.
  expect(app.value("id:Combo")).toBe("one");
  await app.clear("id:Combo");
  await app.type("id:Combo", "mine");
  await app.waitFor('Combo is "mine"');
  await app.press("id:Combo-list");
  await app.press("two");
  await app.waitFor('Combo selected "two"');
  expect(app.value("id:Combo")).toBe("two");

  // A field changes the case of what is typed.
  await app.type("id:Upper", "abc");
  await app.waitFor('Upper is "ABC"');
  expect(app.value("id:Upper")).toBe("ABC");

  // Lines end in the installer as Windows ends them.
  expect(app.value("id:Lines")).toBe("first\nsecond");
  await app.type("id:Lines", "s");
  await app.waitFor('Lines is "first\\r\\nseconds"');

  // A script hears of letters before they change the text, of a list that opens, and of the keys of a list.
  await app.press("id:Combo-list");
  await app.waitFor('Combo opens after "s"');
  await app.press("one");
  await app.press("first");
  await app.waitFor('Keys selected ""');
  await app.keyboard.press("ArrowDown");
  await app.waitFor("Keys has key 40");

  // The program selects letters.
  await app.press("id:SelectWord");
  await app.waitFor("Words has 5 letters from 5");
  await app.type("id:Words", "done");
  expect(app.value("id:Words")).toBe("some done");
});

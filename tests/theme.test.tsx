// A theme that cannot be used leaves the windows with their own.

import { open, test } from "nsh/test";

test("a theme with a mistake does not stop the windows", async () => {
  const app = await open("./theme-app.tsx", { width: 400, height: 300 });
  await app.waitFor("text:good: taken");
  await app.waitFor("text:circle: refused");
  await app.waitFor("text:broken: refused");
});

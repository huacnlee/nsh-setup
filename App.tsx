// The windows of an installer. What is in them, and what a press does, is up
// to the installer (`setup-native`); this app draws them.

import { mount } from "nsh";
import { Application, Window } from "nsh/desktop";
import type { Form } from "setup-native";
import { FormWindow, windowId } from "./src/forms/window";
import { forms, watchInstaller } from "./src/state/windows";

function App() {
  watchInstaller();
  // The installer ends the program. Between two of its windows there may be none.
  Application.setQuitMode("explicit");
  const parentOf = (form: Form) => {
    if (!form.isModal) return undefined;
    const before = forms().slice(0, forms().findIndex((other) => other.id === form.id));
    const parent = before.filter((other) => other.isVisible).at(-1);
    return parent && windowId(parent.id);
  };
  return (
    <>
      {/* An app without a window at its start gets an empty one from NSH. This one tells that it has its own. */}
      <Window id="none" open={false} />
      <Each of={forms()} key={(form: Form) => form.id}>
        {(form) => <FormWindow form={form()} parent={parentOf(form())} />}
      </Each>
    </>
  );
}

mount(() => <App />);

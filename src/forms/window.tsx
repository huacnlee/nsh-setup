// A window of the installer, with the keys that Windows has for its controls.

import { cleanup, computed, effect, Image, keymap, signal, untracked, View } from "nsh";
import { Window, type WindowRef } from "nsh/desktop";
import { Installer, type Form, type ViewNode } from "setup-native";
import { type FieldRef, hasOwnControls, isListOpen, TITLE_BAR_HEIGHT, TitleBar } from "../ui";
import { fieldLetters } from "./events";
import { Nodes, type FormContext } from "./node";

/** The kinds that the Enter key presses, instead of the default button. */
const PRESSED_BY_ENTER = new Set<ViewNode["kind"]>(["button", "pictureButton"]);

function press(node: ViewNode | undefined) {
  if (node?.enabled) Installer.click(node.id);
}

/** The kinds that leave the arrow keys to the window. */
const LEAVES_ARROWS = new Set<ViewNode["kind"]>(["button", "pictureButton", "checkBox"]);

/** Knows from which side each page comes: a page that the user has been on before is a step back. */
function pageTurns(): FormContext["openPage"] {
  const trail: number[] = [];
  let isTurning = false;
  return (id) => {
    const isFirst = trail.length === 0;
    const before = trail.indexOf(id);
    if (before >= 0) trail.length = before;
    trail.push(id);
    // A page that opens inside one that slides moves with it.
    if (isTurning) return null;
    isTurning = true;
    queueMicrotask(() => {
      isTurning = false;
    });
    if (isFirst) return null;
    return before >= 0 ? -1 : 1;
  };
}

/** The kinds that never have the keyboard. */
const NEVER_FOCUSED = new Set<ViewNode["kind"]>(["panel", "page", "label", "image", "progress", "line"]);

/** Binds the keys of a window. */
function bindKeys(
  form: () => Form,
  refs: FormContext["refs"],
  fields: Map<number, FieldRef>,
  focused: () => number | null,
  choose: (node: ViewNode) => void,
) {
  const find = (is: (node: ViewNode) => boolean) => form().nodes.find(is);
  const submit = () => {
    const current = find((node) => node.id === focused());
    if (current && PRESSED_BY_ENTER.has(current.kind)) press(current);
    else press(find((node) => node.isDefault));
  };
  // An open list and a folder name being edited need these keys for themselves.
  const renaming = computed(() => find((node) => node.id === focused())?.renamed != null);
  effect(() => {
    if (isListOpen() || renaming()) return;
    keymap.bind("enter", submit, { overFocused: true });
    // The system would press the control with the keyboard, such as a box, which only the space bar does here.
    keymap.bind("enter", submit, { forFocus: true });
    keymap.bind("escape", () => press(find((node) => node.isCancel)), { when: "always" });
  });
  // A box for lines can take the Tab key as a letter, and leave the Enter key to the window.
  const box = computed(() => {
    const node = find((node) => node.id === focused());
    return node?.kind === "memo" || node?.kind === "richText" ? node : undefined;
  });
  const type = (letter: string, text: string) => {
    const node = untracked(box);
    if (!node) return;
    fieldLetters(node)?.({ key: letter });
    if (!node.isReadOnly) fields.get(node.id)?.insertText(text);
  };
  const wantsTabs = computed(() => box()?.wantsTabs ?? false);
  const leavesReturns = computed(() => box()?.leavesReturns ?? false);
  effect(() => {
    if (!wantsTabs()) return;
    const tab = () => type("\t", "\t");
    keymap.bind({ tab, "shift+tab": tab }, { when: "always", overFocused: true });
  });
  effect(() => {
    if (leavesReturns()) keymap.bind("enter", submit, { when: "always", overFocused: true });
  });
  // Alt and a letter go to the control whose text marks it.
  const marked = (node: ViewNode) => [node.mnemonic, ...node.rows.map((row) => row.mnemonic)];
  const letters = computed(() =>
    [...new Set(form().nodes.flatMap((node) => marked(node).flatMap((letter) => letter ?? [])))].sort().join(""),
  );
  effect(() => {
    for (const letter of letters()) {
      if (!/^[a-z0-9]$/.test(letter)) continue;
      keymap.bind(
        `alt+${letter}`,
        () => {
          const node = find((node) => node.mnemonic === letter && node.enabled);
          if (!node) {
            const list = find((node) => node.enabled && node.rows.some((row) => row.mnemonic === letter && row.enabled));
            if (list) Installer.toggle(list.id, list.rows.findIndex((row) => row.mnemonic === letter && row.enabled));
          } else if (node.kind === "label") refs.get(node.focusControl ?? -1)?.focus();
          else {
            refs.get(node.id)?.focus();
            choose(node);
          }
        },
        { when: "always" },
      );
    }
  });
  // The arrow keys go to the next radio button beside this one.
  const move = (by: number) => {
    const nodes = form().nodes;
    const current = nodes.find((node) => node.id === focused());
    if (current?.kind !== "radio") return;
    const group = nodes.filter((node) => node.kind === "radio" && node.parent === current.parent && node.enabled);
    const next = group[(group.indexOf(current) + by + group.length) % group.length];
    if (!next || next === current) return;
    choose(next);
  };
  // From a button or a check box, they go to the control beside it, as in the original.
  const moveOn = (by: number) => {
    const nodes = form().nodes;
    const current = nodes.find((node) => node.id === focused());
    if (!current) return;
    const group = nodes.filter((node) => node.parent === current.parent && node.enabled && !NEVER_FOCUSED.has(node.kind));
    const next = group[(group.indexOf(current) + by + group.length) % group.length];
    if (next && next !== current) refs.get(next.id)?.focus();
  };
  const current = computed(() => find((node) => node.id === focused())?.kind);
  effect(() => {
    if (current() !== "folders" || renaming()) return;
    keymap.bind("f2", () => {
      const tree = find((node) => node.id === focused());
      if (tree?.index != null) Installer.editFolder(tree.id, tree.index, true);
    });
  });
  effect(() => {
    if (LEAVES_ARROWS.has(current() ?? "panel")) {
      const [back, on] = [() => moveOn(-1), () => moveOn(1)];
      keymap.bind({ up: back, left: back, down: on, right: on });
    }
  });
  const isRadio = computed(() => current() === "radio");
  effect(() => {
    if (!isRadio()) return;
    // A radio button has these keys for a group of its own.
    const [back, on] = [() => move(-1), () => move(1)];
    keymap.bind({ up: back, left: back, down: on, right: on }, { overFocused: true });
  });
  return () => press(find((node) => node.isDefault));
}

function Content(props: { form: Form; isMaximized: boolean }) {
  const refs: FormContext["refs"] = new Map();
  const fields = new Map<number, FieldRef>();
  const focused = signal<number | null>(null);
  // The Tab key passes by a radio button beside a checked one, which so cannot have the keyboard until it is chosen.
  const chosen = signal<number | null>(null);
  const choose = (node: ViewNode, tries = 20) => {
    if (node.kind !== "radio" || !node.enabled || untracked(() => focused()) === node.id || tries === 0) return press(node);
    chosen.set(node.id);
    // The system may need a moment to know that. The control has the keyboard before it is pressed, as in the original.
    refs.get(node.id)?.focus();
    setTimeout(() => choose(node, tries - 1), tries === 20 ? 0 : 5);
  };
  const submit = bindKeys(
    () => props.form,
    refs,
    fields,
    () => focused(),
    choose,
  );
  const context: FormContext = {
    nodes: () => props.form.nodes,
    refs,
    fields,
    submit,
    choose,
    chosen: () => chosen(),
    openPage: pageTurns(),
    onFocus: (id) => {
      if (untracked(() => focused()) === id) return;
      focused.set(id);
      Installer.focused(id);
    },
  };
  const backImage = computed(() => (props.form.backImage == null ? null : Installer.image(props.form.backImage)));
  // The buttons lie on a bar of their own, below the line above them.
  const footer = computed(() => props.form.nodes.find((node) => node.name === "Bevel")?.y ?? null);
  const activations = computed(() => props.form.activations);
  effect(() => {
    activations();
    const active = untracked(() => props.form.active);
    // The control may be drawn with this change only.
    if (active != null) queueMicrotask(() => refs.get(active)?.focus());
  });
  return (
    <View
      class="bg-background"
      style={{
        ...(props.form.isResizable ? { width: "100%", height: "100%" } : { width: props.form.width }),
        backgroundColor: props.form.background ?? undefined,
      }}
    >
      <If when={props.form.frame !== "none"}>
        <TitleBar
          title={props.form.title}
          isMaximized={props.isMaximized}
          canMinimize={canMinimize(props.form)}
          canMaximize={props.form.isResizable && canMinimize(props.form)}
          canClose={props.form.canClose}
        />
      </If>
      <View style={props.form.isResizable ? { flex: 1 } : { height: props.form.height }}>
      <If when={backImage()}>
        <Image
          src={backImage() ?? ""}
          class={`absolute inset-0 ${props.form.stretches ? "object-fill" : "object-none"}`}
          style={{ opacity: props.form.backOpacity }}
          accessibilityElementsHidden
        />
      </If>
      <If when={footer() !== null}>
        <View class="absolute inset-x-0 bottom-0 bg-footer" style={{ top: footer() ?? 0 }} />
      </If>
      <Nodes parent={null} form={context} />
      </View>
    </View>
  );
}

/** How high the title bar of a window is, which is not a part of the form. */
const barHeight = (form: Form) => (form.frame === "none" ? 0 : TITLE_BAR_HEIGHT);

const canMinimize = (form: Form) => form.canMinimize && form.frame === "normal";

/** A window. `parent` is the one that has to wait for it. */
export function FormWindow(props: { form: Form; parent: string | undefined }) {
  let window: WindowRef | undefined;
  const form = untracked(() => props.form.id);
  // The title tells the new window from all others. Nobody sees it before it has its own.
  const newTitle = `nsh-setup-${windowId(form)}`;
  const isFound = signal(false);
  let isGone = false;
  // It is there within moments, but a computer can be busy.
  const search = (until: number) => {
    if (isGone) return;
    if (Date.now() > until || Installer.opened(form, newTitle, untracked(() => props.form.title))) isFound.set(true);
    else setTimeout(() => search(until), 1);
  };
  cleanup(() => {
    isGone = true;
    Installer.gone(form);
  });
  let wasSeen = untracked(() => props.form.isVisible);
  let isSeen = wasSeen;
  const isVisible = computed(() => props.form.isVisible);
  effect(() => {
    if (isVisible() === isSeen) return;
    isSeen = isVisible();
    if (!isSeen) return window?.hide();
    // Its size may have changed since it opened.
    if (!wasSeen && untracked(() => props.form.x == null || props.form.y == null)) window?.center();
    wasSeen = true;
    window?.show();
    window?.focus();
  });
  const isMaximized = signal(false);
  const place = untracked(() =>
    props.form.x == null || props.form.y == null ? null : { x: props.form.x, y: props.form.y },
  );
  // What the program changes of a window that is open. The user's own moves come back here, and change nothing.
  const x = computed(() => props.form.x);
  const y = computed(() => props.form.y);
  effect(() => {
    const [left, top] = [x(), y()];
    const now = untracked(() => window?.state()?.bounds.origin);
    if (left == null || top == null || !now) return;
    if (Math.abs(now.x - left) >= 1 || Math.abs(now.y - top) >= 1) window?.setBounds({ origin: { x: left, y: top } });
  });
  let minimizations = untracked(() => props.form.minimizations);
  effect(() => {
    if (props.form.minimizations === minimizations) return;
    minimizations = props.form.minimizations;
    window?.minimize();
  });
  const width = computed(() => props.form.width);
  // The title bar is a part of what the window shows, and not of the form.
  const height = computed(() => props.form.height + barHeight(props.form));
  effect(() => {
    const size = { width: width(), height: height() };
    const now = untracked(() => window?.state());
    if (!untracked(() => props.form.isResizable) || !now) return;
    const { bounds, contentBounds } = now;
    if (Math.abs(contentBounds.size.width - size.width) < 1 && Math.abs(contentBounds.size.height - size.height) < 1) return;
    window?.setBounds({
      size: {
        width: size.width + bounds.size.width - contentBounds.size.width,
        height: size.height + bounds.size.height - contentBounds.size.height,
      },
    });
  });
  const boundsChanged = () => {
    const now = window?.state();
    if (!now || now.minimized || !untracked(isVisible)) return;
    isMaximized.set(now.mode === "maximized");
    Installer.moveTo(props.form.id, now.bounds.origin.x, now.bounds.origin.y);
    if (props.form.isResizable) Installer.resize(props.form.id, now.contentBounds.size.width, now.contentBounds.size.height - barHeight(props.form));
  };
  return (
    <Window
      ref={(ref) => {
        window = ref;
        if (!untracked(isVisible)) ref.hide();
        search(Date.now() + 10_000);
      }}
      id={windowId(untracked(() => props.form.id))}
      title={isFound() ? props.form.title : newTitle}
      titleBar={{ style: "hidden", height: TITLE_BAR_HEIGHT, controls: hasOwnControls ? "app" : "system" }}
      frame={props.form.frame === "none" ? "none" : "default"}
      taskbar={props.form.frame !== "tool"}
      kind={props.form.isDialog ? "dialog" : "normal"}
      parent={props.parent}
      modal={props.form.isModal}
      defaultSize={{ width: untracked(() => props.form.width), height: untracked(() => height()) }}
      defaultPosition={place ?? (props.parent ? "parentCenter" : "center")}
      sizeToContent={!props.form.isResizable}
      resizable={props.form.isResizable}
      maximizable={props.form.isResizable && canMinimize(props.form)}
      minimizable={canMinimize(props.form)}
      closable={props.form.canClose}
      closeOnPress={false}
      closeOnEscape={false}
      restoreBounds={false}
      onFocusChange={(e) => Installer.activate(props.form.id, e.focused)}
      onBoundsChange={boundsChanged}
      onClosePress={() => Installer.close(props.form.id)}
    >
      <Content form={props.form} isMaximized={isMaximized()} />
    </Window>
  );
}

/** The id of the window of a form. */
export function windowId(form: number): string {
  return `form-${form}`;
}

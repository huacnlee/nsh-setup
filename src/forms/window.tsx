// A window of the installer, with the keys that Windows has for its controls.

import { cleanup, computed, effect, Image, keymap, signal, untracked, View, type ViewRef } from "nsh";
import { Window, type WindowRef } from "nsh/desktop";
import { Installer, type Form, type ViewNode } from "setup-native";
import { hasOwnControls, isListOpen, TITLE_BAR_HEIGHT, TitleBar } from "../ui";
import { Nodes, type FormContext } from "./node";

/** The kinds that the Enter key presses, instead of the default button. */
const PRESSED_BY_ENTER = new Set<ViewNode["kind"]>(["button", "pictureButton"]);

function press(node: ViewNode | undefined) {
  if (node?.enabled) Installer.click(node.id);
}

/** Binds the keys of a window. */
function bindKeys(form: () => Form, refs: Map<number, ViewRef>, focused: () => number | null) {
  const find = (is: (node: ViewNode) => boolean) => form().nodes.find(is);
  const submit = () => {
    const current = find((node) => node.id === focused());
    if (current && PRESSED_BY_ENTER.has(current.kind)) press(current);
    else press(find((node) => node.isDefault));
  };
  // An open list needs these keys for itself.
  effect(() => {
    if (isListOpen()) return;
    keymap.bind("enter", submit, { overFocused: true });
    keymap.bind("escape", () => press(find((node) => node.isCancel)), { when: "always" });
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
            press(node);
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
    refs.get(next.id)?.focus();
    press(next);
  };
  const isRadio = computed(() => find((node) => node.id === focused())?.kind === "radio");
  effect(() => {
    if (!isRadio()) return;
    keymap.bind({ up: () => move(-1), left: () => move(-1), down: () => move(1), right: () => move(1) });
  });
  return () => press(find((node) => node.isDefault));
}

function Content(props: { form: Form; isMaximized: boolean }) {
  const refs = new Map<number, ViewRef>();
  const focused = signal<number | null>(null);
  const submit = bindKeys(
    () => props.form,
    refs,
    () => focused(),
  );
  const context: FormContext = {
    nodes: () => props.form.nodes,
    refs,
    submit,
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
      <TitleBar
        title={props.form.title}
        isMaximized={props.isMaximized}
        canMinimize={props.form.canMinimize}
        canMaximize={props.form.isResizable && props.form.canMinimize}
        canClose={props.form.canClose}
      />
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

/** A window. `parent` is the one that has to wait for it. */
export function FormWindow(props: { form: Form; parent: string | undefined }) {
  let window: WindowRef | undefined;
  const form = untracked(() => props.form.id);
  // The title tells the new window from all others. Nobody sees it before it has its own.
  const newTitle = `nsh-setup-${windowId(form)}`;
  const isFound = signal(false);
  const search = (tries: number) => {
    if (tries === 0 || Installer.opened(form, newTitle, untracked(() => props.form.title))) isFound.set(true);
    else setTimeout(() => search(tries - 1), 1);
  };
  cleanup(() => Installer.gone(form));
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
  const height = computed(() => props.form.height + TITLE_BAR_HEIGHT);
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
    if (props.form.isResizable) Installer.resize(props.form.id, now.contentBounds.size.width, now.contentBounds.size.height - TITLE_BAR_HEIGHT);
  };
  return (
    <Window
      ref={(ref) => {
        window = ref;
        if (!untracked(isVisible)) ref.hide();
        search(100);
      }}
      id={windowId(untracked(() => props.form.id))}
      title={isFound() ? props.form.title : newTitle}
      titleBar={{ style: "hidden", height: TITLE_BAR_HEIGHT, controls: hasOwnControls ? "app" : "system" }}
      kind={props.form.isDialog ? "dialog" : "normal"}
      parent={props.parent}
      modal={props.form.isModal}
      defaultSize={{ width: untracked(() => props.form.width), height: untracked(() => height()) }}
      defaultPosition={place ?? (props.parent ? "parentCenter" : "center")}
      sizeToContent={!props.form.isResizable}
      resizable={props.form.isResizable}
      maximizable={props.form.isResizable && props.form.canMinimize}
      minimizable={props.form.canMinimize}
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

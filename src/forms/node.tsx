// Draws a control of the installer where it is, with a control of `ui`.

import {
  computed,
  createMotion,
  effect,
  Image,
  linkedSignal,
  Text,
  token,
  untracked,
  View,
  type MotionSpec,
  type TextStyle,
  type ViewRef,
} from "nsh";
import { Installer, type ViewNode } from "setup-native";
import {
  Button,
  CheckBox,
  CheckList,
  ComboBox,
  Document,
  Field,
  type FieldRef,
  FolderTree,
  Icon,
  type IconName,
  Line,
  ListBox,
  PictureButton,
  ProgressBar,
  RadioButton,
  Select,
} from "../ui";
import { PAGE_SLIDES } from "../ui/motion";
import { fieldLetters, listKeys, mouse } from "./events";

/** What the controls of a window share. */
export interface FormContext {
  nodes: () => ViewNode[];
  /** Whether the texts are written from right to left. The installer has mirrored the places of the controls itself. */
  isRightToLeft: () => boolean;
  /** Knows the views that can get the keyboard. */
  refs: Map<number, ViewRef>;
  /** Knows the fields, to type into them. */
  fields: Map<number, FieldRef>;
  onFocus: (id: number) => void;
  /** Presses the default button. */
  submit: () => void;
  /** Presses a control, and gives it the keyboard. */
  choose: (node: ViewNode) => void;
  /** The radio button that was pressed last. */
  chosen: () => number | null;
  /** Notes that a page opens. Returns the side it comes from, 1 for the right, or null if it is there at once. */
  openPage: (id: number) => 1 | -1 | null;
}

interface NodeProps {
  node: ViewNode;
  form: FormContext;
}

/** Pictures that the app draws itself. The others come from the installer. */
const DRAWN: Record<number, { icon: IconName; tone: "foreground" | "destructive" }> = {
  2: { icon: "folder", tone: "foreground" },
  3: { icon: "group", tone: "foreground" },
  4: { icon: "error", tone: "destructive" },
  5: { icon: "disk", tone: "foreground" },
};

/** The height of a line of Segoe UI, by the size of its letters. Windows rounds that of small ones down. */
const LINE_HEIGHT = 1.25;
const HEADING_LINE_HEIGHT = 4 / 3;
/** A box for lines cuts what is higher than a line, such as the signs above the letters of Hindi and Thai. */
const TALL_LINE_HEIGHT = 1.4;
const TALL_LETTERS = /[\u0900-\u0fff]/;

function textStyle({ node, form }: NodeProps): TextStyle {
  return {
    fontSize: node.fontSize,
    lineHeight: node.fontSize * (node.fontSize > 12 ? HEADING_LINE_HEIGHT : LINE_HEIGHT),
    ...(node.isBold ? { fontWeight: "600" } : {}),
    ...(node.isItalic ? { fontStyle: "italic" } : {}),
    ...(node.isUnderlined || node.isStruckOut
      ? {
          textDecorationLine: !node.isStruckOut
            ? "underline"
            : node.isUnderlined
              ? "underline line-through"
              : "line-through",
        }
      : {}),
    // A text that starts with the name of an app is still one of the language. As in Windows, the sides change places.
    ...(form.isRightToLeft()
      ? { writingDirection: "rtl", textAlign: ({ left: "right", right: "left", center: "center" } as const)[node.alignment] }
      : node.alignment === "left"
        ? {}
        : { textAlign: node.alignment }),
    ...(node.fontFamily ? { fontFamily: node.fontFamily } : {}),
    ...(node.textColor ? { color: node.textColor } : {}),
  };
}

/** The text before a control names it for screen readers: that of the label that points to it, or that is above. */
function labelOf(props: NodeProps): string | undefined {
  const nodes = props.form.nodes();
  const label = nodes.find((node) => node.focusControl === props.node.id);
  if (label) return label.text;
  const above = nodes.filter(
    (node) => node.parent === props.node.parent && node.kind === "label" && node.y < props.node.y && node.text,
  );
  return above.sort((a, b) => b.y - a.y)[0]?.text;
}

/** The installer ends each line with two characters, and a field with one. */
function countForInstaller(text: string, end: number) {
  return end + (text.slice(0, end).match(/\n/g)?.length ?? 0);
}

/** A field keeps what is typed until the installer sets another text. */
function TextField(props: NodeProps & { multiline?: boolean }) {
  const revision = computed(() => props.node.revision);
  const draft = linkedSignal(() => {
    revision();
    return untracked(() => props.node.text);
  });
  let input: FieldRef | undefined;
  const selection = computed(() => props.node.selectionRevision);
  effect(() => {
    if (selection() === 0) return;
    const { selectionStart, selectionLength } = untracked(() => props.node);
    // The text may be drawn with this change only.
    queueMicrotask(() => input?.setSelection(selectionStart, selectionStart + selectionLength));
  });
  const parts = {
    ref: (ref: FieldRef) => {
      input = ref;
      props.form.fields.set(
        untracked(() => props.node.id),
        ref,
      );
      props.form.refs.set(
        untracked(() => props.node.id),
        ref.node,
      );
    },
    onFocus: () => props.form.onFocus(props.node.id),
    onChange: (typed: string) => {
      const { letterCase } = props.node;
      const text =
        letterCase === "upper" ? typed.toUpperCase() : letterCase === "lower" ? typed.toLowerCase() : typed;
      draft.set(text);
      Installer.changeText(props.node.id, text);
    },
    onSelectionChange: ({ start, end }: { start: number; end: number }) => {
      const from = countForInstaller(draft(), start);
      Installer.selectText(props.node.id, from, countForInstaller(draft(), end) - from);
    },
    onSubmit: props.form.submit,
  };
  const letters = computed(() => fieldLetters(props.node));
  const style = (): TextStyle => ({
    ...textStyle(props),
    ...(props.multiline && TALL_LETTERS.test(props.node.text) ? { lineHeight: props.node.fontSize * TALL_LINE_HEIGHT } : {}),
    // The font of the theme has no Arabic and no Hebrew letters. A field would take them from one that looks different.
    ...(props.form.isRightToLeft() && !props.node.fontFamily && token("font-sans").startsWith("Segoe UI Variable")
      ? { fontFamily: "Segoe UI" }
      : {}),
  });
  if (untracked(() => props.node.kind) === "combo") {
    return (
      <ComboBox
        {...parts}
        testID={props.node.name}
        items={props.node.rows.map((row) => row.text)}
        index={props.node.index ?? null}
        value={draft()}
        width={props.node.width}
        disabled={!props.node.enabled}
        tabStop={props.node.isTabStop}
        maxLength={props.node.maxLength}
        label={labelOf(props)}
        textStyle={style()}
        onKeyPress={letters()}
        onOpen={() => props.node.hearsOpening && Installer.opens(props.node.id)}
        onSelect={(index) => {
          draft.set(props.node.rows[index]?.text ?? "");
          Installer.select(props.node.id, index);
        }}
      />
    );
  }
  return (
    <Field
      {...parts}
      testID={props.node.name}
      value={props.multiline && props.node.isReadOnly ? props.node.text : draft()}
      multiline={props.multiline}
      masked={props.node.isPassword}
      readOnly={props.node.isReadOnly}
      disabled={!props.node.enabled}
      hasBorder={props.node.hasBorder}
      tabStop={props.node.isTabStop}
      maxLength={props.node.maxLength}
      label={labelOf(props)}
      placeholder={props.node.placeholder}
      textStyle={style()}
      onKeyPress={letters()}
    />
  );
}

function RichText(props: NodeProps) {
  const revision = computed(() => props.node.revision);
  const paragraphs = computed(() => {
    revision();
    return Installer.document(untracked(() => props.node.id));
  });
  return (
    <Document
      ref={(ref) => props.form.refs.set(props.node.id, ref)}
      testID={props.node.name}
      paragraphs={paragraphs()}
      hasBorder={props.node.hasBorder}
      label={labelOf(props)}
      textStyle={textStyle(props)}
      onFocus={() => props.form.onFocus(props.node.id)}
      onLink={(link) => Installer.openLink(props.node.id, link)}
    />
  );
}

function Picture(props: NodeProps) {
  const drawn = () => (props.node.image == null ? undefined : DRAWN[props.node.image]);
  const source = computed(() => (props.node.image == null ? null : Installer.image(props.node.image)));
  return (
    <If
      when={drawn()}
      else={
        <If when={source()}>
          <Image
            src={source() ?? ""}
            class={`size-full ${props.node.stretches ? "object-fill" : "object-none"}`}
            style={{ opacity: props.node.opacity, objectPosition: props.node.isCentered ? "50% 50%" : "0% 0%" }}
            accessibilityElementsHidden
          />
        </If>
      }
    >
      <View class="flex-1 items-center justify-center">
        <Icon
          name={drawn()?.icon ?? "folder"}
          tone={drawn()?.tone ?? "foreground"}
          size={Math.min(props.node.width, props.node.height)}
          stroke={1.5}
        />
      </View>
    </If>
  );
}

/** Texts that explain others. */
const NOTES = new Set(["PageDescriptionLabel", "DiskSpaceLabel", "ComponentsDiskSpaceLabel"]);

/** Those below the heading of a page that is centered. */
const SUBTITLES = new Set(["WelcomeLabel2", "FinishedLabel"]);

const isNote = (props: NodeProps) =>
  (SUBTITLES.has(props.node.name) && props.node.alignment === "center") ||
  NOTES.has(props.node.name) ||
  // The name of a file is one below the work that is done, and not before a field.
  (props.node.name === "FilenameLabel" && props.form.nodes().some((node) => node.name === "ProgressGauge"));

/** The arrows that the messages of Inno Setup have around these captions. */
const caption = (node: ViewNode) =>
  node.name === "BackButton" || node.name === "NextButton" ? node.text.replace(/^<\s*|\s*>$/g, "") : node.text;

/** A text, in which `<a>` marks links where it is a link label. */
function Label(props: NodeProps) {
  const parts = computed(() => {
    if (props.node.kind !== "link") return [{ text: props.node.text, link: null as string | null }];
    const found: { text: string; link: string | null }[] = [];
    const pattern = /<a(?:\s+(?:href|id)="([^"]*)")?\s*>(.*?)<\/a>/gi;
    let end = 0;
    for (const match of props.node.text.matchAll(pattern)) {
      found.push({ text: props.node.text.slice(end, match.index), link: null });
      found.push({ text: match[2] ?? "", link: match[1] ?? "" });
      end = (match.index ?? 0) + match[0].length;
    }
    found.push({ text: props.node.text.slice(end), link: null });
    return found.filter((part) => part.text);
  });
  const tone = () => {
    if (!props.node.enabled || props.node.textTone === "gray" || isNote(props)) return "text-fg-secondary";
    return props.node.textTone === "link" ? "text-link" : "text-foreground";
  };
  return (
    <Text
      testID={props.node.name}
      class={`${tone()} ${props.node.wraps ? "" : "truncate"}`}
      style={textStyle(props)}
    >
      <Each of={parts()} key={(_part: unknown, index: number) => index}>
        {(part) => (
          <Text
            class={part().link === null ? "" : "text-link underline"}
            onPress={part().link === null ? undefined : () => Installer.openLink(props.node.id, part().link ?? "")}
          >
            {part().text}
          </Text>
        )}
      </Each>
    </Text>
  );
}

function Content(props: NodeProps) {
  const id = untracked(() => props.node.id);
  const focus = {
    ref: (ref: ViewRef) => {
      props.form.refs.set(id, ref);
    },
    onFocus: () => props.form.onFocus(id),
  };
  const click = () => props.form.choose(props.node);
  const isTall = () => props.node.height > props.node.fontSize * 2.5;
  switch (untracked(() => props.node.kind)) {
    case "button":
      return (
        <Button
          {...focus}
          testID={props.node.name}
          label={caption(props.node)}
          note={props.node.note}
          variant={props.node.isCommand ? "command" : props.node.isDefault ? "primary" : "secondary"}
          disabled={!props.node.enabled}
          tabStop={props.node.isTabStop}
          tooltip={props.node.hint ?? undefined}
          textStyle={textStyle(props)}
          onPress={click}
        />
      );
    case "pictureButton":
      return (
        <PictureButton
          {...focus}
          testID={props.node.name}
          label={props.node.hint ?? (props.node.text || undefined)}
          disabled={!props.node.enabled}
          tabStop={props.node.isTabStop}
          tooltip={props.node.hint ?? undefined}
          onPress={click}
        >
          <Picture {...props} />
        </PictureButton>
      );
    case "checkBox":
    case "radio": {
      const Control = untracked(() => props.node.kind) === "radio" ? RadioButton : CheckBox;
      // The Tab key only stops at the checked one of some radio buttons. The arrow keys go to the others.
      const isBesideChecked = () =>
        props.node.kind === "radio" &&
        props.node.mark !== "on" &&
        props.form.chosen() !== props.node.id &&
        props.form.nodes().some((other) => other.kind === "radio" && other.parent === props.node.parent && other.mark === "on" && other.enabled);
      return (
        <Control
          {...focus}
          testID={props.node.name}
          label={props.node.text}
          state={props.node.mark}
          disabled={!props.node.enabled}
          tabStop={props.node.isTabStop && !isBesideChecked()}
          isTall={isTall()}
          textStyle={textStyle(props)}
          onChange={click}
        />
      );
    }
    case "edit":
    case "combo":
      return <TextField {...props} />;
    case "memo":
      return <TextField {...props} multiline />;
    case "richText":
      return <RichText {...props} />;
    case "select":
      return (
        <Select
          testID={props.node.name}
          items={props.node.rows.map((row) => row.text)}
          index={props.node.index ?? null}
          label={labelOf(props)}
          disabled={!props.node.enabled}
          tabStop={props.node.isTabStop}
          textStyle={textStyle(props)}
          onFocus={focus.onFocus}
          onOpen={() => props.node.hearsOpening && Installer.opens(id)}
          onChange={(index) => Installer.select(id, index)}
        />
      );
    case "list":
      return (
        <ListBox
          {...focus}
          testID={props.node.name}
          rows={props.node.rows}
          index={props.node.index ?? null}
          selected={props.node.selected}
          hasBorder={props.node.hasBorder}
          label={labelOf(props)}
          disabled={!props.node.enabled}
          textStyle={textStyle(props)}
          onSelect={(index) => Installer.select(id, index)}
          onSelectMany={(indexes) => Installer.selectMany(id, indexes)}
          onDoubleClick={() => Installer.doubleClick(id)}
        />
      );
    case "checkList":
      return (
        <CheckList
          {...focus}
          testID={props.node.name}
          rows={props.node.rows}
          index={props.node.index ?? null}
          rowHeight={props.node.rowHeight}
          hasBorder={props.node.hasBorder}
          isCard={props.node.name === "RunList" && props.node.alignment === "center"}
          showsLines={props.node.showsLines}
          label={labelOf(props)}
          disabled={!props.node.enabled}
          textStyle={textStyle(props)}
          onSelect={(index) => Installer.select(id, index)}
          onToggle={(index) => Installer.toggle(id, index)}
        />
      );
    case "folders":
      return (
        <FolderTree
          testID={props.node.name}
          rows={props.node.rows}
          index={props.node.index ?? null}
          label={labelOf(props)}
          disabled={!props.node.enabled}
          textStyle={textStyle(props)}
          onFocus={focus.onFocus}
          onSelect={(index) => Installer.select(id, index)}
          onExpand={(index, isOpen) => Installer.expand(id, index, isOpen)}
        />
      );
    case "progress":
      return (
        <ProgressBar
          testID={props.node.name}
          value={props.node.progress}
          state={props.node.isError ? "error" : props.node.isPaused ? "paused" : "normal"}
          isEndless={props.node.isMarquee}
          label={labelOf(props)}
        />
      );
    case "image":
      return <Picture {...props} />;
    case "line":
      return <Line lines={props.node.lines} />;
    case "label":
    case "link":
      return <Label {...props} />;
    default:
      return <Nodes parent={id} form={props.form} />;
  }
}

/** A page slides in: from the right as the user goes on, and from the left on the way back. Right to left, it is mirrored. */
const pageOpens = (side: 1 | -1): MotionSpec => ({
  duration: PAGE_SLIDES.duration,
  easing: PAGE_SLIDES.easing,
  keyframes: { opacity: [0, 1], translateX: [side * PAGE_SLIDES.distance, 0] },
});

/** What the view around a control does by itself: labels, pictures and panels are pressed as a whole. */
function press(node: ViewNode) {
  if (!node.isClickable || !node.enabled) return undefined;
  return (e: { clickCount?: number }) => {
    Installer.click(node.id);
    if (e.clickCount === 2) Installer.doubleClick(node.id);
  };
}

function Node(props: NodeProps) {
  const side = untracked(() => (props.node.kind === "page" ? props.form.openPage(props.node.id) : null));
  const motion = side === null ? null : createMotion({ enter: pageOpens(untracked(props.form.isRightToLeft) ? -side as 1 | -1 : side) });
  const isPanel = untracked(() => props.node.kind === "panel");
  return (
    <View
      class={`absolute ${isPanel && props.node.hasBorder ? "border border-border" : ""}`}
      focusable={false}
      {...mouse(props.node, press(props.node))}
      {...listKeys(props.node)}
      style={{
        left: props.node.x,
        top: props.node.y,
        width: props.node.width,
        height: props.node.height,
        ...motion?.style,
        ...(props.node.background ? { backgroundColor: props.node.background } : {}),
        ...(props.node.cursor ? { cursor: props.node.cursor } : {}),
      }}
    >
      <Content {...props} />
    </View>
  );
}

/** The controls that lie in another one, or in the window itself. */
export function Nodes(props: { parent: number | null; form: FormContext }) {
  const nodes = computed(() => props.form.nodes().filter((node) => (node.parent ?? null) === props.parent));
  return (
    <Each of={nodes()} key={(node: ViewNode) => node.id}>
      {(node) => <Node node={node()} form={props.form} />}
    </Each>
  );
}

import {
  computed, effect, keymap, Scroll, signal, Text, type KeyEvent, View, type JSX, type TextStyle, untracked, type ViewRef,
} from "nsh";
import { Tree as BaseTree, type TreeItem, type TreeRef } from "nsh/base";
import { Input } from "nsh-ui";
import { baseline, CheckBox, RadioButton, type CheckState } from "./check";
import { Icon } from "./icon";
import { fast, focusRing, instant } from "./motion";

export interface Row {
  text: string;
  mnemonic?: string | null;
  detail: string;
  level: number;
  boxKind?: string | null;
  mark: CheckState;
  enabled: boolean;
  canExpand: boolean;
  isExpanded: boolean;
  parent?: number | null;
}

/** That of `p-1.5`. */
const CARD_PADDING = 6;

/** The frame of a list, whose content scrolls. `height` is that of a card that is only as high as its content, if there is room. */
function Frame(props: { isPlain?: boolean; height?: number; onHeight?: (height: number) => void; children: JSX.Element }) {
  return (
    <View
      class={`${props.height === undefined ? "flex-1" : "max-h-full"} overflow-hidden ${props.isPlain ? "" : "rounded-(--radius-card) bg-card"}`}
      style={{ height: props.height }}
      onLayout={(e) => props.onHeight?.(e.bounds.size.height)}
    >
      <Scroll class="flex-1" contentClass={props.isPlain ? "" : "p-1.5"}>
        {props.children}
      </Scroll>
    </View>
  );
}

/**
 * Lets the Tab key stop once at a list, at the row that had the keyboard last, and the arrow keys go between the rows.
 * `first` is the row to start with, and `canStop` tells whether a row can have the keyboard.
 */
function useRows(first: () => number, canStop: (index: number) => boolean, onRef: (node: ViewRef) => void) {
  const refs = new Map<number, ViewRef>();
  const at = signal<number | null>(null);
  const stop = () => {
    const index = at();
    return index !== null && canStop(index) ? index : first();
  };
  let focused: number | null = null;
  let wanted: number | null = null;
  // The system needs a moment to know that another row can have the keyboard.
  const focus = (to: number, tries: number) => {
    if (wanted !== to || focused === to || tries === 0) return;
    refs.get(to)?.focus();
    setTimeout(() => focus(to, tries - 1), 5);
  };
  effect(() => {
    const node = refs.get(stop());
    if (node) onRef(node);
  });
  return {
    isStop: (index: number) => stop() === index,
    setRef: (index: number, node: ViewRef) => {
      refs.set(index, node);
      if (untracked(stop) === index) onRef(node);
    },
    /** A row got the keyboard. */
    onFocus: (index: number) => {
      focused = index;
      if (untracked(at) !== index) at.set(index);
    },
    go: (to: number) => {
      wanted = to;
      focused = null;
      at.set(to);
      focus(to, 20);
    },
    measure: (index: number) => refs.get(index)?.measure(),
    /** Starts with `first` again. */
    reset: () => at.set(null),
  };
}

/** The row that a key goes to from another one, where it is no letter. `page` is how many rows are seen at once. */
function rowOf(key: string, from: number, count: number, page: number): number | null {
  const last = count - 1;
  const by = Math.max(Math.floor(page) - 1, 1);
  switch (key) {
    case "Home":
      return 0;
    case "End":
      return last;
    case "PageUp":
      return Math.max(from - by, 0);
    case "PageDown":
      return Math.min(from + by, last);
    default:
      return null;
  }
}

/** Finds the first row whose text starts with the letters that were typed shortly after each other. */
function useSearch(rows: () => Row[]) {
  const PAUSE = 500;
  let typed = "";
  let last = 0;
  return (e: KeyEvent): number | null => {
    if ([...e.key].length !== 1 || e.modifiers.control || e.modifiers.alt) return null;
    const now = Date.now();
    if (now - last >= PAUSE) typed = "";
    last = now;
    const wanted = (typed + e.key).toLowerCase();
    const index = rows().findIndex((row) => row.text.toLowerCase().startsWith(wanted));
    if (index < 0) return null;
    typed = wanted;
    return index;
  };
}

/** Boxes and radio buttons that depend on each other. */
export function CheckList(props: {
  rows: Row[];
  /** The selected row, which is none until the user does something in the list. */
  index: number | null;
  rowHeight: number;
  hasBorder: boolean;
  /** It is a card that is as high as its rows. */
  isCard?: boolean;
  showsLines: boolean;
  label?: string;
  disabled?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: ViewRef) => void;
  onFocus?: () => void;
  onSelect: (index: number) => void;
  onToggle: (index: number) => void;
}) {
  const hasFrame = () => props.hasBorder || !!props.isCard;
  const inset = () => (hasFrame() ? 4 : 0);
  const isUsable = (index: number) => !!props.rows[index]?.boxKind && !!props.rows[index]?.enabled;
  const rowHeight = () => Math.max(props.rowHeight, 20);
  let height = 0;
  const list = useRows(
    () => props.rows.findIndex((row) => row.boxKind && row.enabled),
    isUsable,
    (node) => props.ref?.(node),
  );
  // The installer does not show a list again that the user changed.
  let hasSelected = false;
  const go = (to: number) => {
    hasSelected = true;
    list.go(to);
    props.onSelect(to);
  };
  // The arrow keys go to the next box that can be used. The first key selects the one with the keyboard.
  const move = (from: number, by: number) => {
    if (props.index === null && !hasSelected) return go(from);
    for (let to = from + by; to >= 0 && to < props.rows.length; to += by) {
      if (isUsable(to)) return go(to);
    }
  };
  const search = useSearch(() => props.rows);
  const item = (row: () => Row, index: () => number) => ({
    ref: (node: ViewRef) => list.setRef(index(), node),
    testID: props.testID && `${props.testID}-${index()}`,
    onFocus: () => {
      list.onFocus(index());
      props.onFocus?.();
    },
    onChange: () => {
      go(index());
      props.onToggle(index());
    },
  });
  return (
    <Frame
      isPlain={!hasFrame()}
      onHeight={(own) => {
        height = own;
      }}
      height={props.isCard ? props.rows.length * props.rowHeight + 2 * CARD_PADDING : undefined}
    >
      <View accessibilityLabel={props.label} role="group">
        <Each of={props.rows} key={(_row: Row, index: number) => index}>
          {(row, index) => {
            const parts = item(row, index);
            return (
              <View
                class={`shrink-0 flex-row items-center gap-3 rounded-(--radius-box) transition-colors ${instant} ${
                  row().boxKind && hasFrame() ? "hover:bg-glass-hover" : ""
                }`}
                style={{ minHeight: rowHeight(), paddingLeft: inset() + row().level * 20, paddingRight: props.hasBorder ? 6 : 0 }}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown") move(index(), 1);
                  if (e.key === "ArrowUp") move(index(), -1);
                  const found = rowOf(e.key, index(), props.rows.length, height / rowHeight()) ?? search(e);
                  if (found === null) return;
                  const by = found > index() ? -1 : 1;
                  for (let to = found; to !== index(); to += by) {
                    if (isUsable(to)) return go(to);
                  }
                }}
              >
                <If when={props.showsLines && row().level > 0}>
                  <View
                    class="absolute top-0 bottom-0 w-px bg-border"
                    style={{ left: inset() + 7 + (row().level - 1) * 20 }}
                  />
                </If>
                <If
                  when={row().boxKind === "radio"}
                  else={
                    <If
                      when={!!row().boxKind}
                      else={
                        <Text class="flex-1 text-foreground" style={props.textStyle}>
                          {row().text}
                        </Text>
                      }
                    >
                      <CheckBox
                        {...parts}
                        label={row().text}
                        state={row().mark}
                        disabled={props.disabled || !row().enabled}
                        tabStop={list.isStop(index())}
                        textStyle={props.textStyle}
                      />
                    </If>
                  }
                >
                  <RadioButton
                    {...parts}
                    label={row().text}
                    state={row().mark}
                    disabled={props.disabled || !row().enabled}
                        tabStop={list.isStop(index())}
                    textStyle={props.textStyle}
                  />
                </If>
                <If when={!!row().detail}>
                  <Text class={`text-fg-secondary tabular-nums ${baseline}`} style={props.textStyle}>
                    {row().detail}
                  </Text>
                </If>
              </View>
            );
          }}
        </Each>
      </View>
    </Frame>
  );
}

/** Rows of which one, or some, can be selected. */
export function ListBox(props: {
  rows: Row[];
  index: number | null;
  /** The selected rows, where that can be more than one. */
  selected?: number[] | null;
  hasBorder?: boolean;
  label?: string;
  disabled?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: ViewRef) => void;
  onFocus?: () => void;
  onSelect: (index: number) => void;
  onSelectMany: (indexes: number[]) => void;
  onDoubleClick: () => void;
}) {
  const list = useRows(
    () => props.index ?? 0,
    (index) => index < props.rows.length,
    (node) => props.ref?.(node),
  );
  const isSelected = (index: number) => (props.selected ? props.selected.includes(index) : props.index === index);
  const choose = (index: number) => {
    if (!props.selected) {
      props.onSelect(index);
    } else if (props.selected.includes(index)) {
      props.onSelectMany(props.selected.filter((other) => other !== index));
    } else {
      props.onSelectMany([...props.selected, index].sort((a, b) => a - b));
    }
  };
  // Keys can be faster than the installer, which tells of the selected row.
  let moved: number | null = null;
  let height = 0;
  let rowHeight = 20;
  // A row is as high as its letters, which the system knows.
  const page = async (key: string, from: number) => {
    const place = await list.measure(from);
    if (place) rowHeight = Math.max(place.bounds.size.height, 1);
    const to = rowOf(key, from, props.rows.length, height / rowHeight);
    if (to !== null) move(to);
  };
  const told: number[] = [];
  const move = (to: number) => {
    if (to < 0 || to >= props.rows.length) return;
    moved = to;
    list.go(to);
    if (!props.selected) {
      told.push(to);
      props.onSelect(to);
    }
  };
  const search = useSearch(() => props.rows);
  effect(() => {
    const index = props.index;
    const place = told.indexOf(index ?? -1);
    // A script selected another row.
    if (place < 0) queueMicrotask(list.reset);
    told.splice(0, place + 1);
  });
  return (
    <Frame
      isPlain={props.hasBorder === false}
      onHeight={(own) => {
        height = own;
      }}
    >
      <View role="listbox" accessibilityLabel={props.label} testID={props.testID}>
        <Each of={props.rows} key={(_row: Row, index: number) => index}>
          {(row, index) => (
            <View
              ref={(node: ViewRef) => list.setRef(index(), node)}
              role="option"
              accessibilityState={{ selected: isSelected(index()), disabled: props.disabled }}
              focusable={list.isStop(index())}
              disabled={props.disabled}
              onFocus={() => {
                list.onFocus(index());
                props.onFocus?.();
              }}
              onPress={(e) => {
                if (e.clickCount === 2) props.onDoubleClick();
                else choose(index());
                list.go(index());
              }}
              onKeyDown={(e) => {
                // Without a selected row, the first key selects the one with the keyboard.
                const by = !props.selected && props.index === null && moved !== index() ? 0 : 1;
                if (e.key === "ArrowDown") move(index() + by);
                if (e.key === "ArrowUp") move(index() - by);
                if (["Home", "End", "PageUp", "PageDown"].includes(e.key)) void page(e.key, index());
                const found = search(e);
                if (found !== null && !(props.selected && e.key === " ")) move(found);
              }}
              class={`shrink-0 rounded-(--radius-box) px-2 py-0.5 transition-colors ${instant} disabled:opacity-50 ${
                isSelected(index()) ? "bg-accent" : "hover:bg-glass-hover"
              } ${focusRing}`}
            >
              <Text class={`truncate ${isSelected(index()) ? "text-accent-foreground" : "text-foreground"}`} style={props.textStyle}>
                {row().text}
              </Text>
            </View>
          )}
        </Each>
      </View>
    </Frame>
  );
}

function folders(rows: Row[], parent: number | null): TreeItem[] {
  return rows.flatMap((row, index) =>
    (row.parent ?? null) === parent
      ? [{ id: String(index), label: row.text, expandable: row.canExpand, children: folders(rows, index) }]
      : [],
  );
}

/** The temporary field of a new folder. A click elsewhere accepts the name too. */
function FolderName(props: {
  name: string;
  textStyle?: TextStyle;
  testID?: string;
  finish: (name: string | null, focusTree: boolean) => void;
}) {
  let name = untracked(() => props.name);
  let done = false;
  const finish = (value: string | null, focusTree: boolean) => {
    if (done) return;
    done = true;
    props.finish(value, focusTree);
  };
  keymap.bind("escape", () => finish(null, true), { when: "always" });
  // WORKAROUND(nsh 0.12.0): on Windows autoFocus can select before the initial text is set.
  return (
    <Input
      ref={(field) => queueMicrotask(() => {
        field.focus();
        field.setSelection(0, name.length);
      })}
      testID={props.testID}
      accessibilityLabel={props.name}
      defaultValue={name}
      autoCorrect={false}
      autoCapitalize="none"
      submitBehavior="submit"
      onChange={(e) => (name = e.value)}
      onSubmit={(e) => finish(e.value, true)}
      onBlur={() => finish(name, false)}
      class="h-full min-h-0 flex-1 px-1 py-0"
      style={props.textStyle}
    />
  );
}

/** Folders in folders, of which one is selected. */
export function FolderTree(props: {
  rows: Row[];
  index: number | null;
  renamed: number | null;
  ref?: (tree: TreeRef) => void;
  label?: string;
  disabled?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  onFocus?: () => void;
  onSelect: (index: number) => void;
  onExpand: (index: number, isOpen: boolean) => void;
  onRename: (index: number, name: string | null) => void;
}) {
  let tree: TreeRef | undefined;
  const renamed = computed(() => props.renamed);
  effect(() => {
    const index = renamed();
    if (index !== null) queueMicrotask(() => tree?.revealItem(String(index)));
  });
  const isSelected = (id: string) => id === String(props.index);
  return (
    <BaseTree
      ref={(ref) => {
        tree = ref;
        props.ref?.(ref);
      }}
      testID={props.testID}
      items={folders(props.rows, null)}
      expanded={props.rows.flatMap((row, index) => (row.isExpanded ? [String(index)] : []))}
      selected={props.index === null ? null : String(props.index)}
      disabled={props.disabled}
      reveal
      accessibilityLabel={props.label}
      onFocusIn={props.onFocus}
      onSelectedChange={(e) => props.onSelect(Number(e.selected))}
      onExpand={(e) => props.onExpand(Number(e.id), true)}
      onCollapse={(e) => props.onExpand(Number(e.id), false)}
      class="flex-1 rounded-(--radius-card) bg-card"
      listClass="p-1.5"
      itemClass={`group h-[22px] rounded-(--radius-box) transition-colors ${instant} hover:bg-glass-hover selected:bg-accent ${focusRing}`}
      renderItem={(entry) => (
        <View class="h-[22px] flex-row items-center gap-1.5" style={{ paddingLeft: 4 + entry.depth * 16 }}>
          <View class={`size-3 transition-transform ${fast} group-aria-expanded:rotate-90`}>
            <If when={entry.folder}>
              <Icon name="chevronRight" size={12} tone={isSelected(entry.id) ? "accent-foreground" : "fg-secondary"} />
            </If>
          </View>
          <Icon name="folder" size={14} tone={isSelected(entry.id) ? "accent-foreground" : "fg-secondary"} />
          <If
            when={renamed() === Number(entry.id)}
            else={
              <Text class={`shrink truncate ${isSelected(entry.id) ? "text-accent-foreground" : "text-foreground"}`} style={props.textStyle}>
                {entry.label}
              </Text>
            }
          >
            <FolderName
              testID={props.testID && `${props.testID}-name`}
              name={entry.label}
              textStyle={props.textStyle}
              finish={(name, focusTree) => {
                props.onRename(Number(entry.id), name);
                if (focusTree) tree?.focus();
              }}
            />
          </If>
        </View>
      )}
    />
  );
}

import { Scroll, Text, View, type JSX, type TextStyle, type ViewRef } from "nsh";
import { Tree as BaseTree, type TreeItem } from "nsh/base";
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
function Frame(props: { isPlain?: boolean; height?: number; children: JSX.Element }) {
  return (
    <View
      class={`${props.height === undefined ? "flex-1" : "max-h-full"} overflow-hidden ${props.isPlain ? "" : "rounded-(--radius-card) bg-card"}`}
      style={{ height: props.height }}
    >
      <Scroll class="flex-1" contentClass={props.isPlain ? "" : "p-1.5"}>
        {props.children}
      </Scroll>
    </View>
  );
}

/** Boxes and radio buttons that depend on each other. */
export function CheckList(props: {
  rows: Row[];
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
  const refs = new Map<number, ViewRef>();
  // The arrow keys go to the next box that can be used.
  const move = (from: number, by: number) => {
    for (let to = from + by; to >= 0 && to < props.rows.length; to += by) {
      const row = props.rows[to];
      if (row?.boxKind && row.enabled) {
        refs.get(to)?.focus();
        return;
      }
    }
  };
  const item = (row: () => Row, index: () => number) => ({
    ref: (node: ViewRef) => {
      refs.set(index(), node);
      if (props.rows.findIndex((other) => other.boxKind && other.enabled) === index()) props.ref?.(node);
    },
    testID: props.testID && `${props.testID}-${index()}`,
    onFocus: () => {
      props.onFocus?.();
      props.onSelect(index());
    },
    onChange: () => props.onToggle(index()),
  });
  return (
    <Frame
      isPlain={!hasFrame()}
      height={props.isCard ? props.rows.length * props.rowHeight + 2 * CARD_PADDING : undefined}
    >
      <View accessibilityLabel={props.label} role="group">
        <Each of={props.rows} key={(_row: Row, index: number) => index}>
          {(row, index) => {
            const parts = item(row, index);
            return (
              <View
                class={`flex-row items-center gap-3 rounded-(--radius-box) transition-colors ${instant} ${
                  row().boxKind && hasFrame() ? "hover:bg-glass-hover" : ""
                }`}
                style={{ minHeight: Math.max(props.rowHeight, 20), paddingLeft: inset() + row().level * 20, paddingRight: props.hasBorder ? 6 : 0 }}
                onKeyDown={(e) => {
                  if (e.key === "ArrowDown") move(index(), 1);
                  if (e.key === "ArrowUp") move(index(), -1);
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
  const refs = new Map<number, ViewRef>();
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
  const move = (to: number) => {
    if (to < 0 || to >= props.rows.length) return;
    moved = to;
    refs.get(to)?.focus();
    if (!props.selected) props.onSelect(to);
  };
  return (
    <Frame isPlain={props.hasBorder === false}>
      <View role="listbox" accessibilityLabel={props.label} testID={props.testID}>
        <Each of={props.rows} key={(_row: Row, index: number) => index}>
          {(row, index) => (
            <View
              ref={(node: ViewRef) => {
                refs.set(index(), node);
                if (index() === (props.index ?? 0)) props.ref?.(node);
              }}
              role="option"
              accessibilityState={{ selected: isSelected(index()), disabled: props.disabled }}
              focusable={index() === (props.index ?? 0)}
              disabled={props.disabled}
              onFocus={props.onFocus}
              onPress={(e) => {
                if (e.clickCount === 2) props.onDoubleClick();
                else choose(index());
                // The row takes the keyboard only once it is the selected one.
                setTimeout(() => refs.get(index())?.focus(), 0);
              }}
              onKeyDown={(e) => {
                // Without a selected row, the first key selects the one with the keyboard.
                const by = !props.selected && props.index === null && moved !== index() ? 0 : 1;
                if (e.key === "ArrowDown") move(index() + by);
                if (e.key === "ArrowUp") move(index() - by);
              }}
              class={`rounded-(--radius-box) px-2 py-0.5 transition-colors ${instant} disabled:opacity-50 ${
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

/** Folders in folders, of which one is selected. */
export function FolderTree(props: {
  rows: Row[];
  index: number | null;
  label?: string;
  disabled?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  onFocus?: () => void;
  onSelect: (index: number) => void;
  onExpand: (index: number, isOpen: boolean) => void;
}) {
  const isSelected = (id: string) => id === String(props.index);
  return (
    <BaseTree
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
          <Text class={`shrink truncate ${isSelected(entry.id) ? "text-accent-foreground" : "text-foreground"}`} style={props.textStyle}>
            {entry.label}
          </Text>
        </View>
      )}
    />
  );
}

import { signal, Text, View, type TextStyle } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { Icon } from "./icon";
import { instant } from "./motion";

const open = signal(0);

/** Whether a list is open, which takes the keys of its window. */
export const isListOpen = () => open() > 0;

/** Counts a list that opened or closed. */
export function trackList(isOpen: boolean) {
  open.update((count) => Math.max(0, count + (isOpen ? 1 : -1)));
}

/** The look of a list that opens. */
export const popup = {
  offset: 4,
  cover: false,
  popupClass: `rounded-(--radius) border border-menu-border bg-popover p-1 shadow-md transition ${instant}`,
  popupStartingClass: "opacity-0 -translate-y-1 motion-reduce:translate-y-0",
  itemClass:
    "rounded-(--radius-box) px-2 py-1 text-popover-foreground focus:bg-accent focus:text-accent-foreground selected:font-medium",
};

/** A choice from a list that opens. The one of nsh-ui has its arrow as an SVG, for which Setup would have to be larger. */
export function Select(props: {
  items: string[];
  index: number | null;
  /** What screen readers call it. */
  label?: string;
  disabled?: boolean;
  tabStop?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  onFocus?: () => void;
  onOpen?: () => void;
  onChange: (index: number) => void;
}) {
  return (
    <BaseSelect
      testID={props.testID}
      items={props.items.map((title, index) => ({ value: String(index), title }))}
      value={props.index === null ? null : String(props.index)}
      disabled={props.disabled}
      accessibilityLabel={props.label}
      onFocusIn={props.onFocus}
      onOpenChange={(e) => {
        trackList(e.open);
        if (e.open) props.onOpen?.();
      }}
      onChange={(e) => e.value !== null && props.onChange(Number(e.value))}
      {...popup}
      class="size-full disabled:opacity-50"
      itemStyle={props.textStyle}
      trigger={
        <View
          focusable={props.tabStop}
          class={`flex-1 flex-row items-center gap-2 rounded-(--radius-control) border border-input bg-input-background px-2 transition-colors ${instant} focus-visible:border-ring`}
        >
          <Text class="flex-1 truncate text-input-foreground" style={props.textStyle}>
            {props.index === null ? "" : (props.items[props.index] ?? "")}
          </Text>
          <Icon name="chevronDown" size={13} tone="select-icon-foreground" />
        </View>
      }
    />
  );
}

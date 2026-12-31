import { signal, Text, View, type TextStyle } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { Icon } from "./icon";
import { focusRing, instant } from "./motion";

const open = signal(0);

/** Whether a list is open, which takes the keys of its window. */
export const isListOpen = () => open() > 0;

/** Counts a list that opened or closed. */
export function trackList(isOpen: boolean) {
  open.update((count) => Math.max(0, count + (isOpen ? 1 : -1)));
}

/** A choice from a list that opens. */
export function Select(props: {
  items: string[];
  index: number | null;
  /** The text while no item is chosen. */
  text?: string;
  /** What screen readers call it. */
  label?: string;
  disabled?: boolean;
  tabStop?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  onFocus?: () => void;
  onChange: (index: number) => void;
}) {
  const title = () => (props.index === null ? (props.text ?? "") : (props.items[props.index] ?? ""));
  return (
    <BaseSelect
      testID={props.testID}
      items={props.items.map((title, index) => ({ value: String(index), title }))}
      value={props.index === null ? null : String(props.index)}
      disabled={props.disabled}
      accessibilityLabel={props.label}
      onFocusIn={props.onFocus}
      onOpenChange={(e) => trackList(e.open)}
      onChange={(e) => e.value !== null && props.onChange(Number(e.value))}
      offset={4}
      cover={false}
      class="flex-1"
      popupClass={`rounded-(--radius) border border-border bg-popover p-1 shadow-lg transition ${instant}`}
      popupStartingClass="opacity-0 -translate-y-1 motion-reduce:translate-y-0"
      itemClass="rounded-(--radius-box) px-2 py-1 text-popover-foreground focus:bg-accent-hover selected:bg-accent"
      itemStyle={props.textStyle}
      trigger={
        <View
          focusable={props.tabStop}
          class={`flex-1 flex-row items-center justify-between rounded-(--radius) border border-input bg-field pr-1.5 pl-2 transition ${instant} hover:border-input-hover disabled:opacity-45 ${focusRing}`}
        >
          <Text class="shrink truncate text-foreground" style={props.textStyle}>
            {title()}
          </Text>
          <Icon name="chevronDown" size={13} tone="muted-foreground" />
        </View>
      }
    />
  );
}

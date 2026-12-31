import { signal, type TextStyle } from "nsh";
import { Select as UiSelect } from "nsh-ui";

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
  /** What screen readers call it. */
  label?: string;
  disabled?: boolean;
  tabStop?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  onFocus?: () => void;
  onChange: (index: number) => void;
}) {
  return (
    <UiSelect
      triggerTestID={props.testID}
      size="sm"
      items={props.items.map((title, index) => ({ value: String(index), title }))}
      value={props.index === null ? null : String(props.index)}
      disabled={props.disabled}
      focusable={props.tabStop}
      accessibilityLabel={props.label}
      cover={false}
      onFocusIn={props.onFocus}
      onOpenChange={(e) => trackList(e.open)}
      onChange={(e) => e.value !== null && props.onChange(Number(e.value))}
      class="size-full"
      triggerClass="size-full px-2 py-0"
      valueStyle={props.textStyle}
      itemStyle={props.textStyle}
    />
  );
}

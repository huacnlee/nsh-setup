import { View, type InputRef, type TextStyle } from "nsh";
import { Input, Select as BaseSelect } from "nsh/base";
import { Icon } from "./icon";
import { instant } from "./motion";
import { trackList } from "./select";

/** A field with a list of texts for it. */
export function ComboBox(props: {
  items: string[];
  index: number | null;
  value: string;
  width: number;
  /** What screen readers call it. */
  label?: string;
  disabled?: boolean;
  tabStop?: boolean;
  maxLength?: number;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: InputRef) => void;
  onFocus?: () => void;
  onChange: (value: string) => void;
  onSelectionChange?: (e: { start: number; end: number }) => void;
  onSelect: (index: number) => void;
  onSubmit?: () => void;
}) {
  return (
    <View
      class={`flex-1 flex-row items-stretch rounded-(--radius) border border-input bg-field transition-colors ${instant} hover:border-input-hover focus-within:border-ring ${
        props.disabled ? "opacity-45" : ""
      }`}
    >
      <Input
        ref={props.ref}
        testID={props.testID}
        accessibilityLabel={props.label}
        value={props.value}
        readonly={props.disabled}
        maxLength={props.maxLength || undefined}
        focusable={props.tabStop}
        autoCorrect={false}
        spellCheck={false}
        autoCapitalize="none"
        selectTextOnFocus
        onFocus={props.onFocus}
        onChange={(e) => props.onChange(e.value)}
        onSelectionChange={props.onSelectionChange}
        onSubmit={() => props.onSubmit?.()}
        class="flex-1 pl-2 text-foreground"
        style={props.textStyle}
      />
      <BaseSelect
        testID={props.testID && `${props.testID}-list`}
        items={props.items.map((title, index) => ({ value: String(index), title }))}
        value={props.index === null ? null : String(props.index)}
        disabled={props.disabled}
        accessibilityLabel={props.label}
        onOpenChange={(e) => trackList(e.open)}
        onChange={(e) => e.value !== null && props.onSelect(Number(e.value))}
        offset={4}
        align="end"
        cover={false}
        class="w-6"
        popupClass={`rounded-(--radius) border border-border bg-popover p-1 shadow-lg transition ${instant}`}
        popupStyle={{ minWidth: props.width }}
        popupStartingClass="opacity-0 -translate-y-1 motion-reduce:translate-y-0"
        itemClass="rounded-(--radius-box) px-2 py-1 text-popover-foreground focus:bg-accent-hover selected:bg-accent"
        itemStyle={props.textStyle}
        trigger={
          <View focusable={false} class="flex-1 items-center justify-center">
            <Icon name="chevronDown" size={13} tone="muted-foreground" />
          </View>
        }
      />
    </View>
  );
}

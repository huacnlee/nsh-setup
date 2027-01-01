import { View, type TextStyle } from "nsh";
import { Select as BaseSelect } from "nsh/base";
import { Input } from "nsh-ui";
import type { FieldRef } from "./field";
import { Icon } from "./icon";
import { instant } from "./motion";
import { popup, trackList } from "./select";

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
  ref?: (node: FieldRef) => void;
  onFocus?: () => void;
  onChange: (value: string) => void;
  onSelectionChange?: (e: { start: number; end: number }) => void;
  onSelect: (index: number) => void;
  onKeyPress?: (e: { key: string }) => void;
  onOpen?: () => void;
  onSubmit?: () => void;
}) {
  return (
    <View
      class={`flex-1 flex-row items-stretch rounded-(--radius-control) border border-input  transition ${instant} focus-within:border-ring bg-input-background ${
        props.disabled ? "opacity-50" : ""
      }`}
    >
      <Input
        ref={(field) => props.ref?.(field)}
        variant="unstyled"
        testID={props.testID}
        accessibilityLabel={props.label}
        value={props.value}
        disabled={props.disabled}
        maxLength={props.maxLength || undefined}
        focusable={props.tabStop}
        autoCorrect={false}
        autoCapitalize="none"
        selectTextOnFocus
        onFocus={props.onFocus}
        onChange={(e) => props.onChange(e.value)}
        onSelectionChange={props.onSelectionChange}
        onKeyPress={props.onKeyPress}
        submitBehavior="submit"
        onSubmit={() => props.onSubmit?.()}
        class="h-full min-h-0 flex-1 py-0 ps-2 pe-0"
        style={props.textStyle}
      />
      <BaseSelect
        testID={props.testID && `${props.testID}-list`}
        items={props.items.map((title, index) => ({ value: String(index), title }))}
        value={props.index === null ? null : String(props.index)}
        disabled={props.disabled}
        accessibilityLabel={props.label}
        onOpenChange={(e) => {
          trackList(e.open);
          if (e.open) props.onOpen?.();
        }}
        onChange={(e) => e.value !== null && props.onSelect(Number(e.value))}
        {...popup}
        align="end"
        class="w-6"
        popupStyle={{ minWidth: props.width }}
        itemStyle={props.textStyle}
        trigger={
          <View focusable={false} class="flex-1 items-center justify-center">
            <Icon name="chevronDown" size={13} tone="select-icon-foreground" />
          </View>
        }
      />
    </View>
  );
}

import { Text, View, type TextStyle, type ViewRef } from "nsh";
import { Checkbox as BaseCheckbox, Radio as BaseRadio } from "nsh/base";
import { Icon } from "./icon";
import { fast, focusRing, instant } from "./motion";

export type CheckState = "off" | "on" | "mixed";

interface CheckProps {
  label: string;
  state: CheckState;
  disabled?: boolean;
  tabStop?: boolean;
  /** Whether the box is at the top of a text with several lines. */
  isTall?: boolean;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: ViewRef) => void;
  onFocus?: () => void;
  onChange: () => void;
}

const ROW = `flex-1 flex-row gap-2 rounded-(--radius-box) transition-opacity ${instant} disabled:opacity-45 ${focusRing}`;

function Label(props: CheckProps) {
  return (
    <Text class="shrink text-foreground" style={props.textStyle}>
      {props.label}
    </Text>
  );
}

/** A box that is checked or not. */
export function CheckBox(props: CheckProps) {
  return (
    <BaseCheckbox
      ref={props.ref}
      testID={props.testID}
      checked={props.state === "on"}
      indeterminate={props.state === "mixed"}
      disabled={props.disabled}
      focusable={props.tabStop}
      onFocusIn={props.onFocus}
      onChange={props.onChange}
      class={`group ${ROW} ${props.isTall ? "items-start" : "items-center"}`}
      indicatorClass={`size-[15px] items-center justify-center rounded-(--radius-box) border border-input bg-field transition-colors ${instant} group-hover:border-input-hover checked:border-primary checked:bg-primary indeterminate:border-primary indeterminate:bg-primary`}
      indicator={
        <View class={`scale-[0.6] opacity-0 transition ${fast} group-checked:scale-100 group-checked:opacity-100 group-indeterminate:scale-100 group-indeterminate:opacity-100`}>
          <Icon name={props.state === "mixed" ? "minus" : "check"} size={11} stroke={3.5} tone="primary-foreground" />
        </View>
      }
    >
      <Label {...props} />
    </BaseCheckbox>
  );
}

/** One of several choices. */
export function RadioButton(props: CheckProps) {
  return (
    <BaseRadio
      ref={props.ref}
      testID={props.testID}
      checked={props.state === "on"}
      disabled={props.disabled}
      focusable={props.tabStop}
      onFocusIn={props.onFocus}
      onChange={props.onChange}
      class={`group ${ROW} ${props.isTall ? "items-start" : "items-center"}`}
    >
      <View
        class={`size-[15px] items-center justify-center rounded-full border border-input bg-field transition-colors ${instant} group-hover:border-input-hover group-checked:border-primary group-checked:bg-primary`}
      >
        <View class={`size-[6px] scale-0 rounded-full bg-primary-foreground transition ${fast} group-checked:scale-100`} />
      </View>
      <Label {...props} />
    </BaseRadio>
  );
}

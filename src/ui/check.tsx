import { platform, Text, type TextStyle, type ViewRef } from "nsh";
import { Checkbox } from "nsh/base";
import { RadioGroup, RadioGroupItem } from "nsh-ui";
import { Icon } from "./icon";
import { instant } from "./motion";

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

/** The font of the preview on macOS sits higher in its line than Segoe UI. */
export const baseline = platform.os === "macos" ? "relative top-px" : "";
const label = `shrink font-normal ${baseline}`;

const row = (props: CheckProps) => `flex-1 gap-2 ${props.isTall ? "items-start" : "items-center"}`;

/** A box that is checked or not. That of nsh-ui has its mark as an SVG, for which Setup would have to be larger. */
export function CheckBox(props: CheckProps) {
  return (
    <Checkbox
      ref={props.ref}
      testID={props.testID}
      checked={props.state === "on"}
      indeterminate={props.state === "mixed"}
      disabled={props.disabled}
      focusable={props.tabStop}
      onFocusIn={props.onFocus}
      onChange={props.onChange}
      class={`group flex-row disabled:opacity-50 ${row(props)}`}
      indicatorClass={`size-(--checkbox-size-sm) shrink-0 items-center justify-center rounded-(--checkbox-radius) border border-checkbox-border bg-checkbox transition-colors ${instant} group-focus-visible:border-ring checked:border-checkbox-checked checked:bg-checkbox-checked indeterminate:border-checkbox-checked indeterminate:bg-checkbox-checked ${baseline} ${props.isTall ? "mt-0.5" : ""}`}
      indicator={
        <If when={props.state !== "off"}>
          <Icon name={props.state === "mixed" ? "minus" : "check"} size={11} stroke={3} tone="checkbox-checked-foreground" />
        </If>
      }
    >
      <Text class={`text-foreground ${label}`} style={props.textStyle}>
        {props.label}
      </Text>
    </Checkbox>
  );
}

/** One of several choices. The installer knows which belong together, so each is a group of its own here. */
export function RadioButton(props: CheckProps) {
  return (
    <RadioGroup
      size="sm"
      value={props.state === "on" ? "on" : null}
      disabled={props.disabled}
      onChange={props.onChange}
      class="flex-1"
    >
      <RadioGroupItem
        ref={props.ref}
        testID={props.testID}
        value="on"
        focusable={props.tabStop}
        onFocusIn={props.onFocus}
        class={row(props)}
        labelClass={label}
        labelStyle={props.textStyle}
      >
        {props.label}
      </RadioGroupItem>
    </RadioGroup>
  );
}

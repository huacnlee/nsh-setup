import { platform, type TextStyle, type ViewRef } from "nsh";
import { Checkbox, RadioGroup, RadioGroupItem } from "nsh-ui";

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

/** A box that is checked or not. */
export function CheckBox(props: CheckProps) {
  return (
    <Checkbox
      ref={(box) => props.ref?.(box.node)}
      testID={props.testID}
      size="sm"
      checked={props.state === "on"}
      indeterminate={props.state === "mixed"}
      disabled={props.disabled}
      focusable={props.tabStop}
      onFocusIn={props.onFocus}
      onChange={props.onChange}
      class={row(props)}
      labelClass={label}
      labelStyle={props.textStyle}
    >
      {props.label}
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

import type { InputRef, TextStyle } from "nsh";
import { Input } from "nsh/base";
import { instant } from "./motion";

/** A field for a line of text, or for more. */
export function Field(props: {
  value: string;
  multiline?: boolean;
  masked?: boolean;
  readOnly?: boolean;
  disabled?: boolean;
  tabStop?: boolean;
  maxLength?: number;
  /** What screen readers call it. */
  label?: string;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: InputRef) => void;
  onFocus?: () => void;
  onChange: (value: string) => void;
  onSubmit?: () => void;
}) {
  return (
    <Input
      ref={props.ref}
      testID={props.testID}
      accessibilityLabel={props.label}
      value={props.value}
      multiline={props.multiline}
      masked={props.masked}
      readonly={props.readOnly || props.disabled}
      maxLength={props.maxLength || undefined}
      focusable={props.tabStop}
      autoCorrect={false}
      spellCheck={false}
      autoCapitalize="none"
      selectTextOnFocus={!props.multiline}
      submitBehavior={props.multiline ? "newline" : "submit"}
      onFocus={props.onFocus}
      onChange={(e) => props.onChange(e.value)}
      onSubmit={() => props.onSubmit?.()}
      class={`flex-1 rounded-(--radius) border border-input px-2 text-foreground transition-colors ${instant} hover:border-input-hover focus:border-ring ${
        props.multiline ? "py-1.5" : ""
      } ${props.readOnly ? "bg-field-read-only" : "bg-field"} ${props.disabled ? "opacity-45" : ""}`}
      style={props.textStyle}
    />
  );
}

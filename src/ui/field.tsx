import type { TextStyle, ViewRef } from "nsh";
import { Input, Textarea } from "nsh-ui";

/** What a form does with a field. */
export interface FieldRef {
  readonly node: ViewRef;
  focus(): void;
  setSelection(start: number, end: number): void;
  /** Types a text in place of the selection. */
  insertText(text: string): void;
}

/** A field for a line of text, or for more. */
export function Field(props: {
  value: string;
  multiline?: boolean;
  masked?: boolean;
  readOnly?: boolean;
  disabled?: boolean;
  hasBorder?: boolean;
  tabStop?: boolean;
  maxLength?: number;
  /** What it shows while it is empty. */
  placeholder?: string | null;
  /** What screen readers call it. */
  label?: string;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: FieldRef) => void;
  onFocus?: () => void;
  onChange: (value: string) => void;
  onSelectionChange?: (e: { start: number; end: number }) => void;
  /** Before letters change the text. */
  onKeyPress?: (e: { key: string }) => void;
  onSubmit?: () => void;
}) {
  return (
    <If
      when={props.multiline}
      else={
        <Input
          ref={(field) => props.ref?.(field)}
          testID={props.testID}
          accessibilityLabel={props.label}
          placeholder={props.placeholder}
          variant={props.hasBorder === false ? "unstyled" : "default"}
          value={props.value}
          masked={props.masked}
          readonly={props.readOnly}
          disabled={props.disabled}
          maxLength={props.maxLength || undefined}
          focusable={props.tabStop}
          autoCorrect={false}
          autoCapitalize="none"
          selectTextOnFocus
          submitBehavior="submit"
          onFocus={props.onFocus}
          onChange={(e) => props.onChange(e.value)}
          onSelectionChange={props.onSelectionChange}
          onKeyPress={props.onKeyPress}
          onSubmit={() => props.onSubmit?.()}
          class={`size-full px-2 py-0 ${props.readOnly ? "bg-card text-foreground" : ""}`}
          style={props.textStyle}
        />
      }
    >
      <Textarea
        ref={(field) => props.ref?.(field)}
        testID={props.testID}
        accessibilityLabel={props.label}
          placeholder={props.placeholder}
        variant={props.hasBorder === false ? "unstyled" : "default"}
        value={props.value}
        readonly={props.readOnly}
        disabled={props.disabled}
        maxLength={props.maxLength || undefined}
        focusable={props.tabStop}
        autoCorrect={false}
        autoCapitalize="none"
        onFocus={props.onFocus}
        onChange={(e) => props.onChange(e.value)}
        onSelectionChange={props.onSelectionChange}
        onKeyPress={props.onKeyPress}
        class={`size-full min-h-0 px-3 py-2 rtl:ps-5 ${props.readOnly && props.hasBorder !== false ? "rounded-(--radius-card) border-transparent bg-card text-foreground" : ""}`}
        style={props.textStyle}
      />
    </If>
  );
}

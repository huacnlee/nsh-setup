import { Text, View, type JSX, type TextStyle, type ViewRef } from "nsh";
import { Button as BaseButton } from "nsh/base";
import { focusRing, instant } from "./motion";

/** A button. `primary` is the one that the Enter key presses, and `command` one with a title and a note. */
export function Button(props: {
  label: string;
  note?: string | null;
  variant?: "primary" | "secondary" | "command";
  disabled?: boolean;
  tabStop?: boolean;
  tooltip?: string;
  textStyle?: TextStyle;
  testID?: string;
  ref?: (node: ViewRef) => void;
  onFocus?: () => void;
  onPress: () => void;
}): JSX.Element {
  const look = () =>
    props.variant === "primary"
      ? "border-transparent bg-primary hover:bg-primary-hover active:bg-primary-pressed"
      : "border-input bg-button hover:bg-button-hover active:bg-button-pressed";
  const color = () => (props.variant === "primary" ? "text-primary-foreground" : "text-foreground");
  return (
    <BaseButton
      ref={props.ref}
      testID={props.testID}
      disabled={props.disabled}
      focusable={props.tabStop}
      tooltip={props.tooltip}
      onFocusIn={props.onFocus}
      onPress={props.onPress}
      class={`flex-1 justify-center rounded-(--radius) border px-2 transition ${instant} active:scale-[0.97] motion-reduce:active:scale-100 disabled:opacity-45 ${look()} ${focusRing} ${
        props.variant === "command" ? "items-start" : "items-center"
      }`}
    >
      <Text class={`truncate ${color()}`} style={props.textStyle}>
        {props.label}
      </Text>
      <If when={props.variant === "command" && !!props.note}>
        <Text class="text-muted-foreground" style={{ fontSize: props.textStyle?.fontSize }}>
          {props.note}
        </Text>
      </If>
    </BaseButton>
  );
}

/** A picture that is a button. */
export function PictureButton(props: {
  label?: string;
  disabled?: boolean;
  tabStop?: boolean;
  tooltip?: string;
  testID?: string;
  ref?: (node: ViewRef) => void;
  onFocus?: () => void;
  onPress: () => void;
  children: JSX.Element;
}) {
  return (
    <BaseButton
      ref={props.ref}
      testID={props.testID}
      accessibilityLabel={props.label}
      disabled={props.disabled}
      focusable={props.tabStop}
      tooltip={props.tooltip}
      onFocusIn={props.onFocus}
      onPress={props.onPress}
      class={`flex-1 rounded-(--radius) transition ${instant} hover:opacity-85 active:scale-[0.97] motion-reduce:active:scale-100 disabled:opacity-45 ${focusRing}`}
    >
      {props.children}
    </BaseButton>
  );
}

export type Lines = "box" | "top" | "bottom" | "left" | "right" | "none";

const LINES: Record<Lines, string> = {
  box: "border",
  top: "border-t",
  bottom: "border-b",
  left: "border-l",
  right: "border-r",
  none: "",
};

/** Lines between parts of a window, or around them. */
export function Line(props: { lines: Lines }) {
  return <View class={`size-full border-border ${LINES[props.lines]}`} />;
}

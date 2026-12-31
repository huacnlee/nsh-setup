// The title bar that the windows draw themselves. The system still moves the window and carries out its buttons.

import { platform, signal, Text, View } from "nsh";
import { TitleBar as BaseTitleBar } from "nsh/base";
import type { WindowControl } from "nsh/desktop";
import { Icon, type IconName } from "./icon";
import { fast } from "./motion";

/** As high as the one of Windows, so that windows are as large as those of Inno Setup. */
export const TITLE_BAR_HEIGHT = 32;

/** macOS keeps its own buttons. */
export const hasOwnControls = platform.os !== "macos";

function Control(props: { control: WindowControl; icon: IconName; label: string; disabled?: boolean }) {
  const isHovered = signal(false);
  const isClose = props.control === "close";
  const tone = () => (isClose && isHovered() ? "caption-close-foreground" : "muted-foreground");
  return (
    <View
      role="button"
      accessibilityLabel={props.label}
      accessibilityState={{ disabled: !!props.disabled }}
      desktop={props.disabled ? undefined : { windowControl: props.control }}
      class={`h-full w-[46px] items-center justify-center transition-colors ${fast} ${
        props.disabled ? "opacity-40" : isClose ? "hover:bg-caption-close" : "hover:bg-foreground/5 active:bg-foreground/10"
      }`}
      onMouseEnter={() => isHovered.set(!props.disabled)}
      onMouseLeave={() => isHovered.set(false)}
    >
      <Icon name={props.icon} size={14} tone={tone()} />
    </View>
  );
}

/** The bar with the title of a window, and its buttons. */
export function TitleBar(props: {
  title: string;
  isMaximized: boolean;
  canMinimize: boolean;
  canMaximize: boolean;
  canClose: boolean;
}) {
  return (
    <BaseTitleBar class="shrink-0" style={{ height: TITLE_BAR_HEIGHT }}>
      <View class="h-full flex-1 flex-row items-center">
        <Text class={`flex-1 truncate text-xs text-muted-foreground ${hasOwnControls ? "pl-4" : "pl-2 pr-4"}`}>{props.title}</Text>
        <If when={hasOwnControls}>
          <If when={props.canMinimize}>
            <Control control="minimize" icon="minus" label="Minimize" />
          </If>
          <If when={props.canMaximize}>
            <Control
              control="maximize"
              icon={props.isMaximized ? "restore" : "square"}
              label={props.isMaximized ? "Restore" : "Maximize"}
            />
          </If>
          <Control control="close" icon="x" label="Close" disabled={!props.canClose} />
        </If>
      </View>
    </BaseTitleBar>
  );
}

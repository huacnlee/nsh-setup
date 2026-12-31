import { Progress as BaseProgress } from "nsh/base";
import { base } from "./motion";

/** How far the work is. */
export function ProgressBar(props: {
  value: number;
  state?: "normal" | "paused" | "error";
  isEndless?: boolean;
  label?: string;
  testID?: string;
}) {
  const color = () =>
    props.state === "error" ? "bg-destructive" : props.state === "paused" ? "bg-warning" : "bg-primary";
  return (
    <BaseProgress
      testID={props.testID}
      value={props.value}
      indeterminate={props.isEndless}
      accessibilityLabel={props.label}
      class="flex-1 justify-center"
      trackClass="h-1.5 overflow-hidden rounded-full bg-track"
      indicatorClass={`h-1.5 rounded-full ${color()} ${
        props.isEndless ? "w-1/3 motion-safe:animate-pulse" : `transition-all ${base}`
      }`}
    />
  );
}

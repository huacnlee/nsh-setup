import { signal } from "nsh";
import { Progress } from "nsh-ui";

/** How far the work is. */
export function ProgressBar(props: {
  value: number;
  state?: "normal" | "paused" | "error";
  isEndless?: boolean;
  label?: string;
  testID?: string;
}) {
  const color = () => (props.state === "error" ? "bg-destructive" : props.state === "paused" ? "bg-warning" : "");
  // A new bar is drawn full before it gets its value, and would slide back from there. So it only moves once it has one.
  const moves = signal(false);
  requestAnimationFrame(() => requestAnimationFrame(() => moves.set(true)));
  return (
    <Progress
      testID={props.testID}
      value={props.value}
      indeterminate={props.isEndless}
      accessibilityLabel={props.label}
      class="flex-1 justify-center"
      trackClass="h-1.5"
      indicatorClass={color()}
      indicatorStyle={moves() ? undefined : { transitionDuration: 0 }}
    />
  );
}

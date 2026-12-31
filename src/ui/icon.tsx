// The icons of the app: Lucide's (https://lucide.dev, ISC License), written
// here as paths, so that Setup stays one file and needs nothing that reads SVG.

import { Canvas, Path2D, token, type Tokens } from "nsh";

/** The lines of each icon, on a square of 24. */
const ICONS = {
  check: "M20 6 9 17l-5-5",
  minus: "M5 12h14",
  chevronDown: "m6 9 6 6 6-6",
  chevronRight: "m9 18 6-6-6-6",
  folder: "M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z",
  group: "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1zM4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
  error: "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M15 9-6 6M9 9l6 6",
  x: "M18 6 6 18M6 6l12 12",
  square: "M5 5h14v14H5z",
  restore: "M4 9h11v11H4zM9 9V4h11v11h-5",
  disk: "M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0M10 12a2 2 0 1 0 4 0a2 2 0 1 0-4 0M6 12c0-1.7.7-3.2 1.8-4.2M18 12c0 1.7-.7 3.2-1.8 4.2",
} as const;

export type IconName = keyof typeof ICONS;

const SIDE = 24;

/** The names of the colors of the theme. */
type Tone = { [K in keyof Tokens]: Tokens[K] extends string ? K : never }[keyof Tokens];

/** An icon in a color of the theme. It says nothing to screen readers. */
export function Icon(props: { name: IconName; size: number; tone: Tone; stroke?: number }) {
  return (
    <Canvas
      style={{ width: props.size, height: props.size }}
      accessibilityElementsHidden
      draw={(cx, size) => {
        cx.scale(size.width / SIDE, size.height / SIDE);
        cx.lineWidth = props.stroke ?? 2;
        cx.lineCap = "round";
        cx.lineJoin = "round";
        cx.strokeStyle = token(props.tone);
        cx.stroke(new Path2D(ICONS[props.name]));
      }}
    />
  );
}

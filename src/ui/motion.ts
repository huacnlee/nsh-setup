// How things move. DESIGN.md says what moves.

import type { Easing } from "nsh";

/** A color or an opacity follows the pointer. */
export const instant = "duration-120 ease-out";

/** A mark or an arrow comes. */
export const fast = "duration-180 ease-out motion-reduce:duration-0";

/** The line around what has the keyboard, for what has no border. Nothing glows. */
export const focusRing = "focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring";

/** A page slides in. Most of the way is done within the first frames, so that nobody waits for it. */
export const PAGE_SLIDES: { duration: number; easing: Easing; distance: number } = {
  duration: 160,
  easing: [0.22, 1, 0.36, 1],
  distance: 40,
};

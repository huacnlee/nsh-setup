// How things move. DESIGN.md says what moves.

/** A color or an opacity follows the pointer. */
export const instant = "duration-120 ease-out";

/** A mark, an arrow or a page comes. */
export const fast = "duration-180 ease-out motion-reduce:duration-0";

/** The progress moves. */
export const base = "duration-240 ease-out motion-reduce:duration-0";

/** The ring around what has the keyboard. */
export const focusRing = "focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-ring";

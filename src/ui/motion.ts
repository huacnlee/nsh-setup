// How things move. DESIGN.md says what moves.

/** A color or an opacity follows the pointer. */
export const instant = "duration-120 ease-out";

/** A mark, an arrow or a page comes. */
export const fast = "duration-180 ease-out motion-reduce:duration-0";

/** The line around what has the keyboard, for what has no border. Nothing glows. */
export const focusRing = "focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-ring";

# The look of nsh-setup

The windows of an installer keep their layout: scripts know each control by its name and its coordinates, and users
know where each thing is. So this app draws controls where the installer puts them. What is new is the look, the
motion and the keyboard focus, and only those are decided here.

Targets: Windows 10 and later, in light and dark. macOS shows the preview only.

## Principles

- One thing stands out in each window: its default button.
- Pages lie on `surface`, the row of buttons on `background`. No other boxes or shadows.
- Controls are as large as the installer makes them (23 pt high at 96 dpi), so no control sets a height.
- Colors come from `theme.json`. A color that a script sets is data, and is drawn as it is.
- Texts come from the messages of the installer. The app has no words of its own.

## Tokens

| Token | Use |
| --- | --- |
| `background`, `surface` | The window, and the pages in it |
| `foreground`, `muted-foreground` | Texts, and those that explain |
| `primary` with `-hover`, `-pressed`, `-foreground` | The default button, marks, progress |
| `button` with `-hover`, `-pressed` | The other buttons |
| `field`, `field-read-only`, `input`, `input-hover` | Fields and their borders |
| `accent`, `accent-hover` | A selected row, and one below the pointer |
| `border`, `track` | Lines, and the rest of a progress bar |
| `ring` | The keyboard focus |
| `destructive`, `warning`, `folder`, `link` | Errors, a paused bar, folders, links |
| `--radius`, `--radius-box` | Buttons, fields and lists; check boxes and rows |

## Motion

| Token | Time | Use |
| --- | --- | --- |
| `instant` | 120 ms | Color and press |
| `fast` | 180 ms | A mark, an arrow, a page |
| `base` | 240 ms | Progress |

All ease out. With reduced motion, only colors change over time.

### Motion inventory

| Change | Motion | Tool |
| --- | --- | --- |
| A page opens | Fades in and rises 6 pt, `fast` | `createMotion` on the page |
| A button is hovered, pressed | Fill, `instant`; scale 0.97 while pressed | `transition` classes |
| A button is enabled or disabled | Opacity, `instant` | `transition` classes |
| A box is checked | The mark grows from 0.6 and fades in, `fast` | `transition` classes on the mark |
| A radio button is checked | The dot grows from 0, `fast` | `transition` classes on the dot |
| A field is hovered, focused | Border, `instant` | `transition-colors` |
| The progress moves | The bar's width, `base` | `transition-all` on the bar |
| Work without an end | A part of the bar pulses | `animate-pulse`; stands still with reduced motion |
| A folder opens | Its arrow turns by 90 degrees, `fast` | `transition-transform` |
| A list opens | Fades in and moves down 4 pt, `instant` | `popupStartingClass` |

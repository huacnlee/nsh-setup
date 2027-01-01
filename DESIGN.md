# The look of NSH Setup

The windows of an installer keep their layout: scripts know each control by its name and its coordinates, and users
know where each thing is. So this app draws controls where the installer puts them. What is new is the look, the
motion and the keyboard focus, and only those are decided here.

The controls are those of [nsh-ui](https://ui.nsh.dev), and so is their look. `src/ui` places them and adds what the
library does not have: lists of boxes, long texts, and folders.

Targets: Windows 10 and later, in light and dark. macOS shows the preview only.

## Principles

- The look is that of [Nex](https://github.com/huacnlee/nex): a cool gray ground, cards without borders, quiet buttons,
  and no color but those that warn. The default button, marks and progress are black, and white where the window is dark.
  Selected rows are gray. Each gray has the value that Nex has for it.
- The first and the last page are like the onboarding of Nex: a picture, a heading and a text below each other, in the
  middle. A tall `WizardImageFile` of the author stands at the left, as in Inno Setup.
- One thing stands out in each window: its default button.
- Windows are as large as those of Inno Setup. Each draws its own title bar, 32 high as the one of Windows, in the color
  of the window. macOS keeps its own buttons in it, for the preview.
- One grid: margins of 24 in the wizard and 16 in dialogs, controls 26 high, 8 between controls that belong together, 12 or more between groups. Titles,
  texts, fields and buttons share their left and right edges. The places are in `crates/setup-forms/src/layouts.rs`.
- A title is larger and bold, and what explains it is `fg-secondary`.
- Focus is a line of `ring` in place of the border, and nothing glows (`ring-width` is 0).
- A window is one surface, with a darker bar for the buttons. Lists and long texts are cards on it (`bg-card`, no
  border). Fields have a border, since they take text.
- Controls are as large as the installer makes them, so no control sets a height.
- Colors come from tokens, so that the theme of an installer's author reaches everything. A color that a script sets is
  data, and is drawn as it is.
- Texts come from the messages of the installer. The app has no words of its own.

## Tokens

`theme.json` has the base colors of nsh-ui, with the grays of Nex, a few of its component tokens, and these:

| Token | Use |
| --- | --- |
| `--radius-control`, `--radius-box`, `--radius-card` | Fields; rows; lists and long texts, all from `--radius` |
| `fg-secondary` | Texts that explain, and quiet icons |
| `field`, `menu-border` | The ground of fields; the edges of boxes and menus |
| `button-quiet`, `glass-hover`, `glass-pressed` and their kin | Quiet buttons; what the pointer is on |
| `footer` | The bar with the buttons |
| `caption-close`, `caption-close-foreground` | The close button of the title bar under the pointer |
| `link` | Links |

The other tokens of nsh-ui follow from the base colors. `files/Themes/default.json` lists them all.

## Motion

| Token | Time | Use |
| --- | --- | --- |
| `instant` | 120 ms | Color and press |
| `fast` | 180 ms | A mark, an arrow, a page |

All ease out. With reduced motion, only colors change over time.

### Motion inventory

| Change | Motion | Tool |
| --- | --- | --- |
| A page opens | Slides in by 40 pt and fades in, from the right with Next and from the left with Back, in 160 ms, most of it in the first frames. The first page is there at once | `createMotion` on the page |
| Buttons, boxes, fields, choices and the progress change | Those of nsh-ui | Its controls |
| A folder opens | Its arrow turns by 90 degrees, `fast` | `transition-transform` |
| A list opens | Fades in and moves down 4 pt, `instant` | `popupStartingClass` |

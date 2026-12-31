// The icons of the app: Lucide's (https://lucide.dev, ISC License), written
// here so that Setup stays one file.

import { Image, type Tokens } from "nsh";

const ICONS = {
  check: '<path d="M20 6 9 17l-5-5"/>',
  minus: '<path d="M5 12h14"/>',
  chevronDown: '<path d="m6 9 6 6 6-6"/>',
  chevronRight: '<path d="m9 18 6-6-6-6"/>',
  folder:
    '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
  group:
    '<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>',
  error: '<circle cx="12" cy="12" r="10"/><path d="m15 9-6 6"/><path d="m9 9 6 6"/>',
  disk: '<path d="M12 2a10 10 0 1 0 0 20 10 10 0 1 0 0-20"/><circle cx="12" cy="12" r="2"/><path d="M6 12c0-1.7.7-3.2 1.8-4.2"/><path d="M18 12c0 1.7-.7 3.2-1.8 4.2"/>',
} as const;

export type IconName = keyof typeof ICONS;

function source(name: IconName, stroke: number): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="${stroke}" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

/** An icon in a color of the theme. It says nothing to screen readers. */
export function Icon(props: { name: IconName; size: number; tone: keyof Tokens; stroke?: number }) {
  return (
    <Image
      src={source(props.name, props.stroke ?? 2)}
      class={`tint-${props.tone}`}
      style={{ width: props.size, height: props.size }}
      accessibilityElementsHidden
    />
  );
}

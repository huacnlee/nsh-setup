// Draws the pictures that links to the website show, public/og.png and public/og-zh-CN.png. Run it in website/:
//
//   node scripts/shared.mjs
//
// The Chinese text takes a font of this system.
import { chromium } from '@playwright/test';
import { readFileSync } from 'node:fs';

const data = (path, type) => `data:${type};base64,${readFileSync(path).toString('base64')}`;
const font = data('node_modules/@fontsource-variable/funnel-display/files/funnel-display-latin-wght-normal.woff2', 'font/woff2');
const mark = readFileSync('public/icon.svg', 'utf8');
const welcome = data('src/assets/wizard-welcome.webp', 'image/webp');
const pictures = [
  { file: 'og.png', lang: 'en', size: 66, headline: ['Keep your', 'Inno Setup script.', 'Replace the compiler.'], line: 'Modern Windows installers' },
  { file: 'og-zh-CN.png', lang: 'zh-CN', size: 60, headline: ['保留 Inno Setup 脚本，', '只换编译器。'], line: '制作现代的 Windows 安装程序' },
];

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1200, height: 630 } });
for (const { file, lang, size, headline, line } of pictures) {
  await page.setContent(`<html lang="${lang}"><style>
    @font-face { font-family: Display; src: url(${font}); font-weight: 300 800; }
    * { box-sizing: border-box; margin: 0; }
    body { position: relative; width: 1200px; height: 630px; overflow: hidden; padding: 64px; background: #fff; color: #000; font: 600 30px/1.3 Display, 'PingFang SC', 'Noto Sans CJK SC', sans-serif; }
    header { display: flex; align-items: center; gap: 16px; font-size: 34px; letter-spacing: -.02em; }
    svg { width: 68px; height: 68px; }
    h1 { position: absolute; left: 64px; bottom: 142px; font-size: ${size}px; font-weight: 600; line-height: ${lang === 'en' ? 1.05 : 1.2}; letter-spacing: ${lang === 'en' ? '-.035em' : '0'}; white-space: nowrap; }
    h1 span { display: block; }
    p { position: absolute; left: 64px; bottom: 64px; color: #686b72; font-weight: 400; letter-spacing: -.01em; }
    img { position: absolute; left: 768px; top: 92px; width: 640px; border-radius: 18px; box-shadow: 0 0 0 1px #00000014, 0 32px 72px -24px #00000059; }
  </style><header>${mark}NSH Setup</header><h1>${headline.map(text => `<span>${text}</span>`).join('')}</h1><p>${line}</p><img src="${welcome}"></html>`);
  await page.evaluate(() => Promise.all([document.fonts.ready, document.images[0].decode()]));
  await page.screenshot({ path: `public/${file}` });
}
await browser.close();

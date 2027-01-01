import { expect, test } from '@playwright/test';
import { ci, compile, compilers, copy, downloads, installers, nshPackage, parameters, released, releases, repo, script, silent, sponsors, theme, themeScript } from '../src/lib/copy';

const site = 'https://huacnlee.github.io/nsh-setup';
const languages = [
  { path: './', lang: 'en', address: `${site}/`, t: copy.en },
  { path: './zh-CN/', lang: 'zh-CN', address: `${site}/zh-CN/`, t: copy['zh-CN'] },
] as const;

for (const { path, lang, address, t } of languages) {
  test(`${lang}: loads without errors or requests to other hosts, and names its own address`, async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    page.on('console', message => { if (message.type() === 'error') errors.push(message.text()); });
    page.on('response', response => { if (response.status() >= 400) errors.push(response.url()); });
    page.on('request', request => { if (new URL(request.url()).hostname !== '127.0.0.1') errors.push(request.url()); });
    await page.goto(path);
    await expect(page.locator('html')).toHaveAttribute('lang', lang);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(t.headline.join(lang === 'en' ? ' ' : ''));
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', address);
    for (const name of ['og:image', 'twitter:image']) {
      const shared = await page.locator(`meta[property="${name}"], meta[name="${name}"]`).getAttribute('content');
      const answer = await page.request.get(new URL(shared!).pathname);
      expect(answer.ok(), shared!).toBe(true);
      const png = await answer.body();
      expect([png.readUInt32BE(16), png.readUInt32BE(20)]).toEqual([1200, 630]);
    }
    const pictures = page.locator('.windows img, #wizard img, .theme .themed');
    await expect(pictures).toHaveCount(6);
    for (const picture of await pictures.all()) {
      await picture.scrollIntoViewIfNeeded();
      await expect.poll(() => picture.evaluate((e: HTMLImageElement) => e.naturalWidth)).toBeGreaterThan(0);
    }
    expect(errors).toEqual([]);
  });

  test(`${lang}: says what state it is in, and offers what there is`, async ({ page }) => {
    await page.goto(path);
    await expect(page.getByRole('note')).toContainText(released ? t.warningReleased : t.warningUnreleased);
    const get = page.locator('#get');
    if (released) {
      for (const { file } of downloads) await expect(get.locator(`a[href="${releases}/latest/download/${file}"]`)).toBeVisible();
    } else {
      await expect(get.getByRole('link', { name: t.build })).toHaveAttribute('href', `${repo}/blob/main/CONTRIBUTING.md#build`);
      await expect(page.locator(`a[href^="${releases}"]`)).toHaveCount(0);
    }
  });

  test(`${lang}: asks for sponsors`, async ({ page }) => {
    await page.goto(path);
    await expect(page.locator('.sponsor')).toContainText(t.sponsorText);
    for (const name of [t.sponsor, t.sponsorButton]) {
      await expect(page.getByRole('link', { name, exact: true })).toHaveAttribute('href', sponsors);
      await expect(page.getByRole('link', { name, exact: true })).toBeVisible();
    }
  });

  test(`${lang}: the bar leads to GitHub, on a phone too`, async ({ page }) => {
    for (const width of [360, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(path);
      const link = page.locator('.bar').getByRole('link', { name: 'GitHub' });
      await expect(link).toBeVisible();
      await expect(link).toHaveAttribute('href', repo);
    }
  });

  test(`${lang}: links within the page and the site lead somewhere`, async ({ page }) => {
    await page.goto(path);
    const hrefs = await page.locator('a').evaluateAll(links => links.map(link => link.getAttribute('href')!));
    for (const href of new Set(hrefs)) {
      if (href.startsWith('#')) await expect(page.locator(href)).toHaveCount(1);
      else if (href.startsWith('/')) expect((await page.request.get(href)).ok(), href).toBe(true);
      else expect(href).toMatch(/^https:\/\//);
    }
  });

  test(`${lang}: nothing overflows from a phone to a desktop`, async ({ page }) => {
    for (const width of [360, 480, 768, 1000, 1120, 1440]) {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(path);
      expect(await page.evaluate(() => document.documentElement.scrollWidth), `${width}px`).toBeLessThanOrEqual(width);
      const wide = await page.evaluate(() => [...document.querySelectorAll('main :is(p, dd, li, h1, h2, th, td)')]
        .filter(e => e.scrollWidth > e.clientWidth + 1).map(e => e.textContent));
      expect(wide, `${width}px`).toEqual([]);
    }
  });
}

test('the languages link to each other', async ({ page }) => {
  await page.goto('./');
  await page.getByRole('link', { name: '中文', exact: true }).click();
  await expect(page).toHaveURL(/\/nsh-setup\/zh-CN\/$/);
  await page.getByRole('link', { name: 'English', exact: true }).click();
  await expect(page).toHaveURL(/\/nsh-setup\/$/);
});

test('every copy button copies its text', async ({ page }) => {
  await page.context().grantPermissions(['clipboard-read', 'clipboard-write']);
  await page.goto('./');
  const texts = { swap: `${compilers.nsh} ${parameters}`, silent, script, compile, ci, 'nsh-package': nshPackage, 'theme-script': themeScript, 'theme-json': theme,
    ...Object.fromEntries(installers.map(({ id, command }) => [id, command])) };
  await expect(page.locator('button[data-copy]')).toHaveCount(Object.keys(texts).length);
  for (const [id, text] of Object.entries(texts)) {
    const button = page.locator(`button[data-copy="${id}"]`);
    await button.click();
    await expect(button).toContainText('Copied');
    await expect(page.getByRole('status')).toHaveText('Copied');
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(text);
  }
});

test('a copy that fails says so', async ({ page }) => {
  await page.addInitScript(() => { navigator.clipboard.writeText = () => Promise.reject(new Error('denied')); });
  await page.goto('./');
  await page.locator('button[data-copy="script"]').click();
  await expect(page.getByRole('status')).toHaveText(copy.en.copyFailed);
});

test('the theme follows the system until it is chosen, and is remembered', async ({ page }) => {
  const root = page.locator('html');
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('./');
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await page.emulateMedia({ colorScheme: 'light' });
  await expect(root).toHaveAttribute('data-theme', 'light');
  const toggle = page.getByRole('button', { name: 'Dark mode' });
  await toggle.click();
  await expect(toggle).toHaveAttribute('aria-pressed', 'true');
  await page.goto('./zh-CN/');
  await expect(root).toHaveAttribute('data-theme', 'dark');
});

test('the keyboard reaches the content, and the navigation marks the section', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('./');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: copy.en.skip })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('#main')).toBeFocused();
  const link = page.locator('.sections').getByRole('link', { name: copy.en.differencesNav });
  await link.click();
  await expect(link).toHaveAttribute('aria-current', 'true');
  await expect(page.locator('.sections [aria-current]')).toHaveCount(1);
});

test('the pictures follow the chosen style', async ({ page }) => {
  await page.goto('./');
  const themed = page.locator('.theme .themed'), plain = page.locator('.theme .plain');
  await expect(themed).toHaveCount(2);
  for (const picture of await themed.all()) await expect(picture).toBeVisible();
  for (const picture of await plain.all()) await expect(picture).toBeHidden();
  await page.getByRole('radio', { name: 'Paperboat' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('radio', { name: copy.en.styleDefault })).toBeChecked();
  for (const picture of await themed.all()) await expect(picture).toBeHidden();
  for (const picture of await plain.all()) await expect(picture).toBeVisible();
});

test('the theme that is shown is valid', () => {
  expect(Object.keys(JSON.parse(theme).cssVars)).toEqual(['theme', 'light', 'dark']);
});

test('robots.txt and the sitemap name both pages', async ({ page }) => {
  expect(await (await page.request.get('/nsh-setup/robots.txt')).text()).toContain(`${site}/sitemap.xml`);
  const sitemap = await (await page.request.get('/nsh-setup/sitemap.xml')).text();
  for (const { address } of languages) expect(sitemap).toContain(`<loc>${address}</loc>`);
  for (const file of ['og.png', 'icon.png', 'icon.svg']) expect((await page.request.get(`/nsh-setup/${file}`)).ok()).toBe(true);
});

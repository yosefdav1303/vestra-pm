// Render semua layar vestra-design -> PNG 2x lewat Playwright.
// Pakai: node render.mjs [01 02 ...]
// Playwright dijalankan in-process (tanpa spawn+pipe) karena sandbox DSH
// memblokir Chrome yang dijalankan sebagai proses terpisah.

import { chromium } from 'file:///C:/Users/user/AppData/Roaming/npm/node_modules/playwright/index.mjs';
import { readdir, mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import os from 'node:os';

const here = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const pngDir = path.join(here, 'png');
await mkdir(pngDir, { recursive: true });

// Ukuran jendela per layar (CSS px)
const SIZES = {
  '00-index':        [1600, 1240],
  '01-overview':     [1440, 900],
  '02-scrum-drag':   [1440, 900],
  '03-task-detail':  [1440, 900],
  '04-backlog':      [1440, 900],
  '05-palette':      [1440, 900],
  '06-notes':        [1440, 900],
  '07-inbox':        [1440, 900],
  '08-notch-states': [1180, 1120],
  '09-notch-today':  [1280, 820],
  '10-notch-pages':  [960, 1180],
};

const pick = process.argv.slice(2);
const all = (await readdir(here))
  .filter((f) => f.endsWith('.html'))
  .sort();
const files = pick.length ? all.filter((f) => pick.some((p) => f.startsWith(p))) : all;

const browser = await chromium.launch({ channel: 'chromium' });
const errors = [];

for (const file of files) {
  const base = file.replace(/\.html$/, '');
  const [width, height] = SIZES[base] ?? [1440, 900];
  const ctx = await browser.newContext({
    viewport: { width, height },
    deviceScaleFactor: 2,
    colorScheme: 'dark',
  });
  const page = await ctx.newPage();
  page.on('console', (m) => { if (m.type() === 'error') errors.push(`${base}: ${m.text()}`); });
  page.on('pageerror', (e) => errors.push(`${base}: ${e.message}`));

  await page.goto('file:///' + path.join(here, file).replace(/\\/g, '/'), { waitUntil: 'load' });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(250);

  const out = path.join(pngDir, `${base}.png`);
  await page.screenshot({ path: out });
  const dims = await page.evaluate(() => ({
    w: document.documentElement.scrollWidth,
    h: document.documentElement.scrollHeight,
    sw: innerWidth,
    sh: innerHeight,
  }));
  console.log(`  ok  ${base.padEnd(18)} ${width}x${height}  scroll=${dims.w}x${dims.h}`);
  await ctx.close();
}

await browser.close();
await writeFile(path.join(here, 'png', '_render-log.txt'), errors.join('\n'), 'utf8');
if (errors.length) console.log(`\n${errors.length} console error:\n` + errors.join('\n'));
console.log(`\nSelesai -> ${pngDir}`);
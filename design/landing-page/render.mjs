// Render mockup landing page ke PNG lewat Chrome headless + CDP.
// Pakai: node render.mjs

import { writeFile, mkdir, mkdtemp, rm } from 'node:fs/promises';
import { spawn } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

const here = path.dirname(new URL(import.meta.url).pathname);
const htmlUrl = 'file://' + path.join(here, 'index.html');
const outDir = path.join(here, 'png');
await mkdir(outDir, { recursive: true });

const port = 9333;
const profile = await mkdtemp(path.join(os.tmpdir(), 'vestra-landing-render-'));
const chrome = spawn('google-chrome', [
  '--headless',
  '--disable-gpu',
  '--no-sandbox',
  '--hide-scrollbars',
  `--remote-debugging-port=${port}`,
  `--user-data-dir=${profile}`,
  'about:blank',
], { stdio: ['ignore', 'ignore', 'ignore'] });

async function waitForEndpoint() {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    try {
      return await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 150));
    }
  }
  throw new Error('Chrome CDP endpoint tidak siap');
}

function connect(url) {
  const ws = new WebSocket(url);
  let id = 0;
  const pending = new Map();
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result);
    }
  };
  const opened = new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = reject;
  });
  return {
    opened,
    close: () => ws.close(),
    send(method, params = {}) {
      const callId = ++id;
      ws.send(JSON.stringify({ id: callId, method, params }));
      return new Promise((resolve, reject) => pending.set(callId, { resolve, reject }));
    },
  };
}

const version = await waitForEndpoint();
const browser = connect(version.webSocketDebuggerUrl);
await browser.opened;

async function render({ name, width, initialHeight, scale, mobile }) {
  const { targetId } = await browser.send('Target.createTarget', { url: 'about:blank', background: false });
  await new Promise((resolve) => setTimeout(resolve, 120));
  const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const target = list.find((item) => item.id === targetId);
  if (!target) throw new Error(`Target ${name} tidak ditemukan`);
  const page = connect(target.webSocketDebuggerUrl);
  await page.opened;

  await page.send('Page.enable');
  await page.send('Runtime.enable');
  await page.send('Emulation.setDeviceMetricsOverride', { width, height: initialHeight, deviceScaleFactor: scale, mobile });
  await page.send('Page.navigate', { url: htmlUrl });
  await new Promise((resolve) => setTimeout(resolve, 1600));

  const measure = await page.send('Runtime.evaluate', {
    expression: 'Math.ceil(Math.max(document.documentElement.scrollHeight, document.body.scrollHeight))',
    returnByValue: true,
  });
  const height = measure.result.value;
  await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile });
  await new Promise((resolve) => setTimeout(resolve, 350));

  console.log(`${name}: measured ${width}x${height} css @${scale}x`);
  const shot = await page.send('Page.captureScreenshot', {
    format: 'png',
    fromSurface: true,
    captureBeyondViewport: false,
  });
  const out = path.join(outDir, `${name}.png`);
  await writeFile(out, Buffer.from(shot.data, 'base64'));
  console.log(`${name}: rendered -> ${out}`);

  await browser.send('Target.closeTarget', { targetId });
  page.close();
}

try {
  const pick = process.argv.slice(2);
  const screens = [
    { name: '01-landing-desktop', width: 1440, initialHeight: 1200, scale: 1.5, mobile: false },
    { name: '02-landing-mobile', width: 390, initialHeight: 1200, scale: 1, mobile: true },
  ].filter((screen) => !pick.length || pick.some((part) => screen.name.startsWith(part)));
  for (const screen of screens) await render(screen);
  console.log('Selesai');
} finally {
  try { await browser.send('Browser.close'); } catch {}
  browser.close();
  chrome.kill();
  await rm(profile, { recursive: true, force: true });
}

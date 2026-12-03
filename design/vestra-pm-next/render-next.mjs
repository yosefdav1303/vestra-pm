import { chromium } from 'file:///home/ubuntu/.npm/_npx/f0a362733743bae2/node_modules/playwright-core/index.mjs';
import { mkdir } from 'node:fs/promises';
import path from 'node:path';

const here = path.dirname(new URL(import.meta.url).pathname);
const outDir = path.join(here, 'png');
await mkdir(outDir, { recursive: true });
const files = process.argv.slice(2);
const sizes = {
  '01-notes-editor':[1440,940],
  '02-task-engine':[1440,940],
  '03-data-safety':[1440,940],
  '04-quick-capture-calendar':[1440,940],
  '05-ai-operator':[1440,940],
  '06-mobile-companion':[1280,940],
  '07-canvas-polish':[1440,940],
  '09-pm-rice-decision':[1440,940],
  '10-ba-traceability-uat':[1440,940],
  '11-multi-role-focus-backlinks':[1440,940],
  '12-doc-index-palette-export':[1440,940],
};
const browser = await chromium.launch({
  executablePath:'/opt/.devin/chrome/chrome/linux-156.0.8078.47/chrome-linux64/chrome',
  args:['--no-sandbox','--disable-dev-shm-usage']
});
for (const name of files) {
  const [w,h]=sizes[name]??[1440,940];
  const page=await (await browser.newContext({viewport:{width:w,height:h},deviceScaleFactor:1,colorScheme:'dark'})).newPage();
  await page.goto('file://'+path.join(here,`${name}.html`));
  await page.evaluate(()=>document.fonts.ready);
  await page.waitForTimeout(250);
  await page.screenshot({path:path.join(outDir,`${name}.png`)});
  console.log(`${name}.png ${w}x${h}`);
  await page.context().close();
}
await browser.close();

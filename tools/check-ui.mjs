import fs from "node:fs";
import vm from "node:vm";

const html = fs.readFileSync("legacy/index.html", "utf8");
const desktopRuntime = fs.readFileSync("legacy/desktop-runtime.js", "utf8");
const scripts = [...html.matchAll(/<script(?:\s[^>]*)?>([\s\S]*?)<\/script>/gi)]
  .map((match) => match[1])
  .filter(Boolean);

for (const script of scripts) vm.compileFunction(script);
vm.compileFunction(desktopRuntime);

const ids = [...html.matchAll(/\bid=["']([^"']+)["']/gi)].map(
  (match) => match[1],
);
const duplicates = ids.filter((id, index) => ids.indexOf(id) !== index);
const neutralTokens = [
  "--background:#09090b",
  "--foreground:#fafafa",
  "--primary:#fafafa",
  "--secondary:#27272a",
];
const navItems = [...html.matchAll(/data-nav="([^"]+)"/g)].map(
  (match) => match[1],
);
const runtimeRoutes = [
  "overview",
  "notes",
  "scrum",
  "files",
  "assistant",
  "inbox",
  "archive",
  "settings",
];

if (duplicates.length)
  throw new Error(`Duplicate ids: ${[...new Set(duplicates)].join(", ")}`);
if (!neutralTokens.every((token) => html.includes(token)))
  throw new Error("Neutral shadcn/ui dark tokens are incomplete");
if (!navItems.length || navItems.some((item) => !runtimeRoutes.includes(item)))
  throw new Error(`Unrouted sidebar item: ${navItems.join(", ")}`);
if (
  !desktopRuntime.includes("stopImmediatePropagation") ||
  !desktopRuntime.includes("runtime-page")
)
  throw new Error("Desktop navigation guard is missing");
if (!html.includes(".sidebar{background:#09090b!important"))
  throw new Error("Dark neutral sidebar override is missing");

console.log(
  `UI check passed: ${scripts.length} inline scripts plus desktop runtime, ${ids.length} unique ids, neutral shadcn/ui palette.`,
);

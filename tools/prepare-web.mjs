import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const web = path.join(root, "web");
const legacy = path.join(root, "legacy");

fs.mkdirSync(web, { recursive: true });

const run = (command, args) => {
  const result = spawnSync(command, args, {
    cwd: root,
    stdio: "inherit",
    shell: false,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) process.exit(result.status || 1);
};

// Renderer legacy dibekukan: CSS-nya disimpan sebagai snapshot di legacy/tailwind.css,
// jadi Tailwind v3 tidak perlu ikut terpasang di project ini.
fs.copyFileSync(
  path.join(legacy, "tailwind.css"),
  path.join(web, "tailwind.css"),
);
run(process.execPath, [
  path.join(root, "node_modules", "esbuild", "bin", "esbuild"),
  "tools/lucide-entry.mjs",
  "--bundle",
  "--format=iife",
  "--minify",
  "--outfile=web/lucide.js",
]);

const html = fs
  .readFileSync(path.join(legacy, "index.html"), "utf8")
  .replace(
    '<script src="https://cdn.tailwindcss.com"></script>',
    '<link rel="stylesheet" href="./tailwind.css" />',
  )
  .replace(
    '<script src="https://cdn.jsdelivr.net/npm/lucide@latest/dist/umd/lucide.min.js"></script>',
    '<script src="./lucide.js"></script>',
  )
  .replace(/\s*<link rel="preconnect"[^>]*>/g, "")
  .replace(/\s*<link href="https:\/\/fonts\.googleapis\.com[^>]*>/g, "");

fs.writeFileSync(path.join(web, "index.html"), html);
fs.copyFileSync(
  path.join(legacy, "desktop-runtime.js"),
  path.join(web, "desktop-runtime.js"),
);
console.log(`Prepared desktop renderer at ${web}`);

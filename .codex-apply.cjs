const fs = require("node:fs");
const { spawnSync } = require("node:child_process");
const patch = fs.readFileSync(process.argv[2], "utf8").replace(/^\uFEFF/, "");
const exe =
  "C:\\Users\\user\\AppData\\Local\\OpenAI\\Codex\\bin\\bffc5354119c8421\\codex.exe";
const result = spawnSync(exe, ["--codex-run-as-apply-patch", patch], {
  stdio: "inherit",
});
process.exit(result.status ?? 1);

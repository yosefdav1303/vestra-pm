import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const cli = path.join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");
const args = process.argv.slice(2);
const quote = (value) => `"${String(value).replaceAll('"', '""')}"`;

if (process.platform !== "win32") {
  process.exit(
    spawnSync(process.execPath, [cli, ...args], { cwd: root, stdio: "inherit" })
      .status ?? 1,
  );
}

const vsDevCmd = [
  process.env.VSDEVCMD,
  "C:\\BuildTools\\Common7\\Tools\\VsDevCmd.bat",
  "C:\\Program Files\\Microsoft Visual Studio\\2022\\BuildTools\\Common7\\Tools\\VsDevCmd.bat",
].find((candidate) => candidate && fs.existsSync(candidate));
const cargoBin = path.join(process.env.USERPROFILE || "", ".cargo", "bin");
const linker =
  "C:\\BuildTools\\VC\\Tools\\MSVC\\14.44.35207\\bin\\Hostx64\\x64\\link.exe";
const command = `${quote(process.execPath)} ${quote(cli)} ${args.map(quote).join(" ")}`;
const scriptPath = path.join(os.tmpdir(), `vestra-tauri-${process.pid}.cmd`);
const script = [
  "@echo off",
  ...(vsDevCmd
    ? [
        `call ${quote(vsDevCmd)} -arch=x64`,
        "if errorlevel 1 exit /b %errorlevel%",
        `set "PATH=${cargoBin};%PATH%"`,
      ]
    : []),
  ...(fs.existsSync(linker)
    ? [`set "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=${linker}"`]
    : []),
  command,
  "exit /b %errorlevel%",
].join("\r\n");
fs.writeFileSync(scriptPath, script);
const result = spawnSync(
  process.env.ComSpec || "cmd.exe",
  ["/d", "/c", scriptPath],
  { cwd: root, stdio: "inherit" },
);
fs.rmSync(scriptPath, { force: true });
if (result.error) throw result.error;
process.exit(result.status ?? 1);

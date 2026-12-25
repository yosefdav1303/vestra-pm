// Writes a fake connector the way npm would have written the real one.
import { copyFileSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** `whole` false leaves out the provider's own program, as a cut download does. */
export function put(home, name, version, about, whole = true) {
  const place = process.env.FAKE_AI ?? about.place;
  const claude = name.includes("claude");
  const modules = join(home, "node_modules");
  const [bin, fake] = [join(modules, ".bin"), join(modules, ".fake")];
  const program = join(modules, claude ? "@anthropic-ai/claude-agent-sdk-win32-x64" : "@openai/codex-win32-x64/vendor/any");
  for (const dir of [bin, fake, join(modules, name)]) mkdirSync(dir, { recursive: true });
  copyFileSync(join(dirname(fileURLToPath(import.meta.url)), "agent.mjs"), join(fake, "agent.mjs"));
  writeFileSync(join(fake, "fake.json"), JSON.stringify({ log: join(place, "asked.log"),
    signed: join(place, claude ? "claude-in" : "chatgpt-in"), ...about }));
  writeFileSync(join(modules, name, "package.json"), JSON.stringify({ name, version }));
  writeFileSync(join(bin, (claude ? "claude-agent-acp" : "codex-acp") + ".cmd"),
    '@node "%~dp0..\\.fake\\agent.mjs" %*\r\n');
  if (!whole) return;
  mkdirSync(program, { recursive: true });
  writeFileSync(join(program, claude ? "claude.exe" : "codex.exe"), "program");
}

// A stand-in for npm: "installs" the fake connector that plan.json describes for the asked release.
// `cut` counts how many downloads lose the provider's own program, which npm reports as success.
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { put } from "./place.mjs";

const args = process.argv.slice(2);
const asked = args.at(-1);
const at = asked.lastIndexOf("@");
const version = asked.slice(at + 1);
const file = join(process.env.FAKE_AI, "plan.json");
const plan = JSON.parse(readFileSync(file, "utf8"));
appendFileSync(join(process.env.FAKE_AI, "npm.log"), asked + "\n");
await new Promise((done) => setTimeout(done, plan.slow ?? 0));
if (plan.offline) {
  console.error("npm error code ENOTFOUND\nnpm error network request to registry failed\n    at a (b.js:1:1)");
  process.exit(1);
}
const cut = plan.cut > 0;
if (cut) writeFileSync(file, JSON.stringify({ ...plan, cut: plan.cut - 1 }));
put(args[args.indexOf("--prefix") + 1], asked.slice(0, at), version, plan[version] ?? plan.any, !cut);

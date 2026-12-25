// A stand-in for the ChatGPT and Claude connectors: JSON-RPC over stdio, no account, no network.
// `fake.json` beside it says which models it lists and which file means "signed in".
import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const fake = JSON.parse(readFileSync(join(here, "fake.json"), "utf8"));
if (fake.broken) {
  console.error("Error: Missing optional dependency\n    at Object.<anonymous> (file:///C:/agent.mjs:9:7)");
  process.exit(1);
}

const send = (message) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n");
const log = (line) => fake.log && appendFileSync(fake.log, JSON.stringify(line) + "\n");
const signedIn = () => existsSync(fake.signed);
const first = fake.current ?? fake.models[0];
let current = first;
let waiting = null;

// Every session starts on the connector's own model, whatever an earlier one was set to.
function session() {
  current = first;
  const listed = fake.options
    ? { configOptions: [{ id: "model", category: "model", currentValue: current,
        options: fake.models.map((id) => ({ value: id, name: id })) }] }
    : { models: { currentModelId: current,
        availableModels: fake.models.map((id) => ({ modelId: id, name: id })) } };
  return { sessionId: "s1", ...listed };
}

const answers = {
  initialize: () => ({ protocolVersion: 1, agentCapabilities: {} }),
  "session/set_model": ({ modelId }) => ((current = modelId), {}),
  "session/set_config_option": ({ value }) => ((current = value), {}),
};

for await (const line of createInterface({ input: process.stdin })) {
  const { id, method, params, result } = JSON.parse(line);
  if (!method) {
    // The answer to our own question: Vestra has shown the sign-in page.
    if (result?.action === "accept") {
      writeFileSync(fake.signed, "");
      send({ id: waiting, result: {} });
    } else {
      send({ id: waiting, error: { code: -32603, message: "Internal error" } });
    }
  } else if (method === "authenticate") {
    if (fake.login === "hang") continue;
    waiting = id;
    send({ id: 900, method: "elicitation/create",
      params: { mode: "url", url: "https://example.invalid/sign-in", message: "Sign in" } });
  } else if (method === "session/new") {
    if (signedIn()) send({ id, result: session() });
    else send({ id, error: { code: -32000, message: "Authentication required" } });
  } else if (method === "session/prompt") {
    log({ model: current });
    send({ method: "session/update", params: { sessionId: "s1", update: {
      sessionUpdate: "agent_message_chunk", content: { type: "text", text: `Answer from ${current}` } } } });
    send({ id, result: { stopReason: "end_turn" } });
  } else if (answers[method]) {
    send({ id, result: answers[method](params) });
  } else {
    send({ id, error: { code: -32601, message: "Unknown method" } });
  }
}

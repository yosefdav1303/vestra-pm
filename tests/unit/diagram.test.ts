import { describe, expect, it } from "vitest";
import {
  addNode,
  diagramText,
  NODE_H,
  parseDiagram,
  removeNode,
  wrapLabel,
} from "@/renderer/lib/diagram";

const answer = (value: unknown) =>
  `Here it is:\n\`\`\`json\n${JSON.stringify(value)}\n\`\`\``;

describe("parseDiagram", () => {
  it("reads fenced JSON and lays nodes out in layers", () => {
    const diagram = parseDiagram(
      answer({
        title: "Login",
        nodes: [
          { id: "a", label: "Start", shape: "ellipse" },
          { id: "b", label: "Valid?", shape: "diamond", color: "amber" },
          { id: "c", label: "Home" },
          { id: "d", label: "Error", shape: "hexagon", color: "neon" },
        ],
        edges: [
          { from: "a", to: "b" },
          { from: "b", to: "c", label: "yes" },
          { from: "b", to: "d", label: "no" },
        ],
      }),
      "fallback",
    );
    expect(diagram?.title).toBe("Login");
    const at = (id: string) => diagram?.nodes.find((node) => node.id === id);
    expect(at("a")?.y).toBe(0);
    expect(at("b")?.y).toBeGreaterThan(NODE_H);
    expect(at("c")?.y).toBe(at("d")?.y);
    expect(at("c")?.x).not.toBe(at("d")?.x);
    expect(at("d")).toMatchObject({ shape: "rounded", color: "zinc" });
    expect(diagram?.edges[1].label).toBe("yes");
  });

  it("survives loops, unknown edge ends and duplicate ids", () => {
    const diagram = parseDiagram(
      answer({
        nodes: [{ id: 1 }, { id: 2 }, { id: 2, label: "again" }],
        edges: [
          { from: 1, to: 2 },
          { from: 2, to: 1 },
          { from: 2, to: 9 },
          { from: 1, to: 1 },
        ],
      }),
      "My flow",
    );
    expect(diagram?.title).toBe("My flow");
    expect(diagram?.nodes.map((node) => node.label)).toEqual(["1", "2"]);
    expect(diagram?.edges).toHaveLength(3);
  });

  it("keeps a retry loop from pushing the earlier step below the decision", () => {
    const diagram = parseDiagram(
      answer({
        nodes: [{ id: "input" }, { id: "valid" }, { id: "done" }],
        edges: [
          { from: "input", to: "valid" },
          { from: "valid", to: "input", label: "retry" },
          { from: "valid", to: "done" },
        ],
      }),
      "x",
    );
    const y = (id: string) =>
      diagram?.nodes.find((node) => node.id === id)?.y ?? -1;
    expect(y("input")).toBe(0);
    expect(y("valid")).toBeGreaterThan(y("input"));
    expect(y("done")).toBeGreaterThan(y("valid"));
  });

  it("honors complete AI-chosen canvas coordinates", () => {
    const diagram = parseDiagram(
      answer({
        layout: "organic",
        nodes: [
          { id: "a", x: "120", y: 80 },
          { id: "b", x: 620, y: "300" },
        ],
        edges: [{ from: "a", to: "b" }],
      }),
      "x",
    );
    expect(diagram?.layout).toBe("organic");
    expect(diagram?.nodes.map((node) => [node.x, node.y])).toEqual([
      [120, 80],
      [620, 300],
    ]);
  });

  it("lays a radial mind map around its central topic", () => {
    const diagram = parseDiagram(
      answer({
        layout: "radial",
        nodes: [{ id: "center" }, { id: "a" }, { id: "b" }],
        edges: [
          { from: "center", to: "a" },
          { from: "center", to: "b" },
        ],
      }),
      "x",
    );
    const center = diagram?.nodes.find((node) => node.id === "center");
    const branch = diagram?.nodes.find((node) => node.id === "a");
    expect(center && branch).toBeTruthy();
    expect(
      Math.hypot(
        (branch?.x ?? 0) - (center?.x ?? 0),
        (branch?.y ?? 0) - (center?.y ?? 0),
      ),
    ).toBeGreaterThan(100);
  });

  it("rejects answers without a usable diagram", () => {
    expect(parseDiagram("Sorry, I cannot.", "x")).toBeNull();
    expect(parseDiagram('{"nodes": []}', "x")).toBeNull();
    expect(parseDiagram('{"nodes": [', "x")).toBeNull();
  });
});

describe("editing", () => {
  const base = parseDiagram(
    answer({
      nodes: [{ id: "n1" }, { id: "n2" }],
      edges: [{ from: "n1", to: "n2" }],
    }),
    "x",
  );
  if (!base) throw new Error("fixture");

  it("adds a step under the chosen node without overlapping", () => {
    const next = addNode(base, "n1");
    const added = next.nodes[2];
    expect(added.id).toBe("n3");
    expect(next.edges.at(-1)).toEqual({ from: "n1", to: "n3", label: "" });
    const clash = next.nodes
      .slice(0, 2)
      .some((node) => node.x === added.x && node.y === added.y);
    expect(clash).toBe(false);
  });

  it("writes the edited diagram as text", () => {
    expect(diagramText(removeNode(addNode(base, "n2"), "n1"))).toBe(
      "- n2\n- n3\n\n- n2 → n3",
    );
  });

  it("removing a node removes its arrows", () => {
    const next = removeNode(base, "n2");
    expect(next.nodes).toHaveLength(1);
    expect(next.edges).toHaveLength(0);
  });

  it("wraps long labels to three lines", () => {
    const lines = wrapLabel(
      "satu dua tiga empat lima enam tujuh delapan sembilan sepuluh sebelas duabelas tigabelas",
    );
    expect(lines).toHaveLength(3);
    expect(lines[2].endsWith("…")).toBe(true);
  });
});

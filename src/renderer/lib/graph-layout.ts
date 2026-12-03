export type GraphLayoutNode = {
  id: string | number;
  x: number;
  y: number;
  w: number;
  h: number;
};

export type GraphLayoutEdge = {
  from: string | number;
  to: string | number;
};

/**
 * Layout berlapis ala dagre/ELK (Sugiyama) yang disederhanakan: topological
 * layering menentukan baris, simpul dalam satu baris diratakan, lalu setiap
 * baris diberi ruang tetap. Orientasi atas→bawah dipilih supaya proses panjang
 * tidak menjadi strip horizontal yang sulit dibaca.
 */
export function layeredGraphLayout(
  nodes: GraphLayoutNode[],
  edges: GraphLayoutEdge[],
  gapX = 64,
  gapY = 88,
): Map<string, { x: number; y: number }> {
  const key = (id: string | number) => String(id);
  const items = nodes.filter((item) => item.w > 0 && item.h > 0);
  const result = new Map<string, { x: number; y: number }>();
  if (!items.length) return result;

  const known = new Set(items.map((item) => key(item.id)));
  const cleanEdges = edges.filter(
    (edge) =>
      known.has(key(edge.from)) &&
      known.has(key(edge.to)) &&
      key(edge.from) !== key(edge.to),
  );
  const outgoing = new Map<string, string[]>();
  const indegree = new Map<string, number>();
  for (const item of items) indegree.set(key(item.id), 0);
  const seen = new Set<string>();
  for (const edge of cleanEdges) {
    const from = key(edge.from);
    const to = key(edge.to);
    const pair = `${from}->${to}`;
    if (seen.has(pair)) continue;
    seen.add(pair);
    outgoing.set(from, [...(outgoing.get(from) ?? []), to]);
    indegree.set(to, (indegree.get(to) ?? 0) + 1);
  }

  const byPosition = (a: GraphLayoutNode, b: GraphLayoutNode) =>
    a.y - b.y || a.x - b.x;
  const queue = items
    .filter((item) => (indegree.get(key(item.id)) ?? 0) === 0)
    .sort(byPosition)
    .map((item) => key(item.id));
  const order: string[] = [];
  const queued = new Set(queue);
  while (queue.length) {
    const id = queue.shift() as string;
    order.push(id);
    for (const to of outgoing.get(id) ?? []) {
      indegree.set(to, (indegree.get(to) ?? 0) - 1);
      if ((indegree.get(to) ?? 0) <= 0 && !queued.has(to)) {
        queued.add(to);
        queue.push(to);
      }
    }
  }
  // Node di cycle tidak pernah mencapai indegree nol; tetap masukkan agar
  // diagram ber-cycle tetap ditata, dengan edge balik diabaikan untuk layer.
  for (const item of [...items].sort(byPosition)) {
    const id = key(item.id);
    if (!queued.has(id)) order.push(id);
  }

  const depth = new Map(order.map((id) => [id, 0]));
  const orderIndex = new Map(order.map((id, index) => [id, index]));
  for (const id of order) {
    for (const to of outgoing.get(id) ?? []) {
      // Back edge pada feedback loop tidak boleh menarik node yang sudah
      // diproses ke bawah successor-nya; edge itu tetap digambar sebagai loop.
      if ((orderIndex.get(to) ?? -1) <= (orderIndex.get(id) ?? -1)) continue;
      depth.set(to, Math.max(depth.get(to) ?? 0, (depth.get(id) ?? 0) + 1));
    }
  }

  const rows = new Map<number, GraphLayoutNode[]>();
  for (const item of items) {
    const layer = depth.get(key(item.id)) ?? 0;
    rows.set(layer, [...(rows.get(layer) ?? []), item]);
  }
  const orderedRows = [...rows.entries()].sort((a, b) => a[0] - b[0]);

  // Barycenter ringan: setelah pass pertama, urutkan anak berdasarkan posisi
  // rata-rata parent agar cabang tidak saling silang tanpa perlu library besar.
  const centers = new Map<string, number>();
  for (const [, row] of orderedRows) {
    row.sort((a, b) => {
      const parents = (id: string) =>
        cleanEdges
          .filter((edge) => key(edge.to) === id)
          .map((edge) => centers.get(key(edge.from)))
          .filter((value): value is number => value !== undefined);
      const score = (item: GraphLayoutNode) => {
        const values = parents(key(item.id));
        return values.length
          ? values.reduce((sum, value) => sum + value, 0) / values.length
          : item.x;
      };
      return score(a) - score(b) || a.y - b.y || a.x - b.x;
    });
    let cursor = 0;
    for (const item of row) {
      centers.set(key(item.id), cursor + item.w / 2);
      cursor += item.w + gapX;
    }
  }

  const metrics = orderedRows.map(([, row]) => {
    const width =
      row.reduce((sum, item) => sum + item.w, 0) +
      Math.max(0, row.length - 1) * gapX;
    const height = Math.max(...row.map((item) => item.h));
    return { row, width, height };
  });
  const maxWidth = Math.max(...metrics.map((item) => item.width));
  const originX = Math.min(...items.map((item) => item.x));
  const originY = Math.min(...items.map((item) => item.y));
  let y = originY;
  for (const metric of metrics) {
    let x = originX + (maxWidth - metric.width) / 2;
    for (const item of metric.row) {
      result.set(key(item.id), {
        x: Math.round(x),
        y: Math.round(y + (metric.height - item.h) / 2),
      });
      x += item.w + gapX;
    }
    y += metric.height + gapY;
  }
  return result;
}

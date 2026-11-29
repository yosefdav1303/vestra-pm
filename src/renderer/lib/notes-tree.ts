export type TreeNote = {
  id: number;
  title: string;
  parentId: number | null;
  updatedAt: number;
};

/**
 * Urutan depth-first untuk daftar note. Note yang induknya tidak ada di
 * daftar (diarsipkan atau di Sampah) tampil sebagai akar, jadi tidak ada
 * note yang tersembunyi hanya karena induknya hilang.
 */
export function noteTree<T extends TreeNote>(
  notes: T[],
): Array<{ note: T; depth: number }> {
  const ids = new Set(notes.map((note) => note.id));
  const children = new Map<number | null, T[]>();
  for (const note of notes) {
    const key =
      note.parentId !== null && ids.has(note.parentId) ? note.parentId : null;
    const list = children.get(key);
    if (list) list.push(note);
    else children.set(key, [note]);
  }
  for (const list of children.values()) {
    list.sort((a, b) => b.updatedAt - a.updatedAt || b.id - a.id);
  }

  const out: Array<{ note: T; depth: number }> = [];
  const seen = new Set<number>();
  const walk = (parent: number | null, depth: number) => {
    for (const note of children.get(parent) ?? []) {
      if (seen.has(note.id)) continue;
      seen.add(note.id);
      out.push({ note, depth });
      walk(note.id, depth + 1);
    }
  };
  walk(null, 0);
  // Siklus tidak bisa dibuat lewat backend, tetapi data rusak tetap tampil.
  for (const note of notes) {
    if (!seen.has(note.id)) out.push({ note, depth: 0 });
  }
  return out;
}

/** Rantai induk dari akar sampai induk langsung. */
export function noteAncestors<T extends TreeNote>(notes: T[], id: number): T[] {
  const byId = new Map(notes.map((note) => [note.id, note]));
  const chain: T[] = [];
  const seen = new Set<number>([id]);
  let cursor = byId.get(id)?.parentId ?? null;
  while (cursor !== null && !seen.has(cursor)) {
    const parent = byId.get(cursor);
    if (!parent) break;
    seen.add(cursor);
    chain.unshift(parent);
    cursor = parent.parentId;
  }
  return chain;
}

export function noteDescendantIds(notes: TreeNote[], id: number): Set<number> {
  const out = new Set<number>();
  let grew = true;
  while (grew) {
    grew = false;
    for (const note of notes) {
      if (
        note.parentId !== null &&
        !out.has(note.id) &&
        note.id !== id &&
        (note.parentId === id || out.has(note.parentId))
      ) {
        out.add(note.id);
        grew = true;
      }
    }
  }
  return out;
}

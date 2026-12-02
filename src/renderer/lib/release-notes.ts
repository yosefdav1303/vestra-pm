export type ReleaseNoteSection = {
  title: string;
  items: string[];
};

function inlineText(text: string): string {
  return text
    .replace(/!\[[^\]]*\]\([^)]*\)/g, "")
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/__([^_]+)__/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .trim();
}

/**
 * Catatan GitHub Releases umumnya Markdown. Updates menampilkannya sebagai
 * bagian + bullet yang rapi, bukan teks mentah dengan pagar/heading Markdown.
 */
export function parseReleaseNotes(markdown: string): ReleaseNoteSection[] {
  const sections: ReleaseNoteSection[] = [];
  let current: ReleaseNoteSection | null = null;
  const ensure = () => {
    if (!current) {
      current = { title: "Highlights", items: [] };
      sections.push(current);
    }
    return current;
  };

  let fenceLength = 0;
  for (const raw of markdown.split(/\r?\n/)) {
    const line = raw.trim();
    const fence = /^(```+)/.exec(line);
    if (fence) {
      if (fenceLength === 0) fenceLength = fence[1].length;
      else if (fence[1].length >= fenceLength) fenceLength = 0;
      continue;
    }
    if (fenceLength > 0 || !line || /^---+$/.test(line)) continue;
    const heading = /^(#{1,6})\s+(.+)$/.exec(line);
    if (heading) {
      current = { title: inlineText(heading[2]) || "Highlights", items: [] };
      sections.push(current);
      continue;
    }
    const bullet = /^(?:[-*+]|\d+[.)])\s+(.+)$/.exec(line);
    const text = inlineText(bullet?.[1] ?? line);
    if (!text) continue;
    ensure().items.push(text);
  }
  return sections.filter(
    (section, index) =>
      section.items.length > 0 ||
      (index === 0 && sections.every((item) => item.items.length === 0)),
  );
}

export type NoteTemplate = {
  id: string;
  name: string;
  description: string;
  folder: string;
  tags: string;
  body: string;
  builtin: boolean;
};

const STORAGE_KEY = "vestra.templates";

export const BUILTIN_TEMPLATES: NoteTemplate[] = [
  {
    id: "meeting",
    name: "Notulen rapat",
    description: "Agenda, keputusan, dan tindak lanjut.",
    folder: "Work",
    tags: "rapat",
    body: "## Agenda\n- \n\n## Keputusan\n- \n\n## Tindak lanjut\n- [ ] ",
    builtin: true,
  },
  {
    id: "daily",
    name: "Jurnal harian",
    description: "Tiga prioritas, catatan, dan refleksi.",
    folder: "Personal",
    tags: "jurnal",
    body: "## Prioritas hari ini\n- [ ] \n- [ ] \n- [ ] \n\n## Catatan\n\n\n## Refleksi\n",
    builtin: true,
  },
  {
    id: "prd",
    name: "Spesifikasi fitur",
    description: "Masalah, tujuan, cakupan, dan kriteria selesai.",
    folder: "Work",
    tags: "spec",
    body: "## Masalah\n\n\n## Tujuan\n- \n\n## Di luar cakupan\n- \n\n## Kriteria selesai\n- [ ] ",
    builtin: true,
  },
  {
    id: "retro",
    name: "Retrospektif sprint",
    description: "Yang berjalan baik, yang tidak, dan aksi.",
    folder: "Work",
    tags: "retro",
    body: "## Berjalan baik\n- \n\n## Perlu diperbaiki\n- \n\n## Aksi sprint berikutnya\n- [ ] ",
    builtin: true,
  },
  {
    id: "research",
    name: "Catatan riset",
    description: "Pertanyaan, sumber, temuan, dan kesimpulan.",
    folder: "Research",
    tags: "riset",
    body: "## Pertanyaan\n\n\n## Sumber\n- \n\n## Temuan\n- \n\n## Kesimpulan\n",
    builtin: true,
  },
  {
    id: "checklist",
    name: "Checklist rilis",
    description: "Langkah sebelum dan sesudah rilis.",
    folder: "Work",
    tags: "rilis",
    body: "## Sebelum rilis\n- [ ] Tes lulus\n- [ ] Changelog ditulis\n- [ ] Backup workspace\n\n## Sesudah rilis\n- [ ] Pantau error\n- [ ] Umumkan",
    builtin: true,
  },
];

export function parseCustomTemplates(raw: string | null): NoteTemplate[] {
  if (!raw) return [];
  try {
    const value: unknown = JSON.parse(raw);
    if (!Array.isArray(value)) return [];
    return value.flatMap((item) => {
      if (typeof item !== "object" || item === null) return [];
      const record = item as Record<string, unknown>;
      if (typeof record.id !== "string" || typeof record.name !== "string") {
        return [];
      }
      return [
        {
          id: record.id,
          name: record.name,
          description:
            typeof record.description === "string" ? record.description : "",
          folder: typeof record.folder === "string" ? record.folder : "Work",
          tags: typeof record.tags === "string" ? record.tags : "",
          body: typeof record.body === "string" ? record.body : "",
          builtin: false,
        },
      ];
    });
  } catch {
    return [];
  }
}

export function loadCustomTemplates(): NoteTemplate[] {
  try {
    return parseCustomTemplates(localStorage.getItem(STORAGE_KEY));
  } catch {
    return [];
  }
}

export function saveCustomTemplates(templates: NoteTemplate[]): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(templates));
}

export function findTemplate(id: string): NoteTemplate | undefined {
  return [...BUILTIN_TEMPLATES, ...loadCustomTemplates()].find(
    (template) => template.id === id,
  );
}

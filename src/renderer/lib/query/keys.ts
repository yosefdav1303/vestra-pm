/**
 * Satu sumber query key. Semua invalidasi memakai konstanta ini supaya
 * tidak ada key yang salah ketik dan diam-diam tidak menyegarkan data.
 */
export const queryKeys = {
  workspace: ["workspace"] as const,
  notes: ["notes"] as const,
  note: (id: number) => ["notes", id] as const,
  noteBacklinks: (id: number) => ["notes", id, "backlinks"] as const,
  tasks: ["tasks"] as const,
  projects: ["projects"] as const,
  sprints: ["sprints"] as const,
  files: ["files"] as const,
  filePreview: (id: number) => ["files", id, "preview"] as const,
  provider: ["provider"] as const,
  search: (term: string) => ["search", term] as const,
};

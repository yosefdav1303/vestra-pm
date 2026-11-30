import { t } from "@/renderer/lib/i18n";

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
    name: t("Meeting notes"),
    description: t("Agenda, decisions, and follow-ups."),
    folder: "Work",
    tags: "rapat",
    body: t("## Agenda\n- \n\n## Decisions\n- \n\n## Follow-ups\n- [ ] "),
    builtin: true,
  },
  {
    id: "daily",
    name: t("Daily journal"),
    description: t("Three priorities, notes, and reflection."),
    folder: "Personal",
    tags: "jurnal",
    body: t(
      "## Today's priorities\n- [ ] \n- [ ] \n- [ ] \n\n## Notes\n\n\n## Reflection\n",
    ),
    builtin: true,
  },
  {
    id: "prd",
    name: t("Feature spec"),
    description: t("Problem, goals, scope, and done criteria."),
    folder: "Work",
    tags: "spec",
    body: t(
      "## Problem\n\n\n## Goals\n- \n\n## Out of scope\n- \n\n## Done criteria\n- [ ] ",
    ),
    builtin: true,
  },
  {
    id: "retro",
    name: t("Sprint retrospective"),
    description: t("What went well, what didn't, and actions."),
    folder: "Work",
    tags: "retro",
    body: t(
      "## Went well\n- \n\n## Needs improvement\n- \n\n## Next sprint actions\n- [ ] ",
    ),
    builtin: true,
  },
  {
    id: "research",
    name: t("Research notes"),
    description: t("Questions, sources, findings, and conclusions."),
    folder: "Research",
    tags: "riset",
    body: t(
      "## Questions\n\n\n## Sources\n- \n\n## Findings\n- \n\n## Conclusions\n",
    ),
    builtin: true,
  },
  {
    id: "checklist",
    name: t("Release checklist"),
    description: t("Steps before and after a release."),
    folder: "Work",
    tags: "rilis",
    body: t(
      "## Before release\n- [ ] Tests pass\n- [ ] Changelog written\n- [ ] Workspace backed up\n\n## After release\n- [ ] Watch for errors\n- [ ] Announce",
    ),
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

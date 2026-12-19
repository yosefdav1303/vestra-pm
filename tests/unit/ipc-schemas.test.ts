import { describe, expect, it } from "vitest";
import {
  clipboardImageSchema,
  fileAssetSchema,
  noteSchema,
  providerSettingsSchema,
  searchHitSchema,
  sprintSchema,
  taskSchema,
  workspaceStatusSchema,
} from "@/renderer/lib/ipc/schemas";

describe("workspaceStatusSchema", () => {
  it("memetakan snake_case Rust ke camelCase", () => {
    const parsed = workspaceStatusSchema.parse({
      root: "C:\\Vestra",
      database: "C:\\Vestra\\workspace.db",
      folders: ["Notes", "Files"],
      schema_version: 3,
      has_provider: true,
    });

    expect(parsed).toEqual({
      root: "C:\\Vestra",
      database: "C:\\Vestra\\workspace.db",
      folders: ["Notes", "Files"],
      schemaVersion: 3,
      hasProvider: true,
      customRoot: false,
    });
  });

  it("menolak versi skema yang bukan bilangan bulat", () => {
    expect(() =>
      workspaceStatusSchema.parse({
        root: "x",
        database: "y",
        folders: [],
        schema_version: 3.5,
        has_provider: false,
      }),
    ).toThrow();
  });
});

describe("noteSchema", () => {
  it("mengubah updated_at menjadi updatedAt", () => {
    const parsed = noteSchema.parse({
      id: 7,
      title: "Rencana",
      folder: "Notes",
      tags: "plan,ux",
      body: "Isi",
      updated_at: 1_700_000_000,
      parent_id: 3,
      favorite: true,
      deleted_at: null,
    });

    expect(parsed.parentId).toBe(3);
    expect(parsed.favorite).toBe(true);
    expect(parsed.deletedAt).toBeNull();
    expect(parsed.updatedAt).toBe(1_700_000_000);
    expect(parsed).not.toHaveProperty("updated_at");
  });
});

describe("taskSchema", () => {
  const wireTask = {
    id: 12,
    title: "Map onboarding",
    description: "",
    status: "in_progress",
    priority: "high",
    project_id: 2,
    sprint_id: null,
    needs_triage: false,
    updated_at: 1_700_000_100,
    due_date: null,
    owner: "",
    estimate: "",
    requirement: "",
    completed_at: null,
  };

  it("memetakan relasi dan status task", () => {
    const parsed = taskSchema.parse(wireTask);

    expect(parsed).toEqual({
      id: 12,
      title: "Map onboarding",
      description: "",
      status: "in_progress",
      priority: "high",
      projectId: 2,
      sprintId: null,
      needsTriage: false,
      updatedAt: 1_700_000_100,
      dueDate: null,
      owner: "",
      estimate: "",
      requirement: "",
      completedAt: null,
      startDate: null,
      parentId: null,
      recurrence: "",
      dependsOn: [],
      customFields: {},
      recurringParentId: null,
      recurrenceAnchor: null,
      deletedAt: null,
    });
  });

  it("menolak status yang tidak dikenal backend", () => {
    expect(taskSchema.parse({ ...wireTask, status: "review" }).status).toBe(
      "review",
    );
    expect(() => taskSchema.parse({ ...wireTask, status: "paused" })).toThrow();
  });

  it("membiarkan priority bebas karena backend tidak memvalidasinya", () => {
    expect(taskSchema.parse({ ...wireTask, priority: "p0" }).priority).toBe(
      "p0",
    );
  });
});

describe("sprintSchema", () => {
  it("menerima project_id null untuk sprint lintas project", () => {
    const parsed = sprintSchema.parse({
      id: 3,
      project_id: null,
      name: "Sprint 24",
      goal: "Stabilkan onboarding",
      status: "active",
      updated_at: 1_700_000_200,
      starts_at: 1_700_000_000,
      ends_at: null,
    });

    expect(parsed.startsAt).toBe(1_700_000_000);
    expect(parsed.endsAt).toBeNull();
    expect(parsed.projectId).toBeNull();
  });
});

describe("fileAssetSchema", () => {
  it("memetakan metadata file ke bentuk camelCase", () => {
    const parsed = fileAssetSchema.parse({
      id: 5,
      name: "brief.pdf",
      relative_path: "Files/brief.pdf",
      mime_type: "application/pdf",
      size_bytes: 2048,
      folder: "Files",
      preview_status: "ready",
      index_status: "pending",
      availability: "available",
      updated_at: 1_700_000_300,
      external_path: "D:\\SMARTFX\\brief.pdf",
    });

    expect(parsed.relativePath).toBe("Files/brief.pdf");
    expect(parsed.externalPath).toBe("D:\\SMARTFX\\brief.pdf");
    expect(parsed.sizeBytes).toBe(2048);
    expect(parsed.previewStatus).toBe("ready");
  });
});

describe("clipboardImageSchema", () => {
  it("memetakan gambar clipboard Rust ke bentuk camelCase", () => {
    const parsed = clipboardImageSchema.parse({
      name: "screenshot.png",
      mime_type: "image/png",
      bytes: [137, 80, 78, 71],
    });

    expect(parsed).toEqual({
      name: "screenshot.png",
      mimeType: "image/png",
      bytes: [137, 80, 78, 71],
    });
  });

  it("menolak byte di luar rentang", () => {
    expect(() =>
      clipboardImageSchema.parse({
        name: "screenshot.png",
        mime_type: "image/png",
        bytes: [256],
      }),
    ).toThrow();
  });
});

describe("providerSettingsSchema", () => {
  it("menerima empat provider yang didukung backend", () => {
    for (const kind of ["openai", "anthropic", "google", "ollama"]) {
      expect(
        providerSettingsSchema.parse({
          kind,
          name: "Provider",
          model: "model",
          url: "http://localhost",
        }).kind,
      ).toBe(kind);
    }
  });

  it("menolak provider di luar daftar", () => {
    expect(() =>
      providerSettingsSchema.parse({
        kind: "mistral",
        name: "x",
        model: "y",
        url: "z",
      }),
    ).toThrow();
  });
});

describe("searchHitSchema", () => {
  it("memetakan entity_type ke entityType", () => {
    const parsed = searchHitSchema.parse({
      entity_type: "task",
      id: 9,
      title: "Triage inbox",
      snippet: "…butuh project…",
    });

    expect(parsed.entityType).toBe("task");
    expect(parsed).not.toHaveProperty("entity_type");
  });

  it("hanya menerima empat jenis entity", () => {
    expect(() =>
      searchHitSchema.parse({
        entity_type: "sprint",
        id: 1,
        title: "x",
        snippet: "y",
      }),
    ).toThrow();
  });
});

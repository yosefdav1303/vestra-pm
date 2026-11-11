(async () => {
  const db = {
    notes: [
      { id: 1, title: "Weekly team rituals", body: "A small ritual can make a busy week feel intentional.", folder: "Work", tags: "ritual", updated_at: new Date().toISOString() },
      { id: 2, title: "Reading queue", body: "Five pieces worth a quiet hour.", folder: "Personal", tags: "", updated_at: new Date(Date.now()-86400000).toISOString() },
      { id: 3, title: "Customer interview signals", body: "Patterns from the last six calls.", folder: "Research", tags: "", updated_at: new Date(Date.now()-4*86400000).toISOString() }
    ],
    tasks: [
      { id: 1, title: "Review product discovery notes", status: "done", priority: "high", sprint_id: 24, project_id: 1, needs_triage: false, description: "" },
      { id: 2, title: "Prepare sprint planning agenda", status: "in_progress", priority: "medium", sprint_id: 24, project_id: 1, needs_triage: false, description: "" },
      { id: 3, title: "Draft assistant prompt set", status: "todo", priority: "low", sprint_id: null, project_id: null, needs_triage: true, description: "" },
      { id: 4, title: "Blocked: waiting on design review", status: "blocked", priority: "high", sprint_id: 24, project_id: 1, needs_triage: false, description: "" }
    ],
    projects: [{ id: 1, name: "Vestra", description: "" }],
    sprints: [{ id: 24, name: "Sprint 24", status: "active", goal: "Ship the MVP", start_date: "2026-09-01", end_date: "2026-09-14" }],
    files: [
      { id: 1, name: "Product discovery brief.pdf", folder: "Files", size_bytes: 240000, extension: "pdf", sha256: "abc" },
      { id: 2, name: "Interview notes.docx", folder: "Notes", size_bytes: 12000, extension: "docx", sha256: "def" }
    ]
  };
  window.__TAURI__ = { core: { invoke: async (cmd, args) => {
    switch (cmd) {
      case "bootstrap_workspace": return { database: "C:\\workspace\\.vestra\\workspace.db", root: "C:\\workspace" };
      case "list_notes": return db.notes;
      case "list_tasks": return db.tasks;
      case "list_projects": return db.projects;
      case "list_sprints": return db.sprints;
      case "list_file_assets": return db.files;
      case "get_provider_settings": return null;
      case "search_workspace": return [];
      default: return null;
    }
  } } };
  const src = await (await fetch("./desktop-runtime.js")).text();
  new Function(src)();
  await new Promise(r => setTimeout(r, 500));
  return "mock-ready";
})();

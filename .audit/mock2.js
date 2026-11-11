(async () => {
  const sleep = (ms) => new Promise(r => setTimeout(r, ms));
  const db = {
    notes: [
      { id: 1, title: "Weekly team rituals", body: "A small ritual.", folder: "Work", tags: "", updated_at: Math.floor(Date.now()/1000) },
      { id: 2, title: "Reading queue", body: "Five pieces.", folder: "Personal", tags: "", updated_at: Math.floor(Date.now()/1000) - 86400 }
    ],
    tasks: [
      { id: 1, title: "Review product discovery notes", status: "done", priority: "high", sprint_id: 24, project_id: 1, needs_triage: false, description: "" },
      { id: 2, title: "Prepare sprint planning agenda", status: "in_progress", priority: "medium", sprint_id: 24, project_id: 1, needs_triage: false, description: "" },
      { id: 3, title: "Draft assistant prompt set", status: "todo", priority: "low", sprint_id: null, project_id: null, needs_triage: true, description: "" }
    ],
    projects: [{ id: 1, name: "Vestra" }],
    sprints: [{ id: 24, name: "Sprint 24", status: "active", goal: "Ship MVP" }],
    files: [
      { id: 1, name: "Product discovery brief.pdf", folder: "Files", size_bytes: 240000, extension: "pdf" },
      { id: 2, name: "Interview notes.docx", folder: "Notes", size_bytes: 12000, extension: "docx" }
    ]
  };
  const hits = (q) => [
    { entity_type: "note", id: 1, title: "Weekly team rituals", snippet: "A small ritual." },
    { entity_type: "file", id: 1, title: "Product discovery brief.pdf", snippet: "" }
  ].filter((h) => h.title.toLowerCase().includes(q.toLowerCase()));

  window.__TAURI__ = { core: { invoke: async (cmd, args) => {
    if (cmd === "bootstrap_workspace") return { database: "C:/ws/.vestra/workspace.db", root: "C:/ws" };
    if (cmd === "list_notes") return db.notes;
    if (cmd === "list_tasks") return db.tasks;
    if (cmd === "list_projects") return db.projects;
    if (cmd === "list_sprints") return db.sprints;
    if (cmd === "list_file_assets") return db.files;
    if (cmd === "get_provider_settings") return null;
    if (cmd === "search_workspace") return hits(args.query);
    return null;
  } } };

  location.hash = "";
  document.documentElement.innerHTML = "";
  location.reload();
  return "reloading";
})();

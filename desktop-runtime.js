(() => {
  const invoke = window.__TAURI__?.core?.invoke;
  if (typeof invoke !== "function") return;

  const query = (selector) => document.querySelector(selector);
  const state = {
    notes: [],
    tasks: [],
    projects: [],
    sprints: [],
    files: [],
    activeNote: null,
    activeFile: null,
    activeSprint: null,
    entityKind: null,
    loaded: false,
    provider: null,
    apiKey: "",
    abortController: null
  };

  const showToast = (message) => {
    const toast = query("#toast");
    if (!toast) return;
    toast.textContent = message;
    toast.hidden = false;
    clearTimeout(showToast.timer);
    showToast.timer = setTimeout(() => { toast.hidden = true; }, 2600);
  };

  const closeRuntimeView = () => {
    query("#runtime-view")?.remove();
    query("main")?.classList.remove("runtime-page-open");
    document.querySelectorAll("main > section, main > footer").forEach((node) => { node.hidden = false; });
    document.querySelectorAll("[data-module-view]").forEach((node) => {
      node.hidden = false;
      node.style.display = "";
      node.style.gridColumn = "";
      delete node.dataset.moduleView;
    });
  };

  const openModuleSection = (kind) => {
    const targets = { notes: "#notes-section", scrum: "#scrum-section", files: "#files-section", assistant: "#assistant-section" };
    const section = query(targets[kind]);
    const main = query("main");
    if (!section || !main) return;
    closeRuntimeView();
    const group = section.closest("main > section") || section;
    const hide = (node) => { node.dataset.moduleView = "true"; node.style.display = "none"; };
    main.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { if (node !== group) hide(node); });
    if (group !== section) [...group.children].forEach((node) => { if (node !== section) hide(node); });
    section.dataset.moduleView = "true";
    section.hidden = false;
    section.style.gridColumn = "1 / -1";
    section.tabIndex = -1;
    section.focus({ preventScroll: true });
  };
  const openRuntimeView = (kind) => {
    closeRuntimeView();
    const labels = { overview: "Overview", notes: "Notes", scrum: "Scrum", files: "Files", assistant: "Assistant", inbox: "Inbox", archive: "Archive" };
    const panel = document.createElement("div");
    panel.id = "runtime-view";
    panel.className = "runtime-page";
    panel.setAttribute("role", "region");
    panel.setAttribute("aria-labelledby", "runtime-view-title");
    panel.innerHTML = `<div class="runtime-page-head"><div><p class="eyebrow">Vestra workspace</p><h2 id="runtime-view-title">${labels[kind] || "Workspace"}</h2><p>Local SQLite data and actions for this module.</p></div><div class="runtime-page-actions"><span class="runtime-page-status">Desktop view</span></div></div><div id="runtime-view-body" class="runtime-page-body"></div>`;
    const body = panel.querySelector("#runtime-view-body");
    const copy = {
      overview: "Your local command center is ready. Use Quick add to create notes and tasks.",
      notes: "Notes are stored locally and can be created, edited, searched, and deleted.",
      scrum: "Scrum tasks and sprint status are managed in the local workspace database.",
      files: "Files can be imported into workspace folders, previewed, searched, and opened natively.",
      assistant: "Assistant searches local workspace sources first. Configure a provider for live model responses.",
      inbox: "Inbox is the capture area. Convert incoming context into a note or task from Quick add.",
      archive: "Archive keeps database snapshots and workspace copies. Use Storage actions to export or restore safely."
    };
    const data = kind === "notes" ? state.notes.filter((item) => item.folder !== "Archive").map((item) => item.title).slice(0, 8)
      : kind === "files" ? state.files.map((item) => item.name).slice(0, 8)
        : kind === "scrum" ? state.tasks.map((item) => item.title).slice(0, 8)
          : kind === "inbox" ? state.tasks.filter((item) => item.needs_triage).map((item) => item.title).slice(0, 8)
            : kind === "archive" ? [...state.notes.filter((item) => item.folder === "Archive").map((item) => `Note · ${item.title}`), ...state.tasks.filter((item) => item.status === "cancelled").map((item) => `Task · ${item.title}`)].slice(0, 8)
          : [];
    const summary = data.length ? `<div class="mt-3 grid gap-2">${data.map((item) => `<div class="rounded-[10px] border border-white/10 bg-white/5 px-3 py-2 text-[11px] font-semibold text-zinc-200">${item}</div>`).join("")}</div>` : "";
    const counts = `<div class="flex flex-wrap gap-2 text-[10px] font-bold text-zinc-400"><span>${state.notes.length} notes</span><span>${state.tasks.length} tasks</span><span>${state.files.length} files</span><span>${state.projects.length} projects</span></div>`;
    body.innerHTML = `<p class="text-[12px] leading-6 text-zinc-300">${copy[kind] || copy.overview}</p>${counts}${summary}<div class="modal-actions"><span class="text-[11px] font-medium text-zinc-400">SQLite local workspace</span><button id="runtime-view-action" class="primary-button" type="button">${kind === "notes" ? "New note" : kind === "files" ? "Import file" : kind === "assistant" ? "Ask Assistant" : "Close"}</button></div>`;
    panel.querySelector("#runtime-view-action").addEventListener("click", () => {
      if (kind === "notes") { closeRuntimeView(); query("#note-dialog").hidden = false; document.body.style.overflow = "hidden"; query("#note-title")?.focus(); }
      else if (kind === "files") { closeRuntimeView(); query("#file-input")?.click(); }
      else if (kind === "assistant") { closeRuntimeView(); focusAssistant("Ask about my workspace"); }
      else closeRuntimeView();
    });
    if (kind === "notes") {
      const archiveButtons = document.createElement("div");
      archiveButtons.className = "mt-3 grid gap-2";
      state.notes.filter((item) => item.folder !== "Archive").slice(0, 8).forEach((note) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "soft-button text-left text-[10px] font-bold";
        button.textContent = `Archive · ${note.title}`;
        button.addEventListener("click", async () => {
          try { await invoke("archive_note", { noteId: Number(note.id) }); await loadWorkspace(); openRuntimeView("notes"); showToast("Note archived in the local workspace."); }
          catch (error) { showToast(String(error)); }
        });
        archiveButtons.append(button);
        const convert = document.createElement("button");
        convert.type = "button";
        convert.className = "soft-button text-left text-[10px] font-bold";
        convert.textContent = `Convert to task · ${note.title}`;
        convert.addEventListener("click", async () => {
          try { await invoke("convert_note_to_task", { noteId: Number(note.id) }); await loadWorkspace(); openRuntimeView("inbox"); showToast("Note converted to an Inbox task."); }
          catch (error) { showToast(String(error)); }
        });
        archiveButtons.append(convert);
      });
      body.insertBefore(archiveButtons, body.querySelector(".modal-actions"));
    }
    if (kind === "inbox") {
      const triageButtons = document.createElement("div");
      triageButtons.className = "mt-3 grid gap-2";
      state.tasks.filter((item) => item.needs_triage).slice(0, 8).forEach((task) => {
        const row = document.createElement("div");
        row.className = "flex items-center gap-2";
        const button = document.createElement("button");
        button.type = "button";
        button.className = "soft-button min-w-0 flex-1 text-left text-[10px] font-bold";
        button.textContent = `Triage · ${task.title}`;
        button.addEventListener("click", async () => {
          try {
            await invoke("triage_task", { taskId: Number(task.id), projectId: state.projects[0]?.id || null, sprintId: state.activeSprint || null });
            await loadWorkspace();
            openRuntimeView("inbox");
            showToast("Task moved out of Inbox into the local workspace.");
          } catch (error) { showToast(String(error)); }
        });
        const archive = document.createElement("button");
        archive.type = "button";
        archive.className = "soft-button px-2 text-[10px] font-bold";
        archive.textContent = "Archive";
        archive.addEventListener("click", async () => {
          try { await invoke("archive_task", { taskId: Number(task.id) }); await loadWorkspace(); openRuntimeView("inbox"); showToast("Task archived from Inbox."); }
          catch (error) { showToast(String(error)); }
        });
        const dismiss = document.createElement("button");
        dismiss.type = "button";
        dismiss.className = "soft-button px-2 text-[10px] font-bold";
        dismiss.textContent = "Dismiss";
        dismiss.addEventListener("click", async () => {
          try { await invoke("dismiss_task", { taskId: Number(task.id) }); await loadWorkspace(); openRuntimeView("inbox"); showToast("Inbox item dismissed."); }
          catch (error) { showToast(String(error)); }
        });
        row.append(button, archive, dismiss);
        triageButtons.append(row);
      });
      body.insertBefore(triageButtons, body.querySelector(".modal-actions"));
    }
    if (kind === "archive") {
      const archived = document.createElement("div");
      archived.className = "mt-3 grid gap-2";
      [...state.notes.filter((item) => item.folder === "Archive").map((item) => ({ label: `Note · ${item.title}`, note: item })), ...state.tasks.filter((item) => item.status === "cancelled").map((item) => ({ label: `Task · ${item.title}`, task: item }))].slice(0, 8).forEach((entry) => {
        const row = document.createElement("div");
        row.className = "flex items-center gap-2 rounded-[10px] border border-white/10 bg-white/5 px-3 py-2";
        const label = document.createElement("span");
        label.className = "min-w-0 flex-1 text-[11px] font-semibold text-zinc-200";
        label.textContent = entry.label;
        row.append(label);
        if (entry.task) {
          const restore = document.createElement("button");
          restore.type = "button";
          restore.className = "soft-button px-2 text-[10px] font-bold";
          restore.textContent = "Restore";
          restore.addEventListener("click", async () => {
            try { await invoke("restore_task", { taskId: Number(entry.task.id) }); await loadWorkspace(); openRuntimeView("archive"); showToast("Task restored to Inbox."); }
            catch (error) { showToast(String(error)); }
          });
          row.append(restore);
        }
        archived.append(row);
      });
      body.insertBefore(archived, body.querySelector(".modal-actions"));
    }
    const main = query("main");
    if (main) {
      main.classList.add("runtime-page-open");
      main.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { node.hidden = true; });
      main.querySelector(".runtime-page")?.remove();
      main.append(panel);
    }
  };

  const escapeHtml = (value) => String(value).replace(/[&<>'"]/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "'": "&#39;", '"': "&quot;" }[character]));

  const openSearchResults = (term, hits) => {
    closeRuntimeView();
    const main = query("main");
    if (!main) return;
    const results = Array.isArray(hits) ? hits : [];
    const rows = results.map((hit) => `<div class="rounded-[10px] border border-white/10 bg-white/5 px-3 py-2 text-[11px] font-semibold text-zinc-200">${escapeHtml(hit.title)}<span class="ml-2 text-[10px] font-medium text-zinc-500">${escapeHtml(hit.entity_type || "")}</span></div>`).join("");
    const panel = document.createElement("div");
    panel.id = "runtime-view";
    panel.className = "runtime-page";
    panel.setAttribute("role", "region");
    panel.setAttribute("aria-labelledby", "runtime-view-title");
    panel.innerHTML = `<div class="runtime-page-head"><div><p class="eyebrow">Workspace search</p><h2 id="runtime-view-title">${results.length ? "Matches" : "No matches"}</h2><p>${results.length} local result${results.length === 1 ? "" : "s"} for “${escapeHtml(term)}”.</p></div><div class="runtime-page-actions"><span class="runtime-page-status">SQLite</span></div></div><div class="runtime-page-body">${rows ? `<div class="grid gap-2">${rows}</div>` : `<p class="text-[12px] leading-6 text-zinc-300">Nothing in notes, tasks, or files matches that query.</p>`}</div>`;
    main.classList.add("runtime-page-open");
    main.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { node.hidden = true; });
    main.append(panel);
  };

  let searchTimer;
  query("#global-search")?.addEventListener("input", (event) => {
    const term = event.target.value.trim();
    clearTimeout(searchTimer);
    if (!term) {
      if (query("#runtime-view")) closeRuntimeView();
      return;
    }
    searchTimer = setTimeout(async () => {
      try {
        openSearchResults(term, await invoke("search_workspace", { query: term }));
      } catch (error) {
        showToast(String(error));
      }
    }, 200);
  });

  const openDesktopSettings = () => {
    const main = query("main");
    const original = query("#settings-dialog")?.querySelector("section");
    if (!main || !original) return;
    closeRuntimeView();
    main.classList.add("runtime-page-open");
    main.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { node.hidden = true; });
    const panel = document.createElement("div");
    panel.id = "runtime-view";
    panel.className = "runtime-page settings-page";
    const form = original.querySelector("form")?.cloneNode(true);
    panel.innerHTML = '<div class="runtime-page-head"><div><p class="eyebrow">Workspace configuration</p><h2>AI Providers</h2><p>Configure a compatible provider for live Assistant responses.</p></div><span class="runtime-page-status">Settings</span></div><div class="runtime-page-body" id="settings-page-body"></div>';
    panel.querySelector("#settings-page-body").append(form);
    const body = panel.querySelector("#settings-page-body");
    const sourceForm = query("#provider-form");
    const pageForm = body.querySelector("#provider-form");
    if (pageForm && sourceForm) {
      pageForm.id = "provider-form-page";
      pageForm.querySelectorAll("[id]").forEach((element) => { element.id = `${element.id}-page`; });
      pageForm.addEventListener("submit", (event) => {
        event.preventDefault();
        query("#provider-kind").value = pageForm.querySelector("#provider-kind-page").value;
        query("#provider-name").value = pageForm.querySelector("#provider-name-page").value;
        query("#provider-model").value = pageForm.querySelector("#provider-model-page").value;
        query("#provider-url").value = pageForm.querySelector("#provider-url-page").value;
        query("#provider-key").value = pageForm.querySelector("#provider-key-page").value;
        query("#provider-form").requestSubmit();
      });
      pageForm.querySelector("#settings-cancel-page")?.remove();
      pageForm.querySelector("#provider-test-page")?.addEventListener("click", () => query("#provider-test")?.click());
    }
    main.append(panel);
    panel.tabIndex = -1;
    panel.focus();
    hydrateProviderFormForPage(pageForm);
  };

  const hydrateProviderFormForPage = (form) => {
    if (!form) return;
    const provider = state.provider;
    if (!provider) return;
    form.querySelector("#provider-kind-page").value = provider.kind;
    form.querySelector("#provider-name-page").value = provider.name;
    form.querySelector("#provider-model-page").value = provider.model;
    form.querySelector("#provider-url-page").value = provider.url;
  };

  const getValue = (selector) => query(selector)?.value?.trim() || "";
  const getProperty = (value, snake, camel) => value?.[snake] ?? value?.[camel];
  const providerFields = () => ({
    kind: getValue("#provider-kind"),
    name: getValue("#provider-name") || "Unnamed provider",
    model: getValue("#provider-model"),
    url: getValue("#provider-url")
  });
  const providerUrl = (provider) => {
    const url = new URL(provider.url);
    if (!['http:', 'https:'].includes(url.protocol)) throw new Error("Provider URL must use HTTP or HTTPS.");
    return url;
  };
  const providerReady = () => Boolean(state.provider?.model && state.provider?.url && (state.provider.kind === "ollama" || state.apiKey));
  const setProviderStatus = (label, detail) => {
    if (query("#provider-status-label")) query("#provider-status-label").textContent = label;
    if (query("#provider-status-detail")) query("#provider-status-detail").textContent = detail;
  };
  const providerEndpoint = (provider) => {
    const base = providerUrl(provider).toString().replace(/\/+$/, "");
    if (provider.kind === "anthropic") return `${base.endsWith("/v1") ? base : `${base}/v1`}/messages`;
    if (provider.kind === "google") return `${base}/models/${encodeURIComponent(provider.model)}:generateContent?key=${encodeURIComponent(state.apiKey)}`;
    if (provider.kind === "ollama") return `${base}/api/chat`;
    return `${base}/chat/completions`;
  };
  const providerText = (data, kind) => {
    if (kind === "anthropic") return data?.content?.map((item) => item.text).filter(Boolean).join("\n");
    if (kind === "google") return data?.candidates?.[0]?.content?.parts?.map((item) => item.text).filter(Boolean).join("\n");
    if (kind === "ollama") return data?.message?.content;
    return data?.choices?.[0]?.message?.content;
  };
  const callProvider = async (question, hits) => {
    if (!state.provider || !providerReady()) throw new Error("Configure a provider and API key in Settings first.");
    state.abortController?.abort();
    state.abortController = new AbortController();
    const context = hits.length
      ? hits.map((hit) => `[${hit.entity_type}] ${hit.title}\n${hit.snippet || "No snippet available."}`).join("\n\n")
      : "No matching local source was found.";
    const system = "You are Vestra Assistant. Answer clearly and briefly. Use the supplied workspace context when relevant. Never claim a task, note, or file action was saved. Say when evidence is insufficient.";
    const provider = state.provider;
    const headers = { "Content-Type": "application/json" };
    let body;
    if (provider.kind === "anthropic") {
      headers["x-api-key"] = state.apiKey;
      headers["anthropic-version"] = "2023-06-01";
      body = { model: provider.model, max_tokens: 700, system, messages: [{ role: "user", content: `Workspace context:\n${context}\n\nQuestion: ${question}` }] };
    } else if (provider.kind === "google") {
      body = { contents: [{ role: "user", parts: [{ text: `${system}\n\nWorkspace context:\n${context}\n\nQuestion: ${question}` }] }], generationConfig: { temperature: 0.2, maxOutputTokens: 700 } };
    } else if (provider.kind === "ollama") {
      body = { model: provider.model, stream: false, messages: [{ role: "system", content: system }, { role: "user", content: `Workspace context:\n${context}\n\nQuestion: ${question}` }] };
    } else {
      headers.Authorization = `Bearer ${state.apiKey}`;
      body = { model: provider.model, temperature: 0.2, messages: [{ role: "system", content: system }, { role: "user", content: `Workspace context:\n${context}\n\nQuestion: ${question}` }] };
    }
    const response = await fetch(providerEndpoint(provider), { method: "POST", headers, body: JSON.stringify(body), signal: state.abortController.signal });
    const data = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(data?.error?.message || data?.error || `Provider returned HTTP ${response.status}`);
    const answer = providerText(data, provider.kind);
    if (!answer) throw new Error("Provider returned no text response.");
    return answer;
  };
  const formatSize = (bytes) => {
    if (!Number.isFinite(Number(bytes))) return "—";
    const size = Number(bytes);
    if (size < 1024) return `${size} B`;
    if (size < 1024 * 1024) return `${Math.round(size / 1024)} KB`;
    return `${(size / (1024 * 1024)).toFixed(1)} MB`;
  };
  const formatAge = (timestamp) => {
    if (!timestamp) return "just now";
    const date = new Date(Number(timestamp) * 1000);
    return `Updated ${date.toLocaleDateString(undefined, { month: "short", day: "numeric" })}`;
  };
  const extension = (name) => name.split(".").pop()?.toLowerCase() || "file";
  const fileIcon = (name) => {
    const type = extension(name);
    if (["md", "markdown", "txt", "log"].includes(type)) return "file-code-2";
    if (["csv", "xls", "xlsx"].includes(type)) return "table-2";
    if (["jpg", "jpeg", "png", "gif"].includes(type)) return "image";
    return "file-text";
  };
  const tagClass = (value) => {
    const normalized = String(value || "").toLowerCase();
    if (normalized.includes("work") || normalized.includes("research")) return "bg-indigo-50 text-indigo-600";
    if (normalized.includes("personal")) return "bg-emerald-50 text-emerald-600";
    return "bg-slate-100 text-slate-500";
  };

  const taskStatus = (task) => getProperty(task, "status", "status") || "todo";
  const taskId = (task) => Number(getProperty(task, "id", "id"));
  const taskSprintId = (task) => getProperty(task, "sprint_id", "sprintId");
  const fileId = (file) => Number(getProperty(file, "id", "id"));

  const selectNote = (note, button) => {
    state.activeNote = note;
    document.querySelectorAll("#notes-list .note-item").forEach((item) => { item.dataset.active = "false"; });
    if (button) button.dataset.active = "true";
    const title = query("#note-preview-title");
    const meta = query("#note-preview-meta");
    const body = query("#note-preview-body");
    if (title) title.textContent = note.title;
    if (meta) meta.textContent = `${note.folder || "Inbox"} · ${formatAge(note.updated_at)}`;
    if (body) body.textContent = note.body;
  };

  const ensureNoteActions = () => {
    const body = query("#note-preview-body");
    if (!body || query("#note-runtime-actions")) return;
    const actions = document.createElement("div");
    actions.id = "note-runtime-actions";
    actions.className = "mt-3 flex items-center gap-2";
    actions.innerHTML = '<button id="note-edit" class="soft-button px-3 text-[10px] font-bold" type="button">Edit note</button><button id="note-delete" class="icon-button min-h-8 min-w-8" type="button" aria-label="Delete selected note"><i data-lucide="archive" class="h-4 w-4"></i></button>';
    body.parentElement?.append(actions);
    actions.querySelector("#note-edit")?.addEventListener("click", () => {
      if (!state.activeNote) return;
      const form = query("#note-form");
      if (!form) return;
      form.dataset.editId = String(state.activeNote.id);
      query("#note-dialog-title").textContent = "Edit note";
      query("#note-title").value = state.activeNote.title;
      query("#note-folder").value = state.activeNote.folder || "Inbox";
      query("#note-tags").value = state.activeNote.tags || "";
      query("#note-body").value = state.activeNote.body;
      query("#note-dialog").hidden = false;
      document.body.style.overflow = "hidden";
      query("#note-title")?.focus();
    });
    actions.querySelector("#note-delete")?.addEventListener("click", async () => {
      if (!state.activeNote || !window.confirm(`Delete “${state.activeNote.title}”?`)) return;
      try {
        await invoke("delete_note", { noteId: Number(state.activeNote.id) });
        state.activeNote = null;
        await loadWorkspace();
        showToast("Note deleted from the local workspace.");
      } catch (error) {
        showToast(String(error));
      }
    });
    window.lucide?.createIcons({ attrs: { "stroke-width": 1.8 } });
  };

  const renderNotes = (notes) => {
    const list = query("#notes-list");
    if (!list) return;
    list.replaceChildren();
    if (!notes.length) {
      const empty = document.createElement("div");
      empty.className = "rounded-[12px] border border-dashed border-slate-200 p-4 text-[11px] font-semibold text-slate-400";
      empty.textContent = "No saved notes yet. Use Quick add to capture one.";
      list.append(empty);
      return;
    }
    notes.slice(0, 12).forEach((note) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "note-item";
      button.dataset.note = `db-${note.id}`;
      button.dataset.noteId = String(note.id);
      button.dataset.active = "false";
      const row = document.createElement("div");
      row.className = "flex items-center justify-between gap-3";
      const title = document.createElement("span");
      title.className = "truncate text-[11px] font-bold text-slate-700";
      title.textContent = note.title;
      const time = document.createElement("span");
      time.className = "shrink-0 text-[10px] font-medium text-slate-400";
      time.textContent = formatAge(note.updated_at).replace("Updated ", "");
      row.append(title, time);
      const meta = document.createElement("div");
      meta.className = "mt-1.5 flex items-center gap-1.5";
      const tag = document.createElement("span");
      tag.className = `tag ${tagClass(note.folder)}`;
      tag.textContent = note.folder || "Inbox";
      const preview = document.createElement("span");
      preview.className = "truncate text-[10px] font-medium text-slate-400";
      preview.textContent = note.body;
      meta.append(tag, preview);
      button.append(row, meta);
      button.addEventListener("click", () => selectNote(note, button));
      list.append(button);
    });
    selectNote(notes[0], list.querySelector(".note-item"));
  };

  const openNoteDialogForCreate = () => {
    const form = query("#note-form");
    if (!form) return;
    delete form.dataset.editId;
    query("#note-dialog-title").textContent = "New note";
  };

  const renderProgress = () => {
    const visibleTasks = state.tasks.length ? state.tasks : [...document.querySelectorAll("#task-list .task-check")];
    const completed = state.tasks.length
      ? state.tasks.filter((task) => taskStatus(task) === "done").length
      : visibleTasks.filter((task) => task.checked).length;
    const total = state.tasks.length || visibleTasks.length;
    const percentage = total ? Math.round((completed / total) * 100) : 0;
    if (query("#task-complete")) query("#task-complete").textContent = String(completed);
    if (query("#task-total")) query("#task-total").textContent = String(total);
    if (query("#progress-value")) query("#progress-value").textContent = `${percentage}%`;
    query("#progress-ring")?.style.setProperty("--progress", `${percentage}%`);
  };

  const renderTasks = () => {
    const list = query("#task-list");
    if (!list || !state.tasks.length) {
      renderProgress();
      return;
    }
    const visible = state.activeSprint === null
      ? state.tasks
      : state.tasks.filter((task) => Number(taskSprintId(task)) === state.activeSprint);
    list.replaceChildren();
    if (!visible.length) {
      const empty = document.createElement("div");
      empty.className = "col-span-2 rounded-[12px] border border-dashed border-slate-200 p-4 text-[11px] font-semibold text-slate-400";
      empty.textContent = "No tasks in this sprint yet.";
      list.append(empty);
      renderProgress();
      return;
    }
    visible.slice(0, 12).forEach((task) => {
      const label = document.createElement("label");
      label.className = "task-row sm:col-span-2";
      const checkbox = document.createElement("input");
      checkbox.className = "task-check";
      checkbox.type = "checkbox";
      checkbox.checked = taskStatus(task) === "done";
      checkbox.dataset.taskId = String(taskId(task));
      const title = document.createElement("span");
      title.className = "min-w-0 truncate text-[12px] font-semibold text-slate-700";
      title.textContent = task.title;
      const badge = document.createElement("span");
      badge.className = "ml-auto tag shrink-0 bg-slate-100 text-slate-500";
      badge.textContent = task.priority || "medium";
      label.append(checkbox, title, badge);
      checkbox.addEventListener("change", async () => {
        const nextStatus = checkbox.checked ? "done" : "todo";
        try {
          const saved = await invoke("set_task_status", { taskId: taskId(task), nextStatus });
          Object.assign(task, saved);
          renderProgress();
          renderBoard();
        } catch (error) {
          checkbox.checked = !checkbox.checked;
          showToast(String(error));
        }
      });
      list.append(label);
    });
    renderProgress();
  };

  const renderBoard = () => {
    const board = query("#scrum-section > .grid.grid-cols-3");
    if (!board || (!state.tasks.length && !state.sprints.length)) return;
    const columns = [...board.children];
    const statuses = ["todo", "in_progress", "done"];
    const visible = state.activeSprint === null
      ? state.tasks
      : state.tasks.filter((task) => Number(taskSprintId(task)) === state.activeSprint);
    columns.forEach((column, index) => {
      const status = statuses[index];
      const tasks = visible.filter((task) => (taskStatus(task) === "blocked" ? "in_progress" : taskStatus(task)) === status);
      const count = column.querySelector(".mb-2 span:last-child");
      const cardList = column.querySelector(".space-y-2");
      if (count) count.textContent = String(tasks.length);
      if (!cardList) return;
      cardList.replaceChildren();
      if (!tasks.length) {
        const empty = document.createElement("div");
        empty.className = "rounded-[10px] border border-dashed border-slate-200/20 p-3 text-[10px] font-medium text-slate-500";
        empty.textContent = "No tasks";
        cardList.append(empty);
        return;
      }
      tasks.slice(0, 6).forEach((task) => {
        const card = document.createElement("button");
        card.type = "button";
        card.className = "board-task w-full text-left";
        card.setAttribute("aria-label", `Advance task ${task.title}`);
        const priority = document.createElement("span");
        priority.className = "tag bg-slate-100 text-slate-500";
        priority.textContent = task.priority || "medium";
        const title = document.createElement("p");
        title.className = "mt-2 text-[10px] font-bold leading-4 text-slate-700";
        title.textContent = task.title;
        const footer = document.createElement("div");
        footer.className = "mt-2 text-[9px] font-medium text-slate-400";
        footer.textContent = status === "todo" ? "Todo · click to start" : status === "in_progress" ? "In progress · click to complete" : "Done · click to reopen";
        card.append(priority, title, footer);
        card.addEventListener("click", async () => {
          const current = taskStatus(task);
          const nextStatus = current === "todo" ? "in_progress" : current === "in_progress" || current === "blocked" ? "done" : "todo";
          try {
            const saved = await invoke("set_task_status", { taskId: taskId(task), nextStatus });
            Object.assign(task, saved);
            renderTasks();
            renderBoard();
            showToast(`Task moved to ${nextStatus.replace("_", " ")}.`);
          } catch (error) {
            showToast(String(error));
          }
        });
        cardList.append(card);
      });
    });
    const completed = visible.filter((task) => taskStatus(task) === "done").length;
    const percentage = visible.length ? Math.round((completed / visible.length) * 100) : 0;
    if (query("#sprint-progress")) query("#sprint-progress").style.width = `${percentage}%`;
    if (query("#sprint-progress-text")) query("#sprint-progress-text").textContent = `${percentage}%`;
  };

  const addSelectField = (formGrid, id, labelText) => {
    if (query(`#${id}`)) return query(`#${id}`);
    const label = document.createElement("label");
    label.className = "modal-field";
    const caption = document.createElement("span");
    caption.textContent = labelText;
    const select = document.createElement("select");
    select.id = id;
    select.className = "min-h-10 w-full rounded-[11px] border border-slate-200/20 bg-slate-900/40 px-3 text-xs text-slate-100 outline-none";
    label.append(caption, select);
    formGrid.append(label);
    return select;
  };

  const hydrateTaskContext = () => {
    const grid = query("#task-form .modal-grid");
    if (!grid) return;
    const projectSelect = addSelectField(grid, "task-project", "Project");
    const sprintSelect = addSelectField(grid, "task-sprint", "Sprint");
    projectSelect.replaceChildren(new Option("No project", ""));
    state.projects.forEach((project) => projectSelect.append(new Option(project.name, String(project.id))));
    sprintSelect.replaceChildren(new Option("Backlog", ""));
    state.sprints.forEach((sprint) => sprintSelect.append(new Option(sprint.name, String(sprint.id))));
  };

  const renderSprints = () => {
    const filter = query("#sprint-filter");
    if (!filter || !state.sprints.length) return;
    filter.replaceChildren(new Option("All sprint tasks", "all"));
    state.sprints.forEach((sprint) => filter.append(new Option(sprint.name, String(sprint.id))));
    filter.value = state.activeSprint === null ? "all" : String(state.activeSprint);
    if (state.activeSprint === null) state.activeSprint = null;
    const sprint = state.sprints.find((item) => Number(item.id) === state.activeSprint) || state.sprints[0];
    if (sprint && state.activeSprint !== null) {
      query("#sprint-summary").textContent = `${sprint.goal || "Sprint goal not set"} · ${sprint.status}`;
    }
    if (!filter.dataset.runtimeBound) {
      filter.dataset.runtimeBound = "true";
      filter.addEventListener("change", (event) => {
        event.preventDefault();
        event.stopImmediatePropagation();
        state.activeSprint = event.target.value === "all" ? null : Number(event.target.value);
        renderTasks();
        const selected = state.sprints.find((item) => Number(item.id) === state.activeSprint);
        if (selected) query("#sprint-summary").textContent = `${selected.goal || "Sprint goal not set"} · ${selected.status}`;
      }, true);
    }
  };

  const ensureEntityDialog = () => {
    if (query("#entity-dialog")) return;
    const dialog = document.createElement("div");
    dialog.id = "entity-dialog";
    dialog.className = "modal-backdrop";
    dialog.hidden = true;
    dialog.innerHTML = '<section class="modal-card" role="dialog" aria-modal="true" aria-labelledby="entity-dialog-title"><div class="modal-head"><div><p class="eyebrow">Workspace planning</p><h2 id="entity-dialog-title">New project</h2><p id="entity-dialog-copy">Keep the next unit of work explicit.</p></div><button id="entity-close" class="icon-button" type="button" aria-label="Close dialog"><i data-lucide="x" class="h-4 w-4"></i></button></div><form id="entity-form" class="modal-form"><label class="modal-field"><span>Name</span><input id="entity-name" required autocomplete="off" /></label><label class="modal-field"><span id="entity-description-label">Description</span><textarea id="entity-description" placeholder="Add a clear outcome or goal..."></textarea></label><label id="entity-project-field" class="modal-field"><span>Project</span><select id="entity-project"></select></label><div class="modal-actions"><span class="text-[11px] font-medium text-slate-400">Local workspace</span><div class="modal-actions-group"><button id="entity-cancel" class="soft-button" type="button">Cancel</button><button class="primary-button" type="submit">Create</button></div></div></form></section>';
    document.body.append(dialog);
    const close = () => { dialog.hidden = true; document.body.style.overflow = ""; };
    query("#entity-close").addEventListener("click", close);
    query("#entity-cancel").addEventListener("click", close);
    dialog.addEventListener("click", (event) => { if (event.target === dialog) close(); });
    query("#entity-form").addEventListener("submit", async (event) => {
      event.preventDefault();
      const name = getValue("#entity-name");
      const description = getValue("#entity-description");
      if (!name) return;
      try {
        if (state.entityKind === "project") {
          await invoke("create_project", { name, description });
          showToast("Project created in the local workspace.");
        } else {
          const projectId = getValue("#entity-project");
          await invoke("create_sprint", { name, goal: description, projectId: projectId ? Number(projectId) : null });
          showToast("Sprint created in the local workspace.");
        }
        close();
        await loadWorkspace();
      } catch (error) {
        showToast(String(error));
      }
    });
    window.lucide?.createIcons({ attrs: { "stroke-width": 1.8 } });
  };

  const openEntityDialog = (kind) => {
    ensureEntityDialog();
    state.entityKind = kind;
    const project = kind === "project";
    query("#entity-dialog-title").textContent = project ? "New project" : "New sprint";
    query("#entity-dialog-copy").textContent = project ? "Give the work a home before adding tasks." : "Define the outcome before pulling tasks into the sprint.";
    query("#entity-description-label").textContent = project ? "Description" : "Sprint goal";
    query("#entity-project-field").hidden = project;
    const projectSelect = query("#entity-project");
    projectSelect.replaceChildren(new Option("No project", ""));
    state.projects.forEach((item) => projectSelect.append(new Option(item.name, String(item.id))));
    query("#entity-form").reset();
    query("#entity-dialog").hidden = false;
    document.body.style.overflow = "hidden";
    query("#entity-name")?.focus();
  };

  const ensurePlanningActions = () => {
    const filter = query("#sprint-filter");
    if (!filter || query("#new-sprint-button")) return;
    const host = filter.parentElement;
    const sprintButton = document.createElement("button");
    sprintButton.id = "new-sprint-button";
    sprintButton.className = "soft-button px-2.5 text-[10px] font-bold";
    sprintButton.type = "button";
    sprintButton.textContent = "New sprint";
    sprintButton.addEventListener("click", () => openEntityDialog("sprint"));
    const projectButton = document.createElement("button");
    projectButton.id = "new-project-button";
    projectButton.className = "icon-button min-h-8 min-w-8";
    projectButton.type = "button";
    projectButton.setAttribute("aria-label", "Create project");
    projectButton.innerHTML = '<i data-lucide="folder-plus" class="h-4 w-4"></i>';
    projectButton.addEventListener("click", () => openEntityDialog("project"));
    host?.append(sprintButton, projectButton);
    window.lucide?.createIcons({ attrs: { "stroke-width": 1.8 } });
  };

  const ensurePreviewContent = () => {
    const card = query("#file-drawer .space-y-5 > div:nth-child(2)");
    if (!card) return null;
    let preview = query("#drawer-preview-content");
    if (!preview) {
      preview = document.createElement("pre");
      preview.id = "drawer-preview-content";
      preview.className = "mt-4 max-h-64 overflow-auto whitespace-pre-wrap rounded-[10px] border border-slate-200/20 bg-slate-950/30 p-3 text-[11px] leading-5 text-slate-300";
      card.append(preview);
    }
    return preview;
  };

  const closeFileDrawer = () => {
    const drawer = query("#file-drawer");
    if (drawer) drawer.hidden = true;
    document.body.style.overflow = "";
  };

  const closeTaskDialog = () => {
    const dialog = query("#task-dialog");
    if (dialog) dialog.hidden = true;
    document.body.style.overflow = "";
  };

  query("#task-close")?.addEventListener("click", closeTaskDialog);
  query("#task-cancel")?.addEventListener("click", closeTaskDialog);
  query("#task-dialog")?.addEventListener("click", (event) => { if (event.target === query("#task-dialog")) closeTaskDialog(); });

  const openFile = async (file) => {
    state.activeFile = file;
    const drawer = query("#file-drawer");
    if (!drawer) return;
    drawer.hidden = false;
    document.body.style.overflow = "hidden";
    query("#drawer-title").textContent = file.name;
    query("#drawer-meta").textContent = `${extension(file.name).toUpperCase()} · ${formatSize(file.size_bytes)} · ${file.index_status || "queued"}`;
    const preview = ensurePreviewContent();
    if (preview) preview.textContent = "Loading local preview…";
    try {
      const result = await invoke("preview_file_asset", { fileId: fileId(file) });
      if (preview) preview.textContent = result.text || result.message;
    } catch (error) {
      if (preview) preview.textContent = `Preview unavailable: ${String(error)}`;
    }
  };

  const renderFiles = (files) => {
    const list = query("#file-list");
    if (!list || !files.length) return;
    list.replaceChildren();
    files.slice(0, 12).forEach((file) => {
      const row = document.createElement("div");
      row.className = "file-row";
      row.dataset.searchable = `${file.name} ${file.folder || ""}`.toLowerCase();
      const icon = document.createElement("div");
      icon.className = "file-icon bg-slate-100 text-slate-500";
      icon.innerHTML = `<i data-lucide="${fileIcon(file.name)}" class="h-4 w-4"></i>`;
      const copy = document.createElement("div");
      copy.className = "min-w-0";
      const name = document.createElement("div");
      name.className = "truncate text-[11px] font-bold text-slate-700";
      name.textContent = file.name;
      const meta = document.createElement("div");
      meta.className = "mt-1 text-[10px] font-medium text-slate-400";
      meta.textContent = `${extension(file.name).toUpperCase()} · ${formatSize(file.size_bytes)} · ${file.availability || "available"}`;
      copy.append(name, meta);
      const actions = document.createElement("div");
      actions.className = "flex items-center gap-1";
      const ask = document.createElement("button");
      ask.className = "icon-button min-h-8 min-w-8";
      ask.type = "button";
      ask.setAttribute("aria-label", `Ask assistant about ${file.name}`);
      ask.innerHTML = '<i data-lucide="sparkles" class="h-4 w-4"></i>';
      ask.addEventListener("click", () => focusAssistant(`Summarize ${file.name}`));
      const open = document.createElement("button");
      open.className = "soft-button px-2.5 text-[10px] font-bold";
      open.type = "button";
      open.textContent = "Open";
      open.addEventListener("click", () => openFile(file));
      actions.append(ask, open);
      row.append(icon, copy, actions);
      list.append(row);
    });
    window.lucide?.createIcons({ attrs: { "stroke-width": 1.8 } });
  };

  const appendBubble = (kind, value) => {
    const thread = query("#chat-thread");
    if (!thread) return null;
    const wrapper = document.createElement("div");
    wrapper.className = kind === "user" ? "flex justify-end" : "flex justify-start";
    const bubble = document.createElement("div");
    bubble.className = `chat-bubble ${kind}`;
    bubble.textContent = value;
    wrapper.append(bubble);
    thread.append(wrapper);
    thread.scrollTop = thread.scrollHeight;
    return bubble;
  };

  const findLocalHits = async (question) => {
    const terms = [question, ...question.toLowerCase().split(/[^a-z0-9]+/).filter((term) => term.length > 4).slice(0, 4)];
    const hits = new Map();
    for (const term of terms) {
      const results = await invoke("search_workspace", { query: term });
      results.forEach((result) => hits.set(`${result.entity_type}:${result.id}`, result));
      if (hits.size >= 6) break;
    }
    return [...hits.values()].slice(0, 6);
  };

  const focusAssistant = (value) => {
    const input = query("#chat-input");
    if (!input) return;
    input.value = value;
    input.focus();
    query("#assistant-section")?.scrollIntoView({ behavior: "smooth", block: "center" });
  };

  const openTaskDraft = (question, hits) => {
    const dialog = query("#task-dialog");
    const form = query("#task-form");
    if (!dialog || !form) return;
    form.dataset.assistantDraft = "true";
    query("#task-title").value = `Follow up: ${question}`.slice(0, 160);
    query("#task-description").value = `Draft from Assistant. Sources: ${hits.map((hit) => hit.title).join(", ")}`;
    dialog.hidden = false;
    document.body.style.overflow = "hidden";
    query("#task-title")?.focus();
  };

  const appendAssistantAnswer = (question, hits, answer) => {
    const bubble = appendBubble("assistant", answer || (hits.length
      ? `I found ${hits.length} local source${hits.length === 1 ? "" : "s"}. This answer is grounded in your workspace; no external provider was called.`
      : "I could not find enough local evidence for that question. Add a note or file, or configure an LLM provider in Settings before asking for a broader answer."));
    if (!bubble) return;
    bubble.style.whiteSpace = "pre-wrap";
    if (hits.length) {
      const sources = document.createElement("div");
      sources.className = "mt-3 space-y-1.5";
      hits.forEach((hit) => {
        const source = document.createElement("button");
        source.type = "button";
        source.className = "block w-full truncate rounded-[8px] bg-slate-900/5 px-2 py-1.5 text-left text-[10px] font-semibold text-slate-500 hover:bg-slate-900/10";
        source.textContent = `${hit.entity_type} · ${hit.title}`;
        source.addEventListener("click", () => {
          if (hit.entity_type === "note") {
            const note = state.notes.find((item) => Number(item.id) === Number(hit.id));
            if (note) selectNote(note, [...document.querySelectorAll("#notes-list .note-item")].find((item) => Number(item.dataset.noteId) === Number(hit.id)));
            query("#notes-section")?.scrollIntoView({ behavior: "smooth", block: "center" });
          } else if (hit.entity_type === "file") {
            const file = state.files.find((item) => fileId(item) === Number(hit.id));
            if (file) openFile(file);
          } else {
            query("#scrum-section")?.scrollIntoView({ behavior: "smooth", block: "center" });
          }
        });
        sources.append(source);
      });
      const draft = document.createElement("button");
      draft.type = "button";
      draft.className = "mt-2 rounded-[8px] bg-slate-900 px-2.5 py-1.5 text-[10px] font-bold text-white";
      draft.textContent = "Draft task from sources";
      draft.addEventListener("click", () => openTaskDraft(question, hits));
      sources.append(draft);
      bubble.append(sources);
    }
  };

  const handleChatSubmit = async (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    const input = query("#chat-input");
    const question = input?.value?.trim();
    if (!question) return;
    appendBubble("user", question);
    input.value = "";
    try {
      const hits = await findLocalHits(question);
      const answer = providerReady() ? await callProvider(question, hits) : null;
      appendAssistantAnswer(question, hits, answer);
    } catch (error) {
      appendBubble("assistant", `Workspace search failed: ${String(error)}`);
    } finally {
      state.abortController = null;
    }
  };

  const handleProviderSubmit = async (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    const provider = providerFields();
    const apiKey = getValue("#provider-key") || state.apiKey;
    try {
      providerUrl(provider);
      if (!provider.model || !provider.url) throw new Error("Model and base URL are required.");
      if (provider.kind !== "ollama" && !apiKey) throw new Error("API key is required for this session.");
      state.provider = provider;
      state.apiKey = apiKey;
      await invoke("save_provider_settings", provider);
      const assistantStatus = document.querySelector("#assistant-section .text-emerald-600");
      if (assistantStatus) assistantStatus.lastChild.textContent = providerReady() ? "Provider ready" : "Provider configured";
      setProviderStatus("Provider ready for this session", `${provider.name} · ${provider.model} · API key stays in memory only`);
      query("#settings-cancel")?.click();
      showToast("Provider saved. Assistant can call it during this session.");
    } catch (error) {
      setProviderStatus("Provider configuration needs attention", String(error));
      showToast(String(error));
    }
  };

  const handleProviderTest = async (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    const provider = providerFields();
    const apiKey = getValue("#provider-key") || state.apiKey;
    try {
      providerUrl(provider);
      if (!provider.model || !provider.url) throw new Error("Model and base URL are required.");
      if (provider.kind !== "ollama" && !apiKey) throw new Error("Enter an API key for this session before testing.");
      state.provider = provider;
      state.apiKey = apiKey;
      setProviderStatus("Testing provider…", "A single test request will be sent to the configured endpoint.");
      await callProvider("Reply with exactly READY.", []);
      setProviderStatus("Provider connection verified", `${provider.name} · ${provider.model}`);
      showToast("Provider responded successfully.");
    } catch (error) {
      setProviderStatus("Provider test failed", String(error));
      showToast(String(error));
    }
  };

  const handleNoteSubmit = async (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    const form = event.target;
    const payload = {
      title: getValue("#note-title"),
      folder: getValue("#note-folder"),
      tags: getValue("#note-tags"),
      body: getValue("#note-body")
    };
    if (!payload.title || !payload.body) return showToast("Title and body are required.");
    try {
      if (form.dataset.editId) {
        await invoke("update_note", { noteId: Number(form.dataset.editId), ...payload });
        showToast("Note updated in the local workspace.");
      } else {
        await invoke("create_note", payload);
        showToast("Note saved in the local workspace.");
      }
      delete form.dataset.editId;
      query("#note-cancel")?.click();
      await loadWorkspace();
    } catch (error) {
      showToast(String(error));
    }
  };

  const handleTaskSubmit = async (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    const payload = {
      title: getValue("#task-title"),
      description: getValue("#task-description"),
      priority: getValue("#task-priority"),
      projectId: getValue("#task-project") ? Number(getValue("#task-project")) : null,
      sprintId: getValue("#task-sprint") ? Number(getValue("#task-sprint")) : null
    };
    if (!payload.title) return showToast("Task title is required.");
    try {
      await invoke("create_task", payload);
      closeTaskDialog();
      await loadWorkspace();
      showToast("Task saved in the local workspace.");
    } catch (error) {
      showToast(String(error));
    }
  };

  const importFiles = async (event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
    const folder = getValue("#file-folder") || "Files";
    const files = [...event.target.files];
    for (const file of files) {
      if (file.size > 50 * 1024 * 1024) {
        showToast(`${file.name} is larger than the 50 MB limit.`);
        continue;
      }
      try {
        const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
        await invoke("import_file_bytes", { name: file.name, mimeType: file.type, bytes, folder });
        showToast(`${file.name} copied to the local ${folder} folder.`);
      } catch (error) {
        showToast(String(error));
      }
    }
    event.target.value = "";
    await loadWorkspace();
  };

  const loadWorkspace = async () => {
    try {
      const workspace = await invoke("bootstrap_workspace");
      const providerKeyLabel = query("#provider-key")?.previousElementSibling;
      if (providerKeyLabel) providerKeyLabel.textContent = "API key (session only)";
      const providerNote = query("#provider-form .modal-note");
      if (providerNote) providerNote.textContent = "Live requests are sent only to the configured provider. The API key stays in memory for this session and is never written to SQLite or localStorage.";
      const noteNote = query("#note-dialog .modal-note");
      if (noteNote) noteNote.textContent = "The desktop app saves this note to the local SQLite workspace. No sync is required.";
      const [notes, tasks, projects, sprints, files] = await Promise.all([
        invoke("list_notes"),
        invoke("list_tasks"),
        invoke("list_projects"),
        invoke("list_sprints"),
        invoke("list_file_assets")
      ]);
      state.notes = notes;
      state.tasks = tasks;
      state.projects = projects;
      state.sprints = sprints;
      state.files = files;
      const storedProvider = await invoke("get_provider_settings");
      if (storedProvider) {
        state.provider = storedProvider;
        query("#provider-kind").value = storedProvider.kind;
        query("#provider-name").value = storedProvider.name;
        query("#provider-model").value = storedProvider.model;
        query("#provider-url").value = storedProvider.url;
        setProviderStatus("Provider details loaded", "Enter the API key for this session to enable live Assistant responses.");
      }
        state.loaded = true;
        renderNotes(notes);
        renderTasks();
        renderBoard();
        renderSprints();
      renderFiles(files);
      ensureFileFolderPicker();
      hydrateTaskContext();
      ensureNoteActions();
      ensurePlanningActions();
      const localBadge = document.querySelector(".sidebar-footer .text-emerald-500");
      if (localBadge) {
        localBadge.textContent = "SQLite ready";
        localBadge.title = workspace?.database || "Local SQLite workspace";
      }
      const footerStatus = document.querySelector("footer .text-emerald-400")?.parentElement;
      if (footerStatus) footerStatus.lastChild.textContent = "Desktop · SQLite local";
      const assistantStatus = document.querySelector("#assistant-section .text-emerald-600");
      if (assistantStatus) assistantStatus.lastChild.textContent = state.provider
        ? (providerReady() ? "Provider ready" : "Provider configured")
        : "Local workspace";
      const storageCard = document.querySelector(".sidebar-footer .rounded-[14px]");
      if (storageCard && workspace?.database) {
        storageCard.title = workspace.database;
        if (!query("#export-workspace-backup")) {
          const backup = document.createElement("button");
          backup.id = "export-workspace-backup";
          backup.type = "button";
          backup.className = "mt-2 w-full text-left text-[10px] font-bold text-slate-400 hover:text-slate-200";
          backup.textContent = "Export database snapshot";
          backup.addEventListener("click", async () => {
            if (backup.disabled) return;
            backup.disabled = true;
            backup.setAttribute("aria-busy", "true");
            backup.textContent = "Exporting snapshot…";
            try {
              const path = await invoke("export_workspace_backup");
              showToast(`Backup exported to ${path}`);
            } catch (error) {
              showToast(String(error));
            } finally {
              backup.disabled = false;
              backup.removeAttribute("aria-busy");
              backup.textContent = "Export database snapshot";
            }
          });
          storageCard.append(backup);
          const check = document.createElement("button");
          check.id = "check-workspace-integrity";
          check.type = "button";
          check.className = "mt-1 w-full text-left text-[10px] font-bold text-slate-400 hover:text-slate-200";
          check.textContent = "Check database";
          check.addEventListener("click", async () => {
            try {
              await invoke("check_workspace_integrity");
              showToast("SQLite integrity check passed.");
            } catch (error) {
              showToast(String(error));
            }
          });
          storageCard.append(check);
          const copy = document.createElement("button");
          copy.id = "export-workspace-copy";
          copy.type = "button";
          copy.className = "mt-1 w-full text-left text-[10px] font-bold text-slate-400 hover:text-slate-200";
          copy.textContent = "Export workspace copy";
          copy.addEventListener("click", async () => {
            copy.disabled = true;
            copy.textContent = "Copying workspace…";
            try {
              const path = await invoke("export_workspace_copy");
              showToast(`Workspace copy exported to ${path}`);
            } catch (error) {
              showToast(String(error));
            } finally {
              copy.disabled = false;
              copy.textContent = "Export workspace copy";
            }
          });
          storageCard.append(copy);
          const restoreInput = document.createElement("input");
          restoreInput.id = "restore-workspace-input";
          restoreInput.type = "file";
          restoreInput.accept = ".db,application/vnd.sqlite3";
          restoreInput.hidden = true;
          restoreInput.addEventListener("change", async () => {
            const file = restoreInput.files?.[0];
            if (!file) return;
            try {
              const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
              const path = await invoke("restore_workspace_backup", { bytes });
              showToast(`Database restored to ${path}. Managed files are not included; active workspace was not changed.`);
            } catch (error) {
              showToast(String(error));
            } finally {
              restoreInput.value = "";
            }
          });
          storageCard.append(restoreInput);
          const restore = document.createElement("button");
          restore.id = "restore-workspace-backup";
          restore.type = "button";
          restore.className = "mt-1 w-full text-left text-[10px] font-bold text-slate-400 hover:text-slate-200";
          restore.textContent = "Restore database to new workspace";
          restore.addEventListener("click", () => restoreInput.click());
          storageCard.append(restore);
        }
      }
    } catch (error) {
      console.error("Vestra workspace bootstrap failed", error);
      showToast(`Workspace unavailable: ${String(error)}`);
    }
  };

  const ensureFileFolderPicker = () => {
    if (query("#file-folder-visible")) return;
    const upload = [...document.querySelectorAll("#files-section [data-toast]")]
      .find((button) => button.textContent?.includes("Upload file"));
    const source = query("#file-folder");
    if (!upload || !source) return;
    const picker = document.createElement("select");
    picker.id = "file-folder-visible";
    picker.className = "soft-button h-8 px-2 text-[10px] font-bold";
    picker.setAttribute("aria-label", "Folder for imported files");
    [...source.options].forEach((option) => picker.append(option.cloneNode(true)));
    picker.value = source.value;
    picker.addEventListener("change", () => { source.value = picker.value; });
    upload.parentElement?.insertBefore(picker, upload);
    const openFolder = document.createElement("button");
    openFolder.type = "button";
    openFolder.id = "open-files-folder";
    openFolder.className = "soft-button h-8 px-2.5 text-[10px] font-bold";
    openFolder.textContent = "Open folder";
    openFolder.addEventListener("click", async () => {
      try {
        await invoke("open_workspace_folder", { folder: source.value || "Files" });
        showToast(`Opened the local ${source.value || "Files"} folder.`);
      } catch (error) {
        showToast(String(error));
      }
    });
    upload.parentElement?.insertBefore(openFolder, upload);
  };

  document.addEventListener("submit", (event) => {
    if (event.target?.id === "note-form") { event.stopImmediatePropagation(); void handleNoteSubmit(event); }
    if (event.target?.id === "task-form") { event.stopImmediatePropagation(); void handleTaskSubmit(event); }
    if (event.target?.id === "chat-form") { event.stopImmediatePropagation(); void handleChatSubmit(event); }
    if (event.target?.id === "provider-form") { event.stopImmediatePropagation(); void handleProviderSubmit(event); }
  }, true);
  query("#file-input")?.addEventListener("change", (event) => { event.stopImmediatePropagation(); void importFiles(event); }, true);
  query("#file-folder-visible")?.addEventListener("change", (event) => {
    const folder = query("#file-folder");
    if (folder) folder.value = event.target.value;
  });
  query("#note-form")?.addEventListener("reset", () => { delete query("#note-form").dataset.editId; }, true);
  document.addEventListener("click", (event) => {
    const target = event.target instanceof Element ? event.target : null;
    if (!target) return;
    const nav = target.closest("[data-nav]");
    if (nav) {
      event.preventDefault();
      event.stopImmediatePropagation();
      document.querySelectorAll("[data-nav]").forEach((item) => { item.dataset.active = "false"; item.removeAttribute("aria-current"); });
      nav.dataset.active = "true";
      nav.setAttribute("aria-current", "page");
      const kind = nav.dataset.nav;
      query("#breadcrumb-label").textContent = nav.querySelector("span")?.textContent?.trim() || kind;
      if (kind === "overview") {
        closeRuntimeView();
        query("main")?.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { node.hidden = false; });
      } else if (["notes", "scrum", "files", "assistant"].includes(kind)) openModuleSection(kind);
      else if (kind === "settings") openDesktopSettings(); else openRuntimeView(kind);
      return;
    }
    const quick = target.closest("[data-quick-action]");
    if (quick) {
      event.preventDefault();
      event.stopImmediatePropagation();
      query("#quick-menu")?.setAttribute("hidden", "");
      const action = quick.dataset.quickAction;
      if (action === "New note") { query("#note-dialog").hidden = false; document.body.style.overflow = "hidden"; query("#note-title")?.focus(); }
      else if (action === "New task") { query("#task-dialog").hidden = false; document.body.style.overflow = "hidden"; query("#task-title")?.focus(); }
      else if (action === "Upload file") query("#file-input")?.click();
      return;
    }
    const askFile = target.closest("[data-ask-file]");
    if (askFile) {
      event.preventDefault();
      event.stopImmediatePropagation();
      focusAssistant(`Summarize ${askFile.dataset.askFile}`);
      return;
    }
    if (target.closest("#drawer-close")) {
      closeFileDrawer();
      return;
    }
    if (target.closest("#drawer-ask")) {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (state.activeFile) focusAssistant(`Summarize ${state.activeFile.name}`);
    }
    if (target.closest("#provider-test")) void handleProviderTest(event);
    if (target.closest("[data-quick-action=\"New note\"]")) openNoteDialogForCreate();
    if (target.closest("[data-prompt]")) focusAssistant(target.closest("[data-prompt]").dataset.prompt);
  }, true);
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (query("#runtime-view")) {
      event.preventDefault();
      closeRuntimeView();
      query('[data-nav="overview"]')?.click();
      return;
    }
    if (!query("#task-dialog")?.hidden) {
      closeTaskDialog();
      return;
    }
    const quickMenu = query("#quick-menu");
    if (quickMenu && !quickMenu.hidden) {
      quickMenu.hidden = true;
      query("#quick-add-button")?.setAttribute("aria-expanded", "false");
    }
  }, true);
  const drawerOpen = query("#file-drawer")?.querySelector(".soft-button:last-child");
  if (drawerOpen) {
    drawerOpen.id = "drawer-open";
    drawerOpen.removeAttribute("data-toast");
    drawerOpen.addEventListener("click", async (event) => {
      event.preventDefault();
      if (!state.activeFile) return;
      try {
        await invoke("open_file_asset", { fileId: fileId(state.activeFile) });
        showToast("Opened with the default desktop application.");
      } catch (error) {
        showToast(String(error));
      }
    });
  }
  query("#file-drawer")?.addEventListener("click", (event) => { if (event.target === query("#file-drawer")) closeFileDrawer(); });
  query("#chat-input")?.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      query("#chat-form")?.requestSubmit();
    }
  });

  window.vestraDesktop = { ...(window.vestraDesktop || {}), invoke, state, reload: loadWorkspace };
  window.vestraUi = { ...(window.vestraUi || {}), showToast, reload: loadWorkspace };
  void loadWorkspace();
})();

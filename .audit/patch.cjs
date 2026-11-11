const fs = require("node:fs");

const patch = (file, pairs) => {
  let text = fs.readFileSync(file, "utf8");
  for (const [label, from, to] of pairs) {
    const count = text.split(from).length - 1;
    if (count !== 1) throw new Error(`${label}: expected 1 match, found ${count}`);
    text = text.replace(from, to);
    console.log(`ok  ${label}`);
  }
  fs.writeFileSync(file, text);
};

patch("index.html", [
  ["remove dead Focus mode CTA",
   `A little progress adds up.</div></div><button class="soft-button inline-flex items-center gap-1.5 px-3 text-[10px] font-bold" type="button" data-toast="Focus mode would open a distraction-free view.">Focus mode <i data-lucide="arrow-up-right" class="h-3.5 w-3.5"></i></button></div></article>`,
   `A little progress adds up.</div></div></div></article>`],
]);

patch("desktop-runtime.js", [
  ["module view show/hide",
   `  const closeRuntimeView = () => {
    query("#runtime-view")?.remove();
    query("main")?.classList.remove("runtime-page-open");
    document.querySelectorAll("main > section, main > footer").forEach((node) => { node.hidden = false; });
  };

  const openModuleSection = (kind) => {
    const targets = { notes: "#notes-section", scrum: "#scrum-section", files: "#files-section", assistant: "#assistant-section" };
    const section = query(targets[kind]);
    const main = query("main");
    if (!section || !main) return;
    closeRuntimeView();
    main.classList.add("runtime-page-open");
    main.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { node.hidden = node !== section; });
    section.hidden = false;
    section.classList.add("module-page-active");
    section.tabIndex = -1;
    section.focus({ preventScroll: true });
  };`,
   `  const closeRuntimeView = () => {
    query("#runtime-view")?.remove();
    query("main")?.classList.remove("runtime-page-open");
    document.querySelectorAll("main > section, main > footer").forEach((node) => { node.hidden = false; node.style.gridColumn = ""; });
    document.querySelectorAll("[data-module-hidden]").forEach((node) => { node.hidden = false; delete node.dataset.moduleHidden; });
  };

  const openModuleSection = (kind) => {
    const targets = { notes: "#notes-section", scrum: "#scrum-section", files: "#files-section", assistant: "#assistant-section" };
    const section = query(targets[kind]);
    const main = query("main");
    if (!section || !main) return;
    closeRuntimeView();
    const group = section.closest("main > section") || section;
    main.querySelectorAll(":scope > section, :scope > footer").forEach((node) => { node.hidden = node !== group; });
    if (group !== section) [...group.children].forEach((node) => { if (node === section) return; node.hidden = true; node.dataset.moduleHidden = "true"; });
    section.hidden = false;
    section.style.gridColumn = "1 / -1";
    section.tabIndex = -1;
    section.focus({ preventScroll: true });
  };`],

  ["wire workspace search",
   `  const openDesktopSettings = () => {`,
   `  const escapeHtml = (value) => String(value).replace(/[&<>'"]/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", "'": "&#39;", '"': "&quot;" }[character]));

  const openSearchResults = (term, hits) => {
    closeRuntimeView();
    const main = query("main");
    if (!main) return;
    const results = Array.isArray(hits) ? hits : [];
    const rows = results.map((hit) => \`<div class="rounded-[10px] border border-white/10 bg-white/5 px-3 py-2 text-[11px] font-semibold text-zinc-200">\${escapeHtml(hit.title)}<span class="ml-2 text-[10px] font-medium text-zinc-500">\${escapeHtml(hit.entity_type || "")}</span></div>\`).join("");
    const panel = document.createElement("div");
    panel.id = "runtime-view";
    panel.className = "runtime-page";
    panel.setAttribute("role", "region");
    panel.setAttribute("aria-labelledby", "runtime-view-title");
    panel.innerHTML = \`<div class="runtime-page-head"><div><p class="eyebrow">Workspace search</p><h2 id="runtime-view-title">\${results.length ? "Matches" : "No matches"}</h2><p>\${results.length} local result\${results.length === 1 ? "" : "s"} for “\${escapeHtml(term)}”.</p></div><div class="runtime-page-actions"><span class="runtime-page-status">SQLite</span></div></div><div class="runtime-page-body">\${rows ? \`<div class="grid gap-2">\${rows}</div>\` : \`<p class="text-[12px] leading-6 text-zinc-300">Nothing in notes, tasks, or files matches that query.</p>\`}</div>\`;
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

  const openDesktopSettings = () => {`],

  ["escape closes quick add menu",
   `  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && query("#runtime-view")) {
      event.preventDefault();
      closeRuntimeView();
      query('[data-nav="overview"]')?.click();
    }
  }, true);`,
   `  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (query("#runtime-view")) {
      event.preventDefault();
      closeRuntimeView();
      query('[data-nav="overview"]')?.click();
      return;
    }
    const quickMenu = query("#quick-menu");
    if (quickMenu && !quickMenu.hidden) {
      quickMenu.hidden = true;
      query("#quick-add-button")?.setAttribute("aria-expanded", "false");
    }
  }, true);`],
]);

console.log("patch applied");

const fs = require("node:fs");
const file = "desktop-runtime.js";
let text = fs.readFileSync(file, "utf8");

const from = `  const closeRuntimeView = () => {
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
  };`;

const to = `  const closeRuntimeView = () => {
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
  };`;

const count = text.split(from).length - 1;
if (count !== 1) throw new Error(`expected 1 match, found ${count}`);
fs.writeFileSync(file, text.replace(from, to));
console.log("ok  module hide/show via tracked inline display");

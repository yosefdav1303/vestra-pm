const fs = require("node:fs");
const file = "desktop-runtime.js";
let text = fs.readFileSync(file, "utf8");
const edits = [
  ["add task dialog close + wiring",
   `  const closeFileDrawer = () => {
    const drawer = query("#file-drawer");
    if (drawer) drawer.hidden = true;
    document.body.style.overflow = "";
  };`,
   `  const closeFileDrawer = () => {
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
  query("#task-dialog")?.addEventListener("click", (event) => { if (event.target === query("#task-dialog")) closeTaskDialog(); });`],

  ["close task dialog after save",
   `      await invoke("create_task", payload);
      query("#task-cancel")?.click();`,
   `      await invoke("create_task", payload);
      closeTaskDialog();`],

  ["escape closes task dialog",
   `    const quickMenu = query("#quick-menu");
    if (quickMenu && !quickMenu.hidden) {`,
   `    if (!query("#task-dialog")?.hidden) {
      closeTaskDialog();
      return;
    }
    const quickMenu = query("#quick-menu");
    if (quickMenu && !quickMenu.hidden) {`],
];
for (const [label, from, to] of edits) {
  const count = text.split(from).length - 1;
  if (count !== 1) throw new Error(`${label}: expected 1 match, found ${count}`);
  text = text.replace(from, to);
  console.log(`ok  ${label}`);
}
fs.writeFileSync(file, text);

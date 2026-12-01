import * as XLSX from "xlsx";
import type { Task } from "@/renderer/lib/ipc/schemas";

function stamp(unix: number | null): string {
  if (!unix) return "";
  return new Date(unix * 1000).toLocaleString("sv-SE").replace("T", " ");
}

/** Ekspor task yang sedang terlihat ke workbook Excel yang bisa difilter/diolah lagi. */
export function exportTasksToExcel(
  tasks: Task[],
  projectName: Map<number, string>,
  sprintName: Map<number, string>,
): string {
  const rows = tasks.map((task) => ({
    id: task.id,
    code: task.requirement || `TSK-${String(task.id).padStart(3, "0")}`,
    title: task.title,
    status: task.status,
    priority: task.priority,
    project: task.projectId ? (projectName.get(task.projectId) ?? "") : "",
    sprint: task.sprintId ? (sprintName.get(task.sprintId) ?? "") : "",
    owner: task.owner,
    due_date: stamp(task.dueDate),
    estimate: task.estimate,
    requirement: task.requirement,
    completed_at: stamp(task.completedAt),
    updated_at: stamp(task.updatedAt),
    description: task.description,
  }));
  const sheet = XLSX.utils.json_to_sheet(rows);
  sheet["!cols"] = [
    { wch: 8 },
    { wch: 12 },
    { wch: 42 },
    { wch: 14 },
    { wch: 10 },
    { wch: 24 },
    { wch: 20 },
    { wch: 16 },
    { wch: 20 },
    { wch: 10 },
    { wch: 14 },
    { wch: 20 },
    { wch: 20 },
    { wch: 60 },
  ];
  if (rows.length > 0) {
    sheet["!autofilter"] = {
      ref: XLSX.utils.encode_range({
        s: { r: 0, c: 0 },
        e: { r: rows.length, c: 13 },
      }),
    };
  }
  const book = XLSX.utils.book_new();
  XLSX.utils.book_append_sheet(book, sheet, "Tasks");
  const filename = `vestra-tasks-${new Date().toISOString().slice(0, 10)}.xlsx`;
  XLSX.writeFile(book, filename);
  return filename;
}

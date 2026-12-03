import {
  Check,
  FileText,
  Search,
  SquareCheck,
  Trash2,
  Undo2,
} from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Crumbs } from "@/renderer/components/app/topbar";
import {
  useDeleteNote,
  useNotes,
  usePurgeNote,
  useRestoreNote,
  useTrashedNotes,
  useUpdateNote,
} from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import {
  useDeleteTask,
  usePurgeTask,
  useRestoreTask,
  useTasks,
  useTrashedTasks,
} from "@/renderer/hooks/use-tasks";
import { formatRelative } from "@/renderer/lib/format";
import { t } from "@/renderer/lib/i18n";
import { cn } from "@/renderer/lib/utils";

type Kind = "note" | "task";
type Row = {
  key: string;
  kind: Kind;
  id: number;
  name: string;
  origin: string;
  at: number;
};
type Tab = "archived" | "trash";

export function ArchivePage() {
  const notes = useNotes();
  const tasks = useTasks();
  const projects = useProjects();
  const updateNote = useUpdateNote();
  const deleteNote = useDeleteNote();
  const restoreTask = useRestoreTask();
  const deleteTask = useDeleteTask();
  const purgeTask = usePurgeTask();
  const trashed = useTrashedNotes();
  const trashedTasks = useTrashedTasks();
  const restoreNote = useRestoreNote();
  const purgeNote = usePurgeNote();
  const [tab, setTab] = useState<Tab>("archived");
  const [type, setType] = useState<"all" | Kind>("all");
  const [term, setTerm] = useState("");
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [confirm, setConfirm] = useState<string | null>(null);

  const projectName = new Map(
    (projects.data ?? []).map((project) => [project.id, project.name]),
  );
  const archived: Row[] = [
    ...(notes.data ?? [])
      .filter((note) => note.folder === "Archive")
      .map(
        (note): Row => ({
          key: `note-${note.id}`,
          kind: "note",
          id: note.id,
          name: note.title,
          origin: t("Pages"),
          at: note.updatedAt,
        }),
      ),
    ...(tasks.data ?? [])
      .filter((task) => task.status === "cancelled")
      .map(
        (task): Row => ({
          key: `task-${task.id}`,
          kind: "task",
          id: task.id,
          name: task.title,
          origin:
            (task.projectId !== null && projectName.get(task.projectId)) || "—",
          at: task.updatedAt,
        }),
      ),
  ].sort((a, b) => b.at - a.at);
  const trash: Row[] = [
    ...(trashed.data ?? []).map(
      (note): Row => ({
        key: `note-${note.id}`,
        kind: "note",
        id: note.id,
        name: note.title,
        origin: note.folder || "—",
        at: note.deletedAt ?? note.updatedAt,
      }),
    ),
    ...(trashedTasks.data ?? []).map(
      (task): Row => ({
        key: `task-${task.id}`,
        kind: "task",
        id: task.id,
        name: task.title,
        origin:
          (task.projectId !== null && projectName.get(task.projectId)) || "—",
        at: task.deletedAt ?? task.updatedAt,
      }),
    ),
  ].sort((a, b) => b.at - a.at);

  const needle = term.trim().toLowerCase();
  const rows = (tab === "archived" ? archived : trash)
    .filter((row) => (type === "all" ? true : row.kind === type))
    .filter((row) => (needle ? row.name.toLowerCase().includes(needle) : true));
  const chosen = rows.filter((row) => picked.has(row.key));

  // Note arsip dipulihkan ke Inbox dengan isi yang sama persis; task kembali ke Todo.
  const restore = (row: Row) => {
    if (tab === "trash") {
      if (row.kind === "task") return restoreTask.mutate(row.id);
      return restoreNote.mutate(row.id);
    }
    if (row.kind === "task") return restoreTask.mutate(row.id);
    const note = (notes.data ?? []).find((item) => item.id === row.id);
    if (!note) return;
    updateNote.mutate(
      {
        id: note.id,
        input: {
          title: note.title,
          folder: "Inbox",
          tags: note.tags,
          body: note.body,
        },
      },
      { onSuccess: () => toast.success(t("Note restored to Inbox")) },
    );
  };
  const remove = (row: Row) => {
    if (tab === "trash") {
      if (row.kind === "task") purgeTask.mutate(row.id);
      else purgeNote.mutate(row.id);
    } else if (row.kind === "note") deleteNote.mutate(row.id);
    else deleteTask.mutate(row.id);
  };
  const switchTab = (next: Tab) => {
    setTab(next);
    setPicked(new Set());
    setConfirm(null);
  };
  const toggle = (key: string) =>
    setPicked((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  const removable = chosen;

  return (
    <div className="col" style={{ height: "100%", gap: 12 }}>
      <Crumbs items={["Library", "Archive"]} />
      <div className="row">
        <h1 className="h1" style={{ fontSize: 22 }}>
          Archive
        </h1>
        <span className="mut">
          {t("Items in Trash are deleted permanently after 3 days")}
        </span>
        <span className="sp row">
          <label className="searchpill">
            <Search />
            <input
              className="inp grow"
              value={term}
              onChange={(event) => setTerm(event.target.value)}
              placeholder={t("Search the archive")}
              aria-label={t("Search the archive")}
            />
          </label>
          {confirm === "empty" ? (
            <button
              type="button"
              className="btn red"
              onClick={() => {
                for (const row of trash) {
                  if (row.kind === "task") purgeTask.mutate(row.id);
                  else purgeNote.mutate(row.id);
                }
                setConfirm(null);
              }}
              onBlur={() => setConfirm(null)}
            >
              <Trash2 />
              {t("Delete permanently")} {trash.length} {t("items?")}
            </button>
          ) : (
            <button
              type="button"
              className="btn"
              disabled={trash.length === 0}
              onClick={() => {
                switchTab("trash");
                setConfirm("empty");
              }}
            >
              <Trash2 />
              {t("Empty trash")}
            </button>
          )}
        </span>
      </div>
      <div className="tabs">
        <button
          type="button"
          className={cn("tab", tab === "archived" && "on")}
          onClick={() => switchTab("archived")}
        >
          {t("Archived")} <span className="dim">{archived.length}</span>
        </button>
        <button
          type="button"
          className={cn("tab", tab === "trash" && "on")}
          onClick={() => switchTab("trash")}
        >
          {t("Trash")} <span className="dim">{trash.length}</span>
        </button>
        <span className="sp row" style={{ paddingBottom: 5 }}>
          {(
            [
              ["all", t("All types")],
              ["note", t("Pages")],
              ["task", "Task"],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              className={cn("btn sm", type !== id && "g")}
              aria-pressed={type === id}
              onClick={() => setType(id)}
            >
              {label}
            </button>
          ))}
        </span>
      </div>
      <div className="arch-list">
        {trashed.error && tab === "trash" ? (
          <p className="red">{trashed.error.message}</p>
        ) : rows.length === 0 ? (
          <p className="mut" style={{ padding: "18px 4px" }}>
            {tab === "trash" ? t("Trash is empty.") : t("Nothing archived.")}
          </p>
        ) : (
          <table className="db">
            <thead>
              <tr>
                <th style={{ width: 34 }} />
                <th>{t("Name")}</th>
                <th>{t("Type")}</th>
                <th>{t("Original location")}</th>
                <th>{tab === "trash" ? t("Deleted") : t("Archived")}</th>
                <th style={{ width: 210 }} />
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => {
                const on = picked.has(row.key);
                const Icon = row.kind === "note" ? FileText : SquareCheck;
                return (
                  <tr key={row.key} className={cn(on && "sel")}>
                    <td>
                      <button
                        type="button"
                        className={cn("cb", on && "pick")}
                        aria-pressed={on}
                        aria-label={t("Select {0}", row.name)}
                        onClick={() => toggle(row.key)}
                      >
                        {on ? <Check /> : null}
                      </button>
                    </td>
                    <td>
                      <span className="row">
                        <span className="pg-ic">
                          <Icon />
                        </span>
                        <b className="trunc" style={{ fontWeight: 600 }}>
                          {row.name}
                        </b>
                      </span>
                    </td>
                    <td>
                      <span className="chip sq">
                        {row.kind === "note" ? t("Pages") : "Task"}
                      </span>
                    </td>
                    <td className="mut">{row.origin}</td>
                    <td className="mut">{formatRelative(row.at)}</td>
                    <td>
                      <span className="row">
                        <button
                          type="button"
                          className="btn sm"
                          onClick={() => restore(row)}
                        >
                          {t("Restore")}
                        </button>
                        {tab === "trash" ? (
                          confirm === row.key ? (
                            <button
                              type="button"
                              className="btn sm red"
                              onClick={() => {
                                remove(row);
                                setConfirm(null);
                              }}
                            >
                              {t("Really delete permanently?")}
                            </button>
                          ) : (
                            <button
                              type="button"
                              className="btn g sm"
                              onClick={() => setConfirm(row.key)}
                            >
                              {t("Delete permanently")}
                            </button>
                          )
                        ) : (
                          <button
                            type="button"
                            className="btn g sm"
                            onClick={() => remove(row)}
                          >
                            {t("Delete")}
                          </button>
                        )}
                      </span>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>
      {chosen.length > 0 ? (
        <div className="row arch-bulk">
          <span>
            {chosen.length} {t("selected")}
          </span>
          <button
            type="button"
            className="btn sm"
            onClick={() => {
              for (const row of chosen) restore(row);
              setPicked(new Set());
            }}
          >
            <Undo2 />
            {t("Restore")}
          </button>
          {tab === "archived" && removable.length > 0 ? (
            <button
              type="button"
              className="btn sm red"
              onClick={() => {
                for (const row of removable) remove(row);
                setPicked(new Set());
              }}
            >
              <Trash2 />
              {t("Move to trash")}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

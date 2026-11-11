import { useQuery } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";

type WorkspaceStatus = {
  root: string;
  database: string;
  folders: string[];
  schema_version: number;
  has_provider: boolean;
};

type Note = { id: number; title: string };
type Task = { id: number; title: string; needs_triage: boolean };
type Project = { id: number; name: string };
type Sprint = { id: number; name: string };
type FileAsset = { id: number; name: string };

type Snapshot = {
  workspace: WorkspaceStatus;
  notes: Note[];
  tasks: Task[];
  projects: Project[];
  sprints: Sprint[];
  files: FileAsset[];
};

const isTauri = "__TAURI_INTERNALS__" in window;

async function loadSnapshot(): Promise<Snapshot> {
  if (!isTauri) {
    throw new Error(
      "Renderer ini berjalan di browser, bukan di dalam Tauri. Jalankan `bun run dev` untuk membuka window desktop."
    );
  }

  const workspace = await invoke<WorkspaceStatus>("bootstrap_workspace");
  const [notes, tasks, projects, sprints, files] = await Promise.all([
    invoke<Note[]>("list_notes"),
    invoke<Task[]>("list_tasks"),
    invoke<Project[]>("list_projects"),
    invoke<Sprint[]>("list_sprints"),
    invoke<FileAsset[]>("list_file_assets")
  ]);

  return { workspace, notes, tasks, projects, sprints, files };
}

const describeError = (error: unknown) =>
  error instanceof Error ? error.message : String(error);

export function BootstrapProof() {
  const { data, isPending, error } = useQuery({
    queryKey: ["workspace", "bootstrap"],
    queryFn: loadSnapshot
  });

  const pendingTriage = data?.tasks.filter((task) => task.needs_triage).length ?? 0;

  return (
    <main className="shell">
      <p className="eyebrow">Fase 1 · fondasi renderer</p>
      <h1>React renderer tersambung</h1>
      <p className="lead">
        Halaman ini membaca data nyata dari backend Rust lewat <code>invoke</code>. Kalau angka di
        bawah cocok dengan workspace-mu, jalur IPC, TanStack Query, dan TypeScript sudah bekerja.
      </p>

      <div className="status">
        <span className={`dot ${error ? "bad" : data ? "ok" : ""}`} />
        {isPending ? "Menghubungi backend…" : error ? "Gagal terhubung" : "SQLite terbaca"}
      </div>

      {error ? (
        <div className="card error">
          <strong>Backend tidak merespons.</strong>
          <p>{describeError(error)}</p>
        </div>
      ) : null}

      {data ? (
        <>
          <section className="card">
            <h2>Workspace</h2>
            <div className="rows">
              <div className="row">
                <span>Root</span>
                <span>{data.workspace.root}</span>
              </div>
              <div className="row">
                <span>Database</span>
                <span>{data.workspace.database}</span>
              </div>
              <div className="row">
                <span>Skema</span>
                <span>v{data.workspace.schema_version}</span>
              </div>
              <div className="row">
                <span>Provider</span>
                <span>{data.workspace.has_provider ? "terkonfigurasi" : "belum dikonfigurasi"}</span>
              </div>
              <div className="row">
                <span>Folder</span>
                <span>{data.workspace.folders.join(" · ")}</span>
              </div>
            </div>
          </section>

          <section className="card">
            <h2>Isi database</h2>
            <div className="counts">
              <div className="count">
                <strong>{data.notes.length}</strong>
                <span>notes</span>
              </div>
              <div className="count">
                <strong>{data.tasks.length}</strong>
                <span>tasks</span>
              </div>
              <div className="count">
                <strong>{pendingTriage}</strong>
                <span>perlu triage</span>
              </div>
              <div className="count">
                <strong>{data.projects.length}</strong>
                <span>projects</span>
              </div>
              <div className="count">
                <strong>{data.sprints.length}</strong>
                <span>sprints</span>
              </div>
              <div className="count">
                <strong>{data.files.length}</strong>
                <span>files</span>
              </div>
            </div>
          </section>
        </>
      ) : null}

      <p className="hint">
        Renderer legacy masih utuh dan bisa dijalankan dengan <code>bun run legacy:dev</code> sampai
        semua modul mencapai parity.
      </p>
    </main>
  );
}

import {
  Bell,
  CalendarDays,
  Database,
  Gauge,
  HardDriveDownload,
  Info,
  Keyboard,
  MonitorPlay,
  Music4,
  Plus,
  Search,
  Sparkles,
  Sun,
  Timer,
} from "lucide-react";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Crumbs } from "@/renderer/components/app/topbar";
import {
  useProviderSettings,
  useSaveProviderSettings,
} from "@/renderer/hooks/use-settings";
import { useWorkspace } from "@/renderer/hooks/use-workspace";
import type { ProviderSettings } from "@/renderer/lib/ipc/schemas";
import {
  checkWorkspaceIntegrity,
  exportWorkspaceBackup,
  exportWorkspaceCopy,
  openWorkspaceFolder,
  restoreWorkspaceBackup,
} from "@/renderer/lib/ipc/workspace";
import {
  loadNotchSettings,
  NOTCH_TABS,
  type NotchSettings,
  saveNotchSettings,
} from "@/renderer/lib/notch-settings";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

type Section =
  | "notch"
  | "shortcuts"
  | "workspace"
  | "backup"
  | "provider"
  | "about";

const NAV: Array<{
  group: string;
  items: Array<[Section, string, typeof Info]>;
}> = [
  {
    group: "Aplikasi",
    items: [
      ["notch", "Notch", MonitorPlay],
      ["shortcuts", "Pintasan", Keyboard],
    ],
  },
  {
    group: "Data",
    items: [
      ["workspace", "Workspace", Database],
      ["backup", "Backup & restore", HardDriveDownload],
      ["provider", "AI provider", Sparkles],
    ],
  },
  { group: "Lainnya", items: [["about", "Tentang", Info]] },
];
const TAB_ICONS = [Sun, Plus, Timer, Music4, CalendarDays, Search, Bell, Gauge];
const SHORTCUTS: Array<[string, string[]]> = [
  ["Buka pencarian dan perintah", ["Ctrl", "K"]],
  ["Simpan halaman sekarang", ["Ctrl", "S"]],
  ["Menu blok di editor", ["/"]],
  ["Inbox: item berikutnya / sebelumnya", ["J", "K"]],
  ["Inbox: simpan item terpilih", ["E"]],
  ["Inbox: arsipkan", ["X"]],
  ["Inbox: jadikan note", ["N"]],
];

function Switch({
  on,
  label,
  onChange,
}: {
  on: boolean;
  label: string;
  onChange: (next: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      className={cn("sw", on && "on")}
      onClick={() => onChange(!on)}
    >
      <i />
    </button>
  );
}

function SetRow({
  title,
  note,
  children,
}: {
  title: string;
  note?: string;
  children: ReactNode;
}) {
  return (
    <div className="row set-row">
      <div className="grow">
        <b style={{ fontWeight: 600 }}>{title}</b>
        {note ? <p className="note">{note}</p> : null}
      </div>
      {children}
    </div>
  );
}

const providerPresets: Record<
  ProviderSettings["kind"],
  { name: string; model: string; url: string }
> = {
  openai: {
    name: "OpenAI",
    model: "gpt-4o-mini",
    url: "https://api.openai.com/v1",
  },
  anthropic: {
    name: "Anthropic",
    model: "claude-sonnet-4-5",
    url: "https://api.anthropic.com/v1",
  },
  google: {
    name: "Google",
    model: "gemini-2.0-flash",
    url: "https://generativelanguage.googleapis.com/v1beta",
  },
  ollama: { name: "Ollama", model: "llama3.1", url: "http://localhost:11434" },
};

export function SettingsPage() {
  const [notch, setNotch] = useState(loadNotchSettings);
  const updateNotch = (patch: Partial<NotchSettings>) => {
    const next = { ...notch, ...patch };
    setNotch(next);
    try {
      saveNotchSettings(next);
    } catch {
      toast.error("Pengaturan Notch tidak bisa disimpan.");
    }
  };
  const workspace = useWorkspace();
  const provider = useProviderSettings();
  const save = useSaveProviderSettings();
  const apiKey = useUiStore((state) => state.apiKey);
  const setApiKey = useUiStore((state) => state.setApiKey);
  const restoreInput = useRef<HTMLInputElement>(null);

  const [form, setForm] = useState<ProviderSettings>({
    kind: "openai",
    name: providerPresets.openai.name,
    model: providerPresets.openai.model,
    url: providerPresets.openai.url,
  });
  const [busy, setBusy] = useState<string | null>(null);
  const [integrity, setIntegrity] = useState<string>("");
  const [section, setSection] = useState<Section>("notch");

  useEffect(() => {
    if (provider.data) setForm(provider.data);
  }, [provider.data]);

  const changeKind = (kind: ProviderSettings["kind"]) => {
    setForm({ kind, ...providerPresets[kind] });
  };

  const run = async (label: string, task: () => Promise<string>) => {
    setBusy(label);
    try {
      const message = await task();
      toast.success(message);
      return message;
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
      return "";
    } finally {
      setBusy(null);
    }
  };

  const onRestore = async (file: File | undefined) => {
    if (!file) return;
    setBusy("restore");
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const path = await restoreWorkspaceBackup(bytes);
      toast.success(`Snapshot dipulihkan ke ${path}`);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
      if (restoreInput.current) restoreInput.current.value = "";
    }
  };

  const info = workspace.data;
  const title = NAV.flatMap((group) => group.items).find(
    ([id]) => id === section,
  )?.[1];
  const pillText = notch.pillOverdue
    ? "1 terlambat"
    : notch.pillAgenda
      ? "3 hari ini"
      : new Date().toLocaleTimeString("id-ID", {
          hour: "2-digit",
          minute: "2-digit",
        });

  return (
    <div className="set">
      <Crumbs items={["Settings", title ?? ""]} />
      <div className="set-nav">
        {NAV.map((group, index) => (
          <div key={group.group}>
            <div
              className="eyebrow"
              style={{ padding: index ? "14px 8px 6px" : "0 8px 6px" }}
            >
              {group.group}
            </div>
            {group.items.map(([id, label, Icon]) => (
              <button
                key={id}
                type="button"
                className={cn("ni", section === id && "on")}
                onClick={() => setSection(id)}
              >
                <Icon />
                {label}
              </button>
            ))}
          </div>
        ))}
      </div>
      <div className="set-main">
        <div className="col" style={{ gap: 0, minWidth: 0 }}>
          {section === "notch" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                Notch
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                Atur isi dan perilaku notch di tengah atas layar. Berlaku
                langsung.
              </p>
              <SetRow
                title="Task terlambat di pil"
                note="Prioritas tertinggi saat kolaps"
              >
                <Switch
                  on={notch.pillOverdue}
                  label="Tampilkan jumlah task terlambat di pil"
                  onChange={(value) => updateNotch({ pillOverdue: value })}
                />
              </SetRow>
              <SetRow
                title="Timer fokus di pil"
                note="Sisa waktu sesi yang berjalan"
              >
                <Switch
                  on={notch.pillFocus}
                  label="Tampilkan timer fokus di pil"
                  onChange={(value) => updateNotch({ pillFocus: value })}
                />
              </SetRow>
              <SetRow
                title="Agenda hari ini di pil"
                note="Jumlah task yang jatuh tempo hari ini"
              >
                <Switch
                  on={notch.pillAgenda}
                  label="Tampilkan jumlah task hari ini di pil"
                  onChange={(value) => updateNotch({ pillAgenda: value })}
                />
              </SetRow>
              <SetRow
                title="Lirik saat musik diputar"
                note="LRCLIB, hanya judul dan artis yang dikirim"
              >
                <Switch
                  on={notch.pillLyrics}
                  label="Tampilkan lirik berjalan di pil"
                  onChange={(value) => updateNotch({ pillLyrics: value })}
                />
              </SetRow>
              <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
                Tab panel — pilih yang terbuka pertama
              </div>
              <div
                className="col"
                style={{ gap: 6 }}
                role="radiogroup"
                aria-label="Tab saat Notch dibuka"
              >
                {NOTCH_TABS.map((label, index) => {
                  const Icon = TAB_ICONS[index];
                  const on = notch.defaultTab === index;
                  return (
                    // biome-ignore lint/a11y/useSemanticElements: baris kartu utuh jadi target klik, input radio tidak bisa memuat ikon dan chip
                    <button
                      key={label}
                      type="button"
                      role="radio"
                      aria-checked={on}
                      className={cn("card row set-tab", on && "on")}
                      onClick={() => updateNotch({ defaultTab: index })}
                    >
                      <Icon className="mut" />
                      <span className="grow">{label}</span>
                      {on ? (
                        <span className="chip g">dibuka pertama</span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            </>
          ) : null}

          {section === "shortcuts" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                Pintasan
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                Pintasan keyboard yang aktif di jendela utama.
              </p>
              {SHORTCUTS.map(([label, keys]) => (
                <SetRow key={label} title={label}>
                  <span className="row" style={{ gap: 4 }}>
                    {keys.map((key) => (
                      <span key={key} className="kbd">
                        {key}
                      </span>
                    ))}
                  </span>
                </SetRow>
              ))}
            </>
          ) : null}

          {section === "workspace" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                Workspace
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                Semua data tersimpan lokal di folder ini.
              </p>
              <SetRow title="Root">
                <span className="mut set-path">{info?.root ?? "—"}</span>
              </SetRow>
              <SetRow title="Database">
                <span className="mut set-path">{info?.database ?? "—"}</span>
              </SetRow>
              <SetRow title="Skema SQLite">
                <span className="chip sq">v{info?.schemaVersion ?? "—"}</span>
              </SetRow>
              <SetRow title="Provider AI tersimpan">
                <span className={cn("chip", info?.hasProvider && "g")}>
                  {info?.hasProvider ? "ya" : "belum"}
                </span>
              </SetRow>
              <div className="row" style={{ marginTop: 14 }}>
                <button
                  type="button"
                  className="btn"
                  onClick={() => run("open", () => openWorkspaceFolder(""))}
                >
                  Buka folder
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() =>
                    run("open", () => openWorkspaceFolder("Exports"))
                  }
                >
                  Buka Exports
                </button>
              </div>
              {info?.folders?.length ? (
                <div
                  className="row"
                  style={{ marginTop: 14, flexWrap: "wrap", gap: 6 }}
                >
                  {info.folders.map((folder) => (
                    <span key={folder} className="chip sq">
                      {folder}
                    </span>
                  ))}
                </div>
              ) : null}
            </>
          ) : null}

          {section === "backup" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                Backup &amp; restore
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                Restore tidak pernah menimpa workspace aktif; snapshot
                dipulihkan ke folder Restored-&lt;timestamp&gt;.
              </p>
              <SetRow
                title="Export backup SQLite"
                note="Salinan database ke folder Exports"
              >
                <button
                  type="button"
                  className="btn sm"
                  disabled={busy !== null}
                  onClick={() =>
                    run("backup", async () => {
                      const path = await exportWorkspaceBackup();
                      return `Backup SQLite dibuat: ${path}`;
                    })
                  }
                >
                  {busy === "backup" ? "Membuat…" : "Export"}
                </button>
              </SetRow>
              <SetRow
                title="Export workspace copy"
                note="Database beserta file lampiran"
              >
                <button
                  type="button"
                  className="btn sm"
                  disabled={busy !== null}
                  onClick={() =>
                    run("copy", async () => {
                      const path = await exportWorkspaceCopy();
                      return `Workspace copy dibuat: ${path}`;
                    })
                  }
                >
                  {busy === "copy" ? "Menyalin…" : "Export"}
                </button>
              </SetRow>
              <SetRow
                title="Cek integritas"
                note="Menjalankan pemeriksaan SQLite"
              >
                <button
                  type="button"
                  className="btn sm"
                  disabled={busy !== null}
                  onClick={async () => {
                    const message = await run(
                      "integrity",
                      checkWorkspaceIntegrity,
                    );
                    if (message) setIntegrity(message);
                  }}
                >
                  {busy === "integrity" ? "Memeriksa…" : "Cek"}
                </button>
              </SetRow>
              <SetRow
                title="Restore snapshot"
                note="Pilih file .db hasil backup"
              >
                <input
                  ref={restoreInput}
                  type="file"
                  accept=".db,application/x-sqlite3"
                  hidden
                  onChange={(event) => onRestore(event.target.files?.[0])}
                />
                <button
                  type="button"
                  className="btn sm"
                  disabled={busy !== null}
                  onClick={() => restoreInput.current?.click()}
                >
                  {busy === "restore" ? "Memulihkan…" : "Pilih file"}
                </button>
              </SetRow>
              {integrity ? <pre className="set-pre">{integrity}</pre> : null}
            </>
          ) : null}

          {section === "provider" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                AI provider
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                Hanya dipakai Assistant. API key hidup di memori sesi ini dan
                tidak pernah ditulis ke SQLite atau localStorage.
              </p>
              <SetRow title="Provider">
                <span className="row" style={{ gap: 5 }}>
                  {Object.entries(providerPresets).map(([kind, preset]) => (
                    <button
                      key={kind}
                      type="button"
                      className={cn("chip sq", form.kind === kind && "pick")}
                      aria-pressed={form.kind === kind}
                      onClick={() =>
                        changeKind(kind as ProviderSettings["kind"])
                      }
                    >
                      {preset.name}
                    </button>
                  ))}
                </span>
              </SetRow>
              <SetRow title="Model">
                <input
                  className="set-inp"
                  aria-label="Model"
                  value={form.model}
                  onChange={(event) =>
                    setForm({ ...form, model: event.target.value })
                  }
                  placeholder="gpt-4o-mini"
                />
              </SetRow>
              <SetRow title="Label">
                <input
                  className="set-inp"
                  aria-label="Label"
                  value={form.name}
                  onChange={(event) =>
                    setForm({ ...form, name: event.target.value })
                  }
                  placeholder="OpenAI"
                />
              </SetRow>
              <SetRow title="Base URL">
                <input
                  className="set-inp"
                  aria-label="Base URL"
                  value={form.url}
                  onChange={(event) =>
                    setForm({ ...form, url: event.target.value })
                  }
                  placeholder="https://api.openai.com/v1"
                />
              </SetRow>
              <SetRow
                title={`API key${form.kind === "ollama" ? " (tidak wajib)" : ""}`}
                note="Hilang saat aplikasi ditutup"
              >
                <input
                  className="set-inp"
                  aria-label="API key"
                  type="password"
                  value={apiKey}
                  onChange={(event) => setApiKey(event.target.value)}
                  placeholder="Hanya disimpan di memori"
                  autoComplete="off"
                />
              </SetRow>
              <div className="row" style={{ marginTop: 14 }}>
                <button
                  type="button"
                  className="btn p"
                  disabled={
                    save.isPending || !form.model.trim() || !form.url.trim()
                  }
                  onClick={() => save.mutate(form)}
                >
                  {save.isPending ? "Menyimpan…" : "Simpan provider"}
                </button>
              </div>
            </>
          ) : null}

          {section === "about" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                Tentang
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                Vestra PM, workspace lokal untuk catatan dan pekerjaan.
              </p>
              <SetRow title="Antarmuka">
                <span className="mut">React 18 · TypeScript · Tailwind v4</span>
              </SetRow>
              <SetRow title="Backend">
                <span className="mut">Tauri 2 · Rust · SQLite</span>
              </SetRow>
              <SetRow title="Penyimpanan">
                <span className="mut">Lokal di perangkat ini</span>
              </SetRow>
            </>
          ) : null}
        </div>
        <div className="col" style={{ gap: 10 }}>
          <div className="eyebrow">Pratinjau</div>
          <div className="stage card set-stage">
            <div className="pill" style={{ width: 250 }}>
              <i className={cn("dot", notch.pillOverdue ? "r" : "g")} />
              <span>{pillText}</span>
              {notch.pillOverdue && notch.pillAgenda ? (
                <small>· 3 hari ini</small>
              ) : null}
              {notch.pillFocus ? (
                <span className="sp row" style={{ gap: 5 }}>
                  <Timer
                    style={{ width: 12, height: 12, color: "var(--amber)" }}
                  />
                  18:12
                </span>
              ) : null}
            </div>
          </div>
          <div className="card pad">
            <div className="row">
              <b>Workspace</b>
              <span className="sp okc">
                SQLite skema v{info?.schemaVersion ?? "—"}
              </span>
            </div>
            <p className="note set-path">{info?.root ?? "—"}</p>
          </div>
        </div>
      </div>
    </div>
  );
}

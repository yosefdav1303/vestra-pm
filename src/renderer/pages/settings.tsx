import {
  CheckCircle2,
  CircleAlert,
  Copy,
  Database,
  Download,
  FolderOpen,
  HardDriveDownload,
  KeyRound,
  Loader2,
  Save,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/renderer/components/ui/button";
import { Input } from "@/renderer/components/ui/input";
import { Label } from "@/renderer/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import {
  useProviderSettings,
  useSaveProviderSettings,
} from "@/renderer/hooks/use-settings";
import { useWorkspace } from "@/renderer/hooks/use-workspace";
import { formatSize } from "@/renderer/lib/format";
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
import { useUiStore } from "@/renderer/stores/ui-store";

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

  return (
    <div className="grid gap-4">
      <header>
        <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
          System
        </p>
        <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
          Settings
        </h1>
        <p className="mt-1.5 max-w-2xl text-[12px] leading-6 text-muted-foreground">
          Provider AI hanya dipakai Assistant. API key hidup di memori sesi ini
          dan tidak pernah ditulis ke SQLite atau localStorage.
        </p>
      </header>

      <div className="grid gap-4 xl:grid-cols-2">
        <section className="rounded-xl border border-border/70 bg-card/40 p-4">
          <div className="mb-3 flex items-center gap-2">
            <KeyRound className="size-4 text-muted-foreground" />
            <h2 className="text-[13px] font-extrabold">AI provider</h2>
          </div>

          <div className="grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="provider-kind">Provider</Label>
              <Select
                value={form.kind}
                onValueChange={(value) =>
                  changeKind(value as ProviderSettings["kind"])
                }
              >
                <SelectTrigger id="provider-kind" className="h-9 text-[12px]">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {Object.entries(providerPresets).map(([kind, preset]) => (
                    <SelectItem key={kind} value={kind}>
                      {preset.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>

            <div className="grid grid-cols-2 gap-3">
              <div className="grid gap-1.5">
                <Label htmlFor="provider-model">Model</Label>
                <Input
                  id="provider-model"
                  value={form.model}
                  onChange={(event) =>
                    setForm({ ...form, model: event.target.value })
                  }
                  placeholder="gpt-4o-mini"
                  className="h-9 text-[12px]"
                />
              </div>
              <div className="grid gap-1.5">
                <Label htmlFor="provider-name">Label</Label>
                <Input
                  id="provider-name"
                  value={form.name}
                  onChange={(event) =>
                    setForm({ ...form, name: event.target.value })
                  }
                  placeholder="OpenAI"
                  className="h-9 text-[12px]"
                />
              </div>
            </div>

            <div className="grid gap-1.5">
              <Label htmlFor="provider-url">Base URL</Label>
              <Input
                id="provider-url"
                value={form.url}
                onChange={(event) =>
                  setForm({ ...form, url: event.target.value })
                }
                placeholder="https://api.openai.com/v1"
                className="h-9 text-[12px]"
              />
            </div>

            <div className="grid gap-1.5">
              <Label htmlFor="provider-key">
                API key {form.kind === "ollama" ? "(tidak wajib)" : ""}
              </Label>
              <Input
                id="provider-key"
                type="password"
                value={apiKey}
                onChange={(event) => setApiKey(event.target.value)}
                placeholder="Hanya disimpan di memori"
                className="h-9 text-[12px]"
                autoComplete="off"
              />
              <p className="text-[10px] text-muted-foreground">
                Hilang saat aplikasi ditutup. Tidak ada credential vault di
                versi ini.
              </p>
            </div>

            <Button
              size="sm"
              className="h-9 text-[11.5px]"
              disabled={
                save.isPending || !form.model.trim() || !form.url.trim()
              }
              onClick={() => save.mutate(form)}
            >
              {save.isPending ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <Save className="size-3.5" />
              )}
              Simpan provider
            </Button>
          </div>
        </section>

        <div className="grid gap-4">
          <section className="rounded-xl border border-border/70 bg-card/40 p-4">
            <div className="mb-3 flex items-center gap-2">
              <Database className="size-4 text-muted-foreground" />
              <h2 className="text-[13px] font-extrabold">Workspace</h2>
            </div>

            <dl className="grid gap-2 text-[11.5px]">
              <div className="flex items-start justify-between gap-3">
                <dt className="text-muted-foreground">Root</dt>
                <dd className="max-w-[65%] break-all text-right font-medium">
                  {workspace.data?.root ?? "—"}
                </dd>
              </div>
              <div className="flex items-start justify-between gap-3">
                <dt className="text-muted-foreground">Database</dt>
                <dd className="max-w-[65%] break-all text-right font-medium">
                  {workspace.data?.database ?? "—"}
                </dd>
              </div>
              <div className="flex items-center justify-between gap-3">
                <dt className="text-muted-foreground">Skema</dt>
                <dd className="font-medium">
                  v{workspace.data?.schemaVersion ?? "—"}
                </dd>
              </div>
              <div className="flex items-center justify-between gap-3">
                <dt className="text-muted-foreground">Provider tersimpan</dt>
                <dd className="flex items-center gap-1.5 font-medium">
                  {workspace.data?.hasProvider ? (
                    <>
                      <CheckCircle2 className="size-3.5 text-emerald-400" /> ya
                    </>
                  ) : (
                    <>
                      <CircleAlert className="size-3.5 text-muted-foreground" />{" "}
                      belum
                    </>
                  )}
                </dd>
              </div>
            </dl>

            <div className="mt-3 flex flex-wrap gap-2">
              <Button
                variant="outline"
                size="sm"
                className="h-8 text-[10.5px]"
                onClick={() => run("open", () => openWorkspaceFolder(""))}
              >
                <FolderOpen className="size-3.5" /> Buka folder
              </Button>
              <Button
                variant="outline"
                size="sm"
                className="h-8 text-[10.5px]"
                onClick={() =>
                  run("open", () => openWorkspaceFolder("Exports"))
                }
              >
                <FolderOpen className="size-3.5" /> Exports
              </Button>
            </div>

            {workspace.data?.folders?.length ? (
              <div className="mt-3 flex flex-wrap gap-1.5 border-t border-border/60 pt-2.5">
                {workspace.data.folders.map((folder) => (
                  <span
                    key={folder}
                    className="rounded-full bg-secondary px-2 py-0.5 text-[9.5px] font-bold text-muted-foreground"
                  >
                    {folder}
                  </span>
                ))}
              </div>
            ) : null}
          </section>

          <section className="rounded-xl border border-border/70 bg-card/40 p-4">
            <div className="mb-3 flex items-center gap-2">
              <ShieldCheck className="size-4 text-muted-foreground" />
              <h2 className="text-[13px] font-extrabold">
                Backup &amp; restore
              </h2>
            </div>

            <div className="grid gap-2">
              <Button
                variant="outline"
                size="sm"
                className="h-9 justify-start text-[11px]"
                disabled={busy !== null}
                onClick={() =>
                  run("backup", async () => {
                    const path = await exportWorkspaceBackup();
                    return `Backup SQLite dibuat: ${path}`;
                  })
                }
              >
                <Download className="size-3.5" /> Export backup SQLite
              </Button>
              <Button
                variant="outline"
                size="sm"
                className="h-9 justify-start text-[11px]"
                disabled={busy !== null}
                onClick={() =>
                  run("copy", async () => {
                    const path = await exportWorkspaceCopy();
                    return `Workspace copy dibuat: ${path}`;
                  })
                }
              >
                <Copy className="size-3.5" /> Export workspace copy
              </Button>
              <Button
                variant="outline"
                size="sm"
                className="h-9 justify-start text-[11px]"
                disabled={busy !== null}
                onClick={async () => {
                  const message = await run(
                    "integrity",
                    checkWorkspaceIntegrity,
                  );
                  if (message) setIntegrity(message);
                }}
              >
                <HardDriveDownload className="size-3.5" /> Cek integritas
              </Button>

              <input
                ref={restoreInput}
                type="file"
                accept=".db,application/x-sqlite3"
                className="hidden"
                onChange={(event) => onRestore(event.target.files?.[0])}
              />
              <Button
                variant="outline"
                size="sm"
                className="h-9 justify-start text-[11px]"
                disabled={busy !== null}
                onClick={() => restoreInput.current?.click()}
              >
                {busy === "restore" ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <Download className="size-3.5" />
                )}
                Restore snapshot
              </Button>
            </div>

            {integrity ? (
              <pre className="mt-2.5 max-h-24 overflow-auto whitespace-pre-wrap rounded-lg border border-border/60 bg-background/60 p-2 text-[10px] leading-5 text-muted-foreground">
                {integrity}
              </pre>
            ) : null}

            <p className="mt-2.5 text-[10px] leading-5 text-muted-foreground">
              Restore tidak pernah menimpa workspace aktif; snapshot dipulihkan
              ke folder{" "}
              <span className="font-bold">Restored-&lt;timestamp&gt;</span>.
            </p>
          </section>
        </div>
      </div>

      <section className="rounded-xl border border-border/70 bg-card/40 p-4">
        <h2 className="text-[13px] font-extrabold">Notch</h2>
        <p className="mt-1 text-[11px] leading-5 text-muted-foreground">
          Berlaku langsung di jendela Notch. Urutan prioritas pil: terlambat,
          fokus, agenda, lirik, lalu jam.
        </p>
        <div className="mt-3 grid gap-3 md:grid-cols-[220px_minmax(0,1fr)]">
          <div>
            <Label htmlFor="notch-default-tab" className="text-[11px]">
              Tab saat dibuka
            </Label>
            <select
              id="notch-default-tab"
              value={notch.defaultTab}
              onChange={(event) =>
                updateNotch({ defaultTab: Number(event.target.value) })
              }
              className="mt-1 h-8 w-full rounded-md border border-border bg-background px-2 text-[11.5px] text-foreground dark:[color-scheme:dark]"
            >
              {NOTCH_TABS.map((label, index) => (
                <option key={label} value={index}>
                  {label}
                </option>
              ))}
            </select>
          </div>
          <div className="grid content-start gap-1.5 sm:grid-cols-2">
            {(
              [
                ["pillOverdue", "Tampilkan jumlah task terlambat di pil"],
                ["pillFocus", "Tampilkan timer fokus di pil"],
                ["pillAgenda", "Tampilkan jumlah task hari ini di pil"],
                ["pillLyrics", "Tampilkan lirik berjalan di pil"],
              ] as const
            ).map(([key, label]) => (
              <label
                key={key}
                className="flex items-center gap-2 rounded-lg border border-border/60 px-2.5 py-2 text-[11.5px]"
              >
                <input
                  type="checkbox"
                  className="size-[14px] accent-foreground"
                  checked={notch[key]}
                  onChange={(event) =>
                    updateNotch({ [key]: event.target.checked })
                  }
                />
                {label}
              </label>
            ))}
          </div>
        </div>
      </section>

      <section className="rounded-xl border border-border/70 bg-card/40 p-4">
        <h2 className="text-[13px] font-extrabold">Tentang build ini</h2>
        <p className="mt-1.5 text-[11.5px] leading-6 text-muted-foreground">
          Renderer baru memakai React 18, TypeScript, Vite, Tailwind v4,
          shadcn/ui, Zustand, TanStack Query, dan React Router. Backend tetap
          Rust + SQLite, jadi semua data lama tetap terbaca.{" "}
          {formatSize(0) === "0 B" ? "" : ""}
        </p>
      </section>
    </div>
  );
}

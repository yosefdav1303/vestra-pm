import { useQueryClient } from "@tanstack/react-query";
import { getVersion } from "@tauri-apps/api/app";
import { emit } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  Bell,
  CalendarDays,
  Database,
  FileDown,
  FileUp,
  Gauge,
  HardDriveDownload,
  Info,
  Keyboard,
  MonitorPlay,
  Music4,
  Palette,
  Plus,
  RefreshCw,
  Search,
  Sparkles,
  Sun,
  Timer,
} from "lucide-react";
import {
  type ReactNode,
  useCallback,
  useEffect,
  useRef,
  useState,
} from "react";
import { useLocation } from "react-router-dom";
import { toast } from "sonner";
import { AiConnections } from "@/renderer/components/app/ai-connections";
import { Crumbs } from "@/renderer/components/app/topbar";
import {
  useProviderSettings,
  useSaveProviderSettings,
} from "@/renderer/hooks/use-settings";
import { useWorkspace } from "@/renderer/hooks/use-workspace";
import {
  installGithubSkills,
  readCustomSkills,
  removeCustomSkill,
  type Skill,
} from "@/renderer/lib/assistant-skills";
import { importMarkdown } from "@/renderer/lib/blocks";
import { printDocument } from "@/renderer/lib/document-html";
import { formatRelative, formatSize } from "@/renderer/lib/format";
import { dateLocale, getLang, plural, setLang, t } from "@/renderer/lib/i18n";
import {
  aiCustomDeleteKey,
  aiCustomKey,
  aiCustomSaveKey,
} from "@/renderer/lib/ipc/ai";
import { call, isDesktop } from "@/renderer/lib/ipc/client";
import { openExternal } from "@/renderer/lib/ipc/integrations";
import { createNote, listNotes } from "@/renderer/lib/ipc/notes";
import type { ProviderSettings } from "@/renderer/lib/ipc/schemas";
import { createTask, listTasks } from "@/renderer/lib/ipc/tasks";
import {
  autoUpdateEnabled,
  checkUpdate,
  downloadUpdate,
  launchUpdate,
  setAutoUpdate,
  type UpdateInfo,
} from "@/renderer/lib/ipc/updates";
import {
  type BackupSafetyStatus,
  backupSafetyStatus,
  backupWorkspaceNow,
  checkWorkspaceIntegrity,
  exportNotesMarkdownZip,
  exportWorkspaceBackup,
  exportWorkspaceCopy,
  exportWorkspaceJson,
  listWorkspaceSnapshots,
  moveWorkspace,
  openWorkspaceFolder,
  restoreWorkspaceBackup,
  restoreWorkspaceBackupFile,
  restoreWorkspaceSnapshot,
  type WorkspaceSnapshot,
} from "@/renderer/lib/ipc/workspace";
import {
  loadNotchSettings,
  NOTCH_SETTINGS_KEY,
  NOTCH_SIZES,
  NOTCH_TABS,
  type NotchSettings,
  saveNotchSettings,
} from "@/renderer/lib/notch-settings";
import { getName, setName } from "@/renderer/lib/profile";
import { queryKeys } from "@/renderer/lib/query/keys";
import { parseReleaseNotes } from "@/renderer/lib/release-notes";
import { exportTasksToExcel } from "@/renderer/lib/task-export";
import {
  getPalette,
  getTheme,
  PALETTES,
  setPalette,
  setTheme,
  type Theme,
} from "@/renderer/lib/theme";
import { cn } from "@/renderer/lib/utils";
import { useFocusStore } from "@/renderer/stores/focus-store";
import { useUiStore } from "@/renderer/stores/ui-store";

type Section =
  | "appearance"
  | "notch"
  | "shortcuts"
  | "workspace"
  | "backup"
  | "provider"
  | "updates"
  | "about";

const NAV: Array<{
  group: string;
  items: Array<[Section, string, typeof Info]>;
}> = [
  {
    group: t("App"),
    items: [
      ["appearance", t("Appearance"), Palette],
      ["notch", "Notch", MonitorPlay],
      ["shortcuts", t("Shortcuts"), Keyboard],
    ],
  },
  {
    group: "Data",
    items: [
      ["workspace", "Workspace", Database],
      ["backup", "Backup & restore", HardDriveDownload],
      ["provider", t("AI provider"), Sparkles],
    ],
  },
  {
    group: t("Other"),
    items: [
      ["updates", t("Updates"), RefreshCw],
      ["about", t("About"), Info],
    ],
  },
];
const TAB_ICONS = [Sun, Plus, Timer, Music4, CalendarDays, Search, Bell, Gauge];
const SHORTCUTS: Array<[string, string[]]> = [
  [t("Open search and commands"), ["Ctrl", "K"]],
  [t("Save the current page"), ["Ctrl", "S"]],
  [t("Block menu in the editor"), ["/"]],
  [t("Notes: previous / next line"), ["↑", "↓"]],
  [t("Quick add: save"), ["Ctrl", "Enter"]],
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

function providerModelsUrl(settings: ProviderSettings): string {
  const base = settings.url.replace(/\/+$/, "");
  if (settings.kind === "ollama") return `${base}/api/tags`;
  return `${base}/models`;
}

async function detectProviderModels(
  settings: ProviderSettings,
  key: string,
): Promise<string[]> {
  const url = new URL(providerModelsUrl(settings));
  if (settings.kind === "google" && key) url.searchParams.set("key", key);
  const headers: Record<string, string> = {};
  if (key && settings.kind !== "google") {
    if (settings.kind === "anthropic") {
      headers["x-api-key"] = key;
      headers["anthropic-version"] = "2023-06-01";
    } else headers.authorization = `Bearer ${key}`;
  }
  const response = await fetch(url, { headers });
  if (!response.ok) return [];
  const data: unknown = await response.json();
  if (typeof data !== "object" || data === null) return [];
  const record = data as Record<string, unknown>;
  const rows =
    settings.kind === "ollama" ? record.models : (record.data ?? record.models);
  if (!Array.isArray(rows)) return [];
  return rows
    .map((item) => {
      if (typeof item !== "object" || item === null) return "";
      const row = item as { id?: unknown; name?: unknown };
      const value =
        typeof row.id === "string"
          ? row.id
          : typeof row.name === "string"
            ? row.name
            : "";
      return value.replace(/^models\//, "");
    })
    .filter(Boolean)
    .sort();
}

function SetRow({
  title,
  note,
  children,
}: {
  title: string;
  note?: string;
  children?: ReactNode;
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

function parseCsvRows(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let quoted = false;
  for (let index = 0; index < text.length; index += 1) {
    const char = text[index];
    if (quoted) {
      if (char === '"' && text[index + 1] === '"') {
        cell += '"';
        index += 1;
      } else if (char === '"') quoted = false;
      else cell += char;
    } else if (char === '"') quoted = true;
    else if (char === ",") {
      row.push(cell.trim());
      cell = "";
    } else if (char === "\n" || char === "\r") {
      if (char === "\r" && text[index + 1] === "\n") index += 1;
      row.push(cell.trim());
      cell = "";
      if (row.some((value) => value !== "")) rows.push(row);
      row = [];
    } else cell += char;
  }
  row.push(cell.trim());
  if (row.some((value) => value !== "")) rows.push(row);
  return rows;
}

function csvPriority(value: string): string {
  const priority = value.trim().toLowerCase();
  return ["low", "medium", "high", "urgent"].includes(priority)
    ? priority
    : "medium";
}

export function SettingsPage() {
  const [notch, setNotch] = useState(loadNotchSettings);
  useEffect(() => {
    const onStorage = (event: StorageEvent) => {
      if (event.key === NOTCH_SETTINGS_KEY) setNotch(loadNotchSettings());
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);
  const updateNotch = (patch: Partial<NotchSettings>) => {
    // Baca ulang dulu: Notch bisa mengubah setelan (mis. kota cuaca) sendiri.
    const next = { ...loadNotchSettings(), ...patch };
    setNotch(next);
    try {
      saveNotchSettings(next);
    } catch {
      toast.error(t("Notch settings could not be saved."));
    }
  };
  const workspace = useWorkspace();
  const provider = useProviderSettings();
  const save = useSaveProviderSettings();
  const queryClient = useQueryClient();
  const importNotesRef = useRef<HTMLInputElement>(null);
  const importTasksRef = useRef<HTMLInputElement>(null);
  const [safety, setSafety] = useState<BackupSafetyStatus | null>(null);
  const [snapshots, setSnapshots] = useState<WorkspaceSnapshot[]>([]);
  const [previewSnapshot, setPreviewSnapshot] = useState<string | null>(null);
  const apiKey = useUiStore((state) => state.apiKey);
  const setApiKey = useUiStore((state) => state.setApiKey);
  const restoreInput = useRef<HTMLInputElement>(null);

  const [form, setForm] = useState<ProviderSettings>({
    kind: "openai",
    name: providerPresets.openai.name,
    model: providerPresets.openai.model,
    url: providerPresets.openai.url,
  });
  const [detectedModels, setDetectedModels] = useState<string[]>([]);
  const [skillRepo, setSkillRepo] = useState("");
  const [assistantSkills, setAssistantSkills] = useState<Skill[]>(() =>
    readCustomSkills(),
  );
  const [busy, setBusy] = useState<string | null>(null);
  const [integrity, setIntegrity] = useState<string>("");
  const [section, setSection] = useState<Section>("appearance");
  // Notifikasi versi baru membuka /settings?section=updates.
  const { search } = useLocation();
  useEffect(() => {
    if (new URLSearchParams(search).get("section") === "updates") {
      setSection("updates");
    }
  }, [search]);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updateError, setUpdateError] = useState("");
  const [version, setVersion] = useState("");
  useEffect(() => {
    getVersion()
      .then(setVersion)
      .catch(() => undefined);
  }, []);
  const [autoUpdate, setAutoUpdateState] = useState(autoUpdateEnabled);

  const installSkills = async () => {
    const repo = skillRepo.trim();
    if (!repo) return;
    setBusy("skills");
    try {
      const installed = await installGithubSkills(repo);
      setAssistantSkills(readCustomSkills());
      setSkillRepo("");
      toast.success(t("{0} skills installed", installed.length));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const lookForUpdate = async () => {
    setBusy("update-check");
    setUpdateError("");
    try {
      setUpdate(await checkUpdate());
    } catch (error) {
      setUpdateError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  // Membuka bagian Updates langsung memeriksa sekali, supaya tombol
  // "Update now" muncul tanpa klik tambahan.
  const checkedOnOpen = useRef(false);
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs once when the section opens
  useEffect(() => {
    if (section !== "updates" || checkedOnOpen.current) return;
    checkedOnOpen.current = true;
    void lookForUpdate();
  }, [section]);

  // Halaman Notes sudah menyimpan ketikan saat ditinggalkan, jadi di sini
  // aman menutup aplikasi untuk installer.
  const installUpdate = async () => {
    if (!update) return;
    if (!update.installable) {
      void openExternal(update.page).catch(() => undefined);
      return;
    }
    setBusy("update-install");
    setUpdateError("");
    try {
      await downloadUpdate();
      // Pengguna pindah halaman selama unduhan: jangan tutup aplikasi di
      // tengah pekerjaannya.
      if (!mounted.current) {
        toast(t("Update downloaded. Open Settings → Updates to install it."));
        return;
      }
      await launchUpdate();
    } catch (error) {
      setUpdateError(error instanceof Error ? error.message : String(error));
      setBusy(null);
    }
  };

  const [theme, setThemeState] = useState<Theme>(getTheme);
  const [palette, setPaletteState] = useState(getPalette);
  const [autostart, setAutostart] = useState<{
    supported: boolean;
    enabled: boolean;
  } | null>(null);
  useEffect(() => {
    call<{ supported: boolean; enabled: boolean }>("get_autostart")
      .then(setAutostart)
      .catch(() => setAutostart(null));
  }, []);
  const [profileName, setProfileName] = useState(getName);

  useEffect(() => {
    if (provider.data) setForm(provider.data);
  }, [provider.data]);

  useEffect(() => {
    aiCustomKey()
      .then((key) => {
        if (key) setApiKey(key);
      })
      .catch(() => undefined);
  }, [setApiKey]);

  const loadDataSafety = useCallback(async () => {
    try {
      const [status, points] = await Promise.all([
        backupSafetyStatus(),
        listWorkspaceSnapshots(),
      ]);
      setSafety(status);
      setSnapshots(points);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  }, []);

  useEffect(() => {
    if (section !== "backup") return;
    void loadDataSafety();
  }, [section, loadDataSafety]);

  const refreshSafety = async (action: () => Promise<unknown>, key: string) => {
    setBusy(key);
    try {
      await action();
      await loadDataSafety();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  const importMarkdownFiles = async (files: File[]) => {
    let done = 0;
    for (const file of files) {
      try {
        const name = file.name
          .replace(/\.(md|markdown|txt)$/i, "")
          .replace(/\s+[0-9a-f]{32}$/i, "");
        const page = importMarkdown(await file.text(), name || t("Untitled"));
        await createNote({
          title: page.title,
          folder: "",
          tags: "",
          body: page.body || page.title,
          parentId: null,
        });
        done += 1;
      } catch {
        toast.error(t("{0} could not be imported.", file.name));
      }
    }
    if (done > 0) {
      await queryClient.invalidateQueries({ queryKey: queryKeys.notes });
      toast.success(
        done === 1 ? t("1 page imported.") : t("{0} pages imported.", done),
      );
    }
  };

  const importTasksCsv = async (file: File) => {
    const rows = parseCsvRows(await file.text());
    if (rows.length < 2) {
      toast.error(t("The CSV file does not contain tasks"));
      return;
    }
    const headers = rows[0].map((value) => value.toLowerCase());
    const indexOf = (...names: string[]) =>
      headers.findIndex((value) => names.includes(value));
    const titleIndex = indexOf("title", "task", "name");
    if (titleIndex < 0) {
      toast.error(t("The CSV file needs a title column"));
      return;
    }
    const descriptionIndex = indexOf("description", "notes", "body");
    const priorityIndex = indexOf("priority");
    let done = 0;
    let failed = 0;
    for (const row of rows.slice(1)) {
      const title = row[titleIndex]?.trim();
      if (!title) continue;
      try {
        await createTask({
          title,
          description:
            descriptionIndex >= 0 ? (row[descriptionIndex] ?? "") : "",
          priority:
            priorityIndex >= 0
              ? csvPriority(row[priorityIndex] ?? "")
              : "medium",
          projectId: null,
          sprintId: null,
        });
        done += 1;
      } catch {
        failed += 1;
      }
    }
    await queryClient.invalidateQueries({ queryKey: queryKeys.tasks });
    if (done > 0) toast.success(t("{0} tasks imported", done));
    if (failed > 0)
      toast.error(t("{0} task rows could not be imported", failed));
    if (done === 0 && failed === 0)
      toast.error(t("The CSV file does not contain tasks"));
  };

  useEffect(() => {
    if (section !== "provider" || !form.url.trim()) return;
    const timer = window.setTimeout(() => {
      void detectProviderModels(form, apiKey.trim())
        .then(setDetectedModels)
        .catch(() => setDetectedModels([]));
    }, 500);
    return () => window.clearTimeout(timer);
  }, [section, form, apiKey]);

  const exportAllNotesPdf = async () => {
    const notes = (await listNotes()).filter((note) => !note.deletedAt);
    if (notes.length === 0) {
      toast.error(t("No pages yet."));
      return;
    }
    const body = notes
      .map((note) => `# ${note.title}\n\n${note.body}`)
      .join("\n\n---\n\n");
    printDocument("Vestra notes", body);
  };

  const exportTasksExcelNow = async () => {
    const rows = await listTasks();
    const filename = exportTasksToExcel(rows, new Map(), new Map());
    toast.success(t("Tasks exported to {0}", filename));
  };

  const saveProvider = async () => {
    try {
      if (apiKey.trim()) await aiCustomSaveKey(apiKey);
      else await aiCustomDeleteKey();
      await save.mutateAsync(form);
      toast.success(t("AI provider settings saved"));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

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

  // Setelah pindah, jendela dimuat ulang supaya semua data dibaca dari
  // folder baru.
  const relocate = async (target: string) => {
    // Sesi fokus menyimpan id task dari workspace lama.
    if (useFocusStore.getState().running) {
      toast.error(t("Stop the focus timer before changing the location"));
      return;
    }
    setBusy("move");
    try {
      const moved = await moveWorkspace(target);
      toast.success(
        moved.adopted
          ? t("Now using the workspace already in {0}", moved.root)
          : t("Workspace copied to {0}", moved.root),
      );
      void emit("vestra:data-changed").catch(() => undefined);
      window.setTimeout(() => window.location.reload(), 1200);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
      setBusy(null);
    }
  };

  const chooseLocation = async () => {
    try {
      const picked = await open({
        directory: true,
        multiple: false,
        title: t("Choose a folder for your workspace"),
      });
      if (typeof picked === "string" && picked) await relocate(picked);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    }
  };

  const onRestore = async (file: File | undefined) => {
    if (!file) return;
    setBusy("restore");
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const path = await restoreWorkspaceBackup(bytes);
      if (path) toast.success(t("Snapshot restored to {0}", path));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
      if (restoreInput.current) restoreInput.current.value = "";
    }
  };

  const pickRestore = async () => {
    if (!isDesktop()) {
      restoreInput.current?.click();
      return;
    }
    setBusy("restore");
    try {
      const path = await restoreWorkspaceBackupFile();
      if (path) toast.success(t("Snapshot restored to {0}", path));
    } catch (error) {
      toast.error(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(null);
    }
  };

  const info = workspace.data;
  const title = NAV.flatMap((group) => group.items).find(
    ([id]) => id === section,
  )?.[1];
  const pillText = notch.pillOverdue
    ? t("1 overdue")
    : notch.pillAgenda
      ? t("3 today")
      : new Date().toLocaleTimeString(dateLocale(), {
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
                {t(
                  "Control what the notch at the top center of the screen shows and does. Applies immediately.",
                )}
              </p>
              {autostart?.supported ? (
                <SetRow
                  title={t("Start with Windows")}
                  note={t(
                    "After sign-in Vestra runs in the background and only the Notch appears.",
                  )}
                >
                  <Switch
                    on={autostart.enabled}
                    label={t("Start Vestra when Windows starts")}
                    onChange={(value) => {
                      call<{ supported: boolean; enabled: boolean }>(
                        "set_autostart",
                        { enabled: value },
                      )
                        .then(setAutostart)
                        .catch((error) =>
                          toast.error(
                            error instanceof Error
                              ? error.message
                              : String(error),
                          ),
                        );
                    }}
                  />
                </SetRow>
              ) : null}
              <SetRow
                title={t("Overdue tasks in the pill")}
                note={t("Highest priority when collapsed")}
              >
                <Switch
                  on={notch.pillOverdue}
                  label={t("Show overdue task count in the pill")}
                  onChange={(value) => updateNotch({ pillOverdue: value })}
                />
              </SetRow>
              <SetRow
                title={t("Focus timer in the pill")}
                note={t("Time left in the running session")}
              >
                <Switch
                  on={notch.pillFocus}
                  label={t("Show focus timer in the pill")}
                  onChange={(value) => updateNotch({ pillFocus: value })}
                />
              </SetRow>
              <SetRow
                title={t("Today's agenda in the pill")}
                note={t("Number of tasks due today")}
              >
                <Switch
                  on={notch.pillAgenda}
                  label={t("Show today's task count in the pill")}
                  onChange={(value) => updateNotch({ pillAgenda: value })}
                />
              </SetRow>
              <SetRow
                title={t("Lyrics while music plays")}
                note={t("LRCLIB, only title and artist are sent")}
              >
                <Switch
                  on={notch.pillLyrics}
                  label={t("Show running lyrics in the pill")}
                  onChange={(value) => updateNotch({ pillLyrics: value })}
                />
              </SetRow>
              <SetRow
                title={t("Weather city")}
                note={t(
                  "Shows temperature and conditions in the Notch. Only the city name is sent to Open-Meteo. Leave empty to turn weather off.",
                )}
              >
                <input
                  className="inp set-name"
                  aria-label={t("Weather city")}
                  placeholder={t("e.g. Jakarta")}
                  maxLength={60}
                  key={notch.weatherCity}
                  defaultValue={notch.weatherCity}
                  onBlur={(event) =>
                    updateNotch({ weatherCity: event.target.value.trim() })
                  }
                  onKeyDown={(event) => {
                    if (event.key === "Enter") event.currentTarget.blur();
                  }}
                />
              </SetRow>
              <SetRow
                title={t("Notch style")}
                note={t(
                  "Bar sits on the screen edge; the islands float below it",
                )}
              >
                <span className="row" style={{ gap: 5 }}>
                  {(
                    [
                      ["bar", "Notch bar"],
                      ["island", "Dynamic Island"],
                      ["glass", "Glass Island"],
                    ] as const
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      className={cn("chip sq", notch.style === id && "pick")}
                      aria-pressed={notch.style === id}
                      onClick={() => updateNotch({ style: id })}
                    >
                      {label}
                    </button>
                  ))}
                </span>
              </SetRow>
              <SetRow
                title={t("Notch size")}
                note={t(
                  "Make the notch smaller or larger. Applies immediately.",
                )}
              >
                <span className="row" style={{ gap: 5 }}>
                  {NOTCH_SIZES.map((size) => (
                    <button
                      key={size}
                      type="button"
                      className={cn("chip sq", notch.size === size && "pick")}
                      aria-pressed={notch.size === size}
                      onClick={() => updateNotch({ size })}
                    >
                      {Math.round(size * 100)}%
                    </button>
                  ))}
                </span>
              </SetRow>
              <SetRow
                title={t("When the cursor comes near")}
                note={
                  notch.behavior === "dodge"
                    ? t(
                        "The notch stays visible and moves out of the way so it never covers browser tabs. Touch the very top edge of the screen to open it.",
                      )
                    : notch.behavior === "hide"
                      ? t(
                          "With nothing to show, the notch tucks into the top edge. Move the cursor to the top center to bring it back.",
                        )
                      : t(
                          "The notch stays visible and opens as soon as you hover it.",
                        )
                }
              >
                <span className="row" style={{ gap: 6 }}>
                  {(
                    [
                      ["dodge", t("Step aside")],
                      ["hide", t("Hide when idle")],
                      ["always", t("Open on hover")],
                    ] as const
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      className={cn("chip sq", notch.behavior === id && "pick")}
                      aria-pressed={notch.behavior === id}
                      onClick={() => updateNotch({ behavior: id })}
                    >
                      {label}
                    </button>
                  ))}
                </span>
              </SetRow>
              <div className="eyebrow" style={{ margin: "18px 0 8px" }}>
                {t("Panel tabs: pick the one that opens first")}
              </div>
              <div
                className="col"
                style={{ gap: 6 }}
                role="radiogroup"
                aria-label={t("Tab shown when the Notch opens")}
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
                      <span className="grow">{t(label)}</span>
                      {on ? (
                        <span className="chip g">{t("opens first")}</span>
                      ) : null}
                    </button>
                  );
                })}
              </div>
            </>
          ) : null}

          {section === "appearance" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                {t("Appearance")}
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                {t("Language and theme of the main window.")}
              </p>
              <SetRow
                title={t("Your name")}
                note={t("Shown in the greeting on Home.")}
              >
                <input
                  className="inp set-name"
                  aria-label={t("Your name")}
                  maxLength={40}
                  value={profileName}
                  onChange={(event) => {
                    setProfileName(event.target.value);
                    setName(event.target.value);
                  }}
                />
              </SetRow>
              <SetRow
                title={t("Language")}
                note={t(
                  "Menu names stay in English. The app reloads to apply.",
                )}
              >
                <span className="row" style={{ gap: 5 }}>
                  {(
                    [
                      ["en", "English"],
                      ["id", "Indonesia"],
                    ] as const
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      className={cn("chip sq", getLang() === id && "pick")}
                      aria-pressed={getLang() === id}
                      onClick={() => {
                        if (getLang() !== id) setLang(id);
                      }}
                    >
                      {label}
                    </button>
                  ))}
                </span>
              </SetRow>
              <SetRow
                title={t("Theme")}
                note={t(
                  "Applies to this window only. The Notch always stays dark.",
                )}
              >
                <span className="row" style={{ gap: 5 }}>
                  {(
                    [
                      ["dark", t("Dark")],
                      ["light", t("Light")],
                    ] as const
                  ).map(([id, label]) => (
                    <button
                      key={id}
                      type="button"
                      className={cn("chip sq", theme === id && "pick")}
                      aria-pressed={theme === id}
                      onClick={() => {
                        setTheme(id);
                        setThemeState(id);
                      }}
                    >
                      {label}
                    </button>
                  ))}
                </span>
              </SetRow>
              <SetRow
                title={t("Color theme")}
                note={t("Each theme has a dark and a light version.")}
              />
              <div className="pal">
                {PALETTES.map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    className={cn(palette === item.id && "pick")}
                    aria-pressed={palette === item.id}
                    onClick={() => {
                      setPalette(item.id);
                      setPaletteState(item.id);
                    }}
                  >
                    <i style={{ background: item[theme].neutral }}>
                      <b style={{ background: item[theme].primary }} />
                    </i>
                    {item.name}
                  </button>
                ))}
              </div>
            </>
          ) : null}

          {section === "shortcuts" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                {t("Shortcuts")}
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                {t("Keyboard shortcuts active in the main window.")}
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
                {t("All data is stored locally in this folder.")}
              </p>
              <p className="note" style={{ margin: "-6px 0 12px" }}>
                {t(
                  "Changing the location copies your notes, files, and database to the new folder. The old folder is kept as a backup.",
                )}
              </p>
              <SetRow title="Root">
                <span className="mut set-path">{info?.root ?? "—"}</span>
              </SetRow>
              <SetRow title="Database">
                <span className="mut set-path">{info?.database ?? "—"}</span>
              </SetRow>
              <SetRow title={t("SQLite schema")}>
                <span className="chip sq">v{info?.schemaVersion ?? "—"}</span>
              </SetRow>
              <SetRow title={t("AI provider saved")}>
                <span className={cn("chip", info?.hasProvider && "g")}>
                  {info?.hasProvider ? t("yes") : t("not yet")}
                </span>
              </SetRow>
              <div className="row" style={{ marginTop: 14 }}>
                <button
                  type="button"
                  className="btn"
                  onClick={() => run("open", () => openWorkspaceFolder(""))}
                >
                  {t("Open folder")}
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() =>
                    run("open", () => openWorkspaceFolder("Exports"))
                  }
                >
                  {t("Open Exports")}
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={busy !== null}
                  onClick={chooseLocation}
                >
                  {t("Change location…")}
                </button>
                {info?.customRoot ? (
                  <button
                    type="button"
                    className="btn g"
                    disabled={busy !== null}
                    onClick={() => relocate("")}
                  >
                    {t("Use default folder")}
                  </button>
                ) : null}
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
              <input
                ref={importNotesRef}
                type="file"
                accept=".md,.markdown,.txt,text/markdown,text/plain"
                multiple
                hidden
                onChange={(event) => {
                  const files = Array.from(event.target.files ?? []);
                  event.target.value = "";
                  void importMarkdownFiles(files);
                }}
              />
              <input
                ref={importTasksRef}
                type="file"
                accept=".csv,text/csv"
                hidden
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  if (file) void importTasksCsv(file);
                }}
              />
              <div className="row safe-head" style={{ alignItems: "flex-end" }}>
                <div className="grow">
                  <h1 className="h1" style={{ fontSize: 22 }}>
                    {t("Data safety center")}
                  </h1>
                  <p className="mut" style={{ margin: "4px 0 0" }}>
                    {t(
                      "One portable backup for moving this workspace to another laptop. Restore never replaces current data.",
                    )}
                  </p>
                </div>
                <button
                  type="button"
                  className="btn sm p"
                  disabled={busy !== null}
                  onClick={() =>
                    void refreshSafety(async () => {
                      await backupWorkspaceNow();
                      const path = await exportWorkspaceCopy();
                      toast.success(
                        t("Portable workspace exported: {0}", path),
                      );
                      await openWorkspaceFolder("Exports");
                    }, "snapshot")
                  }
                >
                  {busy === "snapshot"
                    ? t("Exporting…")
                    : t("Back up & export")}
                </button>
              </div>

              <div className="safe-stats">
                <div className="card pad safe-stat">
                  <span className="eyebrow">{t("Last backup")}</span>
                  <b>
                    {safety?.lastBackupAt
                      ? formatRelative(safety.lastBackupAt)
                      : t("not yet")}
                  </b>
                  <span
                    className={cn(
                      "chip sq",
                      safety?.integrity === "ok" ? "g" : "amber",
                    )}
                  >
                    {safety?.integrity === "ok"
                      ? t("Healthy")
                      : t("Check needed")}
                  </span>
                </div>
                <div className="card pad safe-stat">
                  <span className="eyebrow">{t("Restore points kept")}</span>
                  <b>
                    {safety?.retentionDays ?? 30} {t("days")}
                  </b>
                  <span className="mut">
                    {safety?.snapshotCount ?? 0} {t("snapshots")} ·{" "}
                    {formatSize(safety?.totalBytes ?? 0)}
                  </span>
                </div>
                <div className="card pad safe-stat">
                  <span className="eyebrow">
                    {t("Portable export coverage")}
                  </span>
                  <b>100%</b>
                  <span className="row" style={{ gap: 4, flexWrap: "wrap" }}>
                    <span className="chip sq g">Notes</span>
                    <span className="chip sq g">Tasks</span>
                    <span className="chip sq g">Files</span>
                  </span>
                </div>
              </div>

              <details className="card pad backup-advanced">
                <summary>
                  <b>{t("Advanced restore, import, and recovery")}</b>
                  <span className="note">
                    {t(
                      "Restore creates a separate workspace copy and never overwrites current data.",
                    )}
                  </span>
                </summary>
                <div className="safe-lower">
                  <section className="card pad">
                    <div className="row">
                      <div className="grow">
                        <b>{t("Restore points")}</b>
                        <p className="note" style={{ margin: "3px 0 0" }}>
                          {t(
                            "Preview before restoring. Existing data is never overwritten silently.",
                          )}
                        </p>
                      </div>
                      <span className="chip sq blue">{snapshots.length}</span>
                    </div>
                    <div className="snap-list">
                      {snapshots.length === 0 ? (
                        <p className="note">
                          {t(
                            "No snapshots yet. Back up now to create the first restore point.",
                          )}
                        </p>
                      ) : (
                        snapshots.slice(0, 8).map((snapshot, index) => (
                          <div
                            key={snapshot.path}
                            className={cn("snap-row", index === 0 && "current")}
                          >
                            <span
                              className={cn("snap-icon", index === 0 && "ok")}
                            >
                              {index === 0 ? "✓" : "◷"}
                            </span>
                            <div className="grow" style={{ minWidth: 0 }}>
                              <b>
                                {index === 0
                                  ? t("Latest snapshot")
                                  : snapshot.name}
                              </b>
                              <span className="dim">
                                {formatRelative(snapshot.createdAt)} ·{" "}
                                {snapshot.noteCount}{" "}
                                {plural(snapshot.noteCount, "note")} ·{" "}
                                {snapshot.taskCount}{" "}
                                {plural(snapshot.taskCount, "task")} ·{" "}
                                {formatSize(snapshot.sizeBytes)}
                              </span>
                              {previewSnapshot === snapshot.path ? (
                                <span className="note">
                                  {t("Source:")} {snapshot.source} ·{" "}
                                  {t("Integrity:")} {snapshot.integrity} ·{" "}
                                  {t("Attachments:")}{" "}
                                  {snapshot.copiedAttachments}
                                  {snapshot.missingAttachments +
                                    snapshot.errorAttachments >
                                  0
                                    ? ` · ${t("Missing attachments:")} ${snapshot.missingAttachments + snapshot.errorAttachments}`
                                    : ""}{" "}
                                  · {snapshot.path}
                                </span>
                              ) : null}
                            </div>
                            <button
                              type="button"
                              className="btn sm"
                              onClick={() =>
                                setPreviewSnapshot(
                                  previewSnapshot === snapshot.path
                                    ? null
                                    : snapshot.path,
                                )
                              }
                            >
                              {t("Preview")}
                            </button>
                            <button
                              type="button"
                              className="btn sm"
                              disabled={busy !== null}
                              onClick={() =>
                                void refreshSafety(async () => {
                                  const path = await restoreWorkspaceSnapshot(
                                    snapshot.path,
                                  );
                                  toast.success(
                                    t("Snapshot restored to {0}", path),
                                  );
                                }, "restore-snapshot")
                              }
                            >
                              {busy === "restore-snapshot"
                                ? t("Restoring…")
                                : t("Restore")}
                            </button>
                          </div>
                        ))
                      )}
                    </div>
                    <p className="note" style={{ marginBottom: 0 }}>
                      {t(
                        "Restore modes: restore into a separate Restored folder, or choose a backup .db file manually.",
                      )}
                    </p>
                    <div className="row" style={{ marginTop: 8 }}>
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
                        onClick={() => void pickRestore()}
                      >
                        {busy === "restore"
                          ? t("Restoring…")
                          : t("Choose backup file")}
                      </button>
                    </div>
                  </section>

                  <div className="col" style={{ gap: 10 }}>
                    <section className="card pad">
                      <b>{t("Export center")}</b>
                      <p className="note" style={{ margin: "3px 0 8px" }}>
                        {t("Portable formats for backup and migration.")}
                      </p>
                      <div className="io-grid">
                        <div className="io-card">
                          <FileDown />
                          <b>{t("Markdown zip")}</b>
                          <span>
                            {t(
                              "Notes, folders, backlinks, and attachments metadata.",
                            )}
                          </span>
                          <button
                            type="button"
                            className="btn sm"
                            disabled={busy !== null}
                            onClick={() =>
                              run("export-md", exportNotesMarkdownZip).then(
                                (path) =>
                                  path &&
                                  toast.success(
                                    t("Markdown export created: {0}", path),
                                  ),
                              )
                            }
                          >
                            {t("Export")}
                          </button>
                        </div>
                        <div className="io-card">
                          <FileDown />
                          <b>{t("JSON workspace")}</b>
                          <span>
                            {t("Complete machine-readable snapshot.")}
                          </span>
                          <button
                            type="button"
                            className="btn sm"
                            disabled={busy !== null}
                            onClick={() =>
                              run("export-json", exportWorkspaceJson).then(
                                (path) =>
                                  path &&
                                  toast.success(
                                    t("JSON export created: {0}", path),
                                  ),
                              )
                            }
                          >
                            {t("Export")}
                          </button>
                        </div>
                        <div className="io-card">
                          <FileDown />
                          <b>{t("Excel tasks")}</b>
                          <span>
                            {t("Current tasks with project and sprint fields.")}
                          </span>
                          <button
                            type="button"
                            className="btn sm"
                            disabled={busy !== null}
                            onClick={() =>
                              void refreshSafety(
                                exportTasksExcelNow,
                                "export-xlsx",
                              )
                            }
                          >
                            {t("Export")}
                          </button>
                        </div>
                        <div className="io-card">
                          <FileDown />
                          <b>{t("PDF notes")}</b>
                          <span>
                            {t("Selected pages for reading or sharing.")}
                          </span>
                          <button
                            type="button"
                            className="btn sm"
                            disabled={busy !== null}
                            onClick={() => void exportAllNotesPdf()}
                          >
                            {t("Print")}
                          </button>
                        </div>
                      </div>
                      <div
                        className="row"
                        style={{ marginTop: 8, flexWrap: "wrap" }}
                      >
                        <button
                          type="button"
                          className="btn sm"
                          disabled={busy !== null}
                          onClick={() =>
                            run("backup", exportWorkspaceBackup).then(
                              (path) =>
                                path &&
                                toast.success(
                                  t("SQLite backup created: {0}", path),
                                ),
                            )
                          }
                        >
                          {t("SQLite backup")}
                        </button>
                        <button
                          type="button"
                          className="btn sm"
                          disabled={busy !== null}
                          onClick={() =>
                            run("copy", exportWorkspaceCopy).then(
                              (path) =>
                                path &&
                                toast.success(
                                  t("Workspace copy created: {0}", path),
                                ),
                            )
                          }
                        >
                          {t("Workspace copy")}
                        </button>
                      </div>
                    </section>

                    <section className="card pad">
                      <b>{t("Import center")}</b>
                      <p className="note" style={{ margin: "3px 0 8px" }}>
                        {t(
                          "Large imports create a restore point automatically before merging.",
                        )}
                      </p>
                      <div className="io-grid">
                        <button
                          type="button"
                          className="io-card btnlike"
                          onClick={() => importNotesRef.current?.click()}
                        >
                          <FileUp />
                          <b>{t("Markdown files")}</b>
                          <span>
                            {t("Import notes or a Notion Markdown export.")}
                          </span>
                        </button>
                        <button
                          type="button"
                          className="io-card btnlike"
                          onClick={() => importTasksRef.current?.click()}
                        >
                          <FileUp />
                          <b>{t("CSV tasks")}</b>
                          <span>
                            {t("Columns: title, description, priority.")}
                          </span>
                        </button>
                        <button
                          type="button"
                          className="io-card btnlike"
                          onClick={() => importNotesRef.current?.click()}
                        >
                          <FileUp />
                          <b>{t("Notion export")}</b>
                          <span>
                            {t(
                              "Choose the Markdown files from the export zip.",
                            )}
                          </span>
                        </button>
                        <button
                          type="button"
                          className="io-card btnlike"
                          onClick={() => void pickRestore()}
                        >
                          <FileUp />
                          <b>{t("Vestra backup")}</b>
                          <span>
                            {t("Restore into a separate safe folder.")}
                          </span>
                        </button>
                      </div>
                    </section>

                    <section className="card pad safe-danger">
                      <b className="red">{t("Recovery tools")}</b>
                      <p className="note" style={{ margin: "3px 0 8px" }}>
                        {t("Use only if the workspace fails to open.")}
                      </p>
                      <div className="row">
                        <button
                          type="button"
                          className="btn sm red"
                          disabled={busy !== null}
                          onClick={async () => {
                            const message = await run(
                              "integrity",
                              checkWorkspaceIntegrity,
                            );
                            if (message) setIntegrity(message);
                          }}
                        >
                          {t("Repair database")}
                        </button>
                        <button
                          type="button"
                          className="btn sm"
                          onClick={() =>
                            run("open", () => openWorkspaceFolder("Exports"))
                          }
                        >
                          {t("Open backup folder")}
                        </button>
                      </div>
                    </section>
                  </div>
                </div>
                {integrity ? <pre className="set-pre">{integrity}</pre> : null}
              </details>
            </>
          ) : null}

          {section === "provider" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                {t("AI provider")}
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                {t(
                  "Only used by Assistant. Use a subscription through the provider's own app, or an API key.",
                )}
              </p>
              <AiConnections />
              <h2 className="h2" style={{ margin: "22px 0 2px" }}>
                {t("Other provider")}
              </h2>
              <p className="mut" style={{ margin: "0 0 10px" }}>
                {t(
                  "For Ollama or a custom URL. This API key is stored in this computer's credential store.",
                )}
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
                {detectedModels.length > 0 ? (
                  <select
                    className="set-inp"
                    aria-label="Model"
                    value={form.model}
                    onChange={(event) =>
                      setForm({ ...form, model: event.target.value })
                    }
                  >
                    {[...new Set([form.model, ...detectedModels])]
                      .filter(Boolean)
                      .map((model) => (
                        <option key={model} value={model}>
                          {model}
                        </option>
                      ))}
                  </select>
                ) : (
                  <input
                    className="set-inp"
                    aria-label="Model"
                    value={form.model}
                    onChange={(event) =>
                      setForm({ ...form, model: event.target.value })
                    }
                    placeholder="gpt-4o-mini"
                  />
                )}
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
                title={`API key${form.kind === "ollama" ? t(" (optional)") : ""}`}
                note={t("Saved in this computer's credential store.")}
              >
                <input
                  className="set-inp"
                  aria-label="API key"
                  type="password"
                  value={apiKey}
                  onChange={(event) => setApiKey(event.target.value)}
                  placeholder={t("Saved securely")}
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
                  onClick={() => void saveProvider()}
                >
                  {save.isPending ? t("Saving…") : t("Save provider")}
                </button>
              </div>

              <h2 className="h2" style={{ margin: "24px 0 2px" }}>
                {t("Assistant skills")}
              </h2>
              <p className="mut" style={{ margin: "0 0 10px" }}>
                {t(
                  "Install SKILL.md packs from GitHub. Vestra reads them as instructions only and never runs scripts from the repository.",
                )}
              </p>
              <SetRow
                title={t("GitHub repository")}
                note={t("Example: owner/repo or a GitHub repository URL.")}
              >
                <input
                  className="set-inp"
                  aria-label={t("GitHub repository")}
                  value={skillRepo}
                  onChange={(event) => setSkillRepo(event.target.value)}
                  placeholder="miqdadbadjuber/anti-slop"
                />
              </SetRow>
              <div className="row" style={{ marginTop: 10 }}>
                <button
                  type="button"
                  className="btn sm p"
                  disabled={busy === "skills" || !skillRepo.trim()}
                  onClick={() => void installSkills()}
                >
                  {busy === "skills" ? t("Installing…") : t("Install skills")}
                </button>
              </div>
              {assistantSkills.length > 0 ? (
                <div
                  className="row"
                  style={{ flexWrap: "wrap", marginTop: 10 }}
                >
                  {assistantSkills.map((skill) => (
                    <span key={skill.id} className="chip sq">
                      /{skill.names[0]}
                      <button
                        type="button"
                        className="ib"
                        aria-label={t("Remove skill {0}", skill.title)}
                        onClick={() => {
                          removeCustomSkill(skill.id);
                          setAssistantSkills(readCustomSkills());
                        }}
                      >
                        ×
                      </button>
                    </span>
                  ))}
                </div>
              ) : null}
            </>
          ) : null}

          {section === "updates" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                {t("Updates")}
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                {t(
                  "New versions come from GitHub Releases. Updating keeps your notes and workspace.",
                )}
              </p>
              <SetRow title={t("Installed version")}>
                <span className="chip sq">
                  {(update?.current ?? version)
                    ? `v${update?.current ?? version}`
                    : "—"}
                </span>
              </SetRow>
              <SetRow
                title={t("Latest version")}
                note={
                  updateError ||
                  (update
                    ? update.available
                      ? t("Version {0} is ready to install", update.latest)
                      : t("Vestra is up to date")
                    : t("Not checked yet"))
                }
              >
                <div className="row" style={{ gap: 8 }}>
                  {update ? (
                    <span className={cn("chip sq", update.available && "g")}>
                      v{update.latest}
                    </span>
                  ) : null}
                  <button
                    type="button"
                    className="btn"
                    disabled={busy !== null}
                    onClick={lookForUpdate}
                  >
                    {busy === "update-check"
                      ? t("Checking…")
                      : t("Check for updates")}
                  </button>
                </div>
              </SetRow>
              {update?.available ? (
                <SetRow
                  title={t("Install update")}
                  note={
                    update.installable
                      ? t(
                          "Downloads the installer ({0} MB), closes Vestra, installs, and opens it again",
                          (update.size / 1_048_576).toFixed(1),
                        )
                      : t("Opens the download page in your browser")
                  }
                >
                  <button
                    type="button"
                    className="btn p"
                    disabled={busy !== null}
                    onClick={installUpdate}
                  >
                    {busy === "update-install"
                      ? t("Downloading…")
                      : update.installable
                        ? t("Update now")
                        : t("Open download page")}
                  </button>
                </SetRow>
              ) : null}
              <SetRow
                title={t("Check automatically")}
                note={t("Looks for a new version when Vestra starts")}
              >
                <Switch
                  on={autoUpdate}
                  label={t("Check for updates automatically")}
                  onChange={(value) => {
                    setAutoUpdate(value);
                    setAutoUpdateState(value);
                  }}
                />
              </SetRow>
              {update?.notes.trim() ? (
                <>
                  <div className="eyebrow" style={{ margin: "16px 0 6px" }}>
                    {t("What's new in this version")}
                  </div>
                  {parseReleaseNotes(update.notes).length > 0 ? (
                    <div className="col" style={{ gap: 8 }}>
                      {parseReleaseNotes(update.notes).map((section) => (
                        <section
                          key={section.title}
                          className="card"
                          style={{ padding: 10 }}
                        >
                          <b style={{ fontSize: 12.5 }}>{section.title}</b>
                          <ul style={{ margin: "6px 0 0", paddingLeft: 18 }}>
                            {section.items.map((item) => (
                              <li
                                key={item}
                                className="mut"
                                style={{ fontSize: 12, marginTop: 3 }}
                              >
                                {item}
                              </li>
                            ))}
                          </ul>
                        </section>
                      ))}
                    </div>
                  ) : (
                    <p className="mut" style={{ fontSize: 12.5 }}>
                      {t("No detailed notes are available for this release.")}
                    </p>
                  )}
                </>
              ) : null}
            </>
          ) : null}

          {section === "about" ? (
            <>
              <h1 className="h1" style={{ fontSize: 22 }}>
                {t("About")}
              </h1>
              <p className="mut" style={{ margin: "4px 0 14px" }}>
                {t("Vestra PM, a local workspace for notes and work.")}
              </p>
              <SetRow title={t("Interface")}>
                <span className="mut">React 18 · TypeScript · Tailwind v4</span>
              </SetRow>
              <SetRow title={t("Creator")}>
                <span className="mut">Yosef David</span>
              </SetRow>
              <SetRow title="Backend">
                <span className="mut">Tauri 2 · Rust · SQLite</span>
              </SetRow>
              <SetRow title={t("Storage")}>
                <span className="mut">{t("Local on this device")}</span>
              </SetRow>
            </>
          ) : null}
        </div>
        <div className="col" style={{ gap: 10 }}>
          <div className="eyebrow">{t("Preview")}</div>
          <div className="stage card set-stage">
            <div
              className="pill"
              style={{
                width: 250,
                ...(notch.style === "bar"
                  ? {}
                  : { marginTop: 8, borderRadius: 18 }),
                ...(notch.style === "glass"
                  ? {
                      background: "rgb(60 62 72 / 55%)",
                      border: "1px solid rgb(255 255 255 / 22%)",
                    }
                  : {}),
              }}
            >
              <i className={cn("dot", notch.pillOverdue ? "r" : "g")} />
              <span>{pillText}</span>
              {notch.pillOverdue && notch.pillAgenda ? (
                <small>{t("· 3 today")}</small>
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
                {t("SQLite schema v")}
                {info?.schemaVersion ?? "—"}
              </span>
            </div>
            <p className="note set-path">{info?.root ?? "—"}</p>
          </div>
        </div>
      </div>
    </div>
  );
}

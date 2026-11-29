import {
  ArrowUpDown,
  BookMarked,
  Bookmark,
  ExternalLink,
  FilePlus,
  GitBranch as Github,
  Globe,
  Search,
  Star,
} from "lucide-react";
import { useState } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { toast } from "sonner";
import { Crumbs } from "@/renderer/components/app/topbar";
import {
  useGithubSearch,
  useOpenExternal,
  useWebSearch,
} from "@/renderer/hooks/use-discovery";
import { useCreateNote } from "@/renderer/hooks/use-notes";
import { formatCount } from "@/renderer/lib/format";
import { cn } from "@/renderer/lib/utils";

const SAVED_KEY = "vestra-discover-saved";
type Tab = "web" | "github" | "saved";
type Item = {
  url: string;
  title: string;
  text: string;
  kind: "web" | "github";
  stars?: number;
  language?: string;
  updated?: string;
};

function relativeDate(value?: string): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString("id-ID", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

function readSaved(): Item[] {
  try {
    const value = JSON.parse(localStorage.getItem(SAVED_KEY) ?? "[]");
    return Array.isArray(value) ? value : [];
  } catch {
    return [];
  }
}

export function DiscoverPage() {
  const [params] = useSearchParams();
  const initial = params.get("q")?.trim() ?? "";
  const [term, setTerm] = useState(initial);
  const [submitted, setSubmitted] = useState(initial);
  const [tab, setTab] = useState<Tab>(
    params.get("tab") === "github" ? "github" : "web",
  );
  const [byStars, setByStars] = useState(true);
  const [saved, setSaved] = useState<Item[]>(readSaved);
  const openExternal = useOpenExternal();
  const createNote = useCreateNote();
  const navigate = useNavigate();

  const web = useWebSearch(submitted);
  const repos = useGithubSearch(submitted);

  const webItems: Item[] = (web.data ?? []).map((result) => ({
    url: result.url,
    title: result.title,
    text: result.snippet,
    kind: "web",
  }));
  const repoItems: Item[] = (repos.data ?? [])
    .map(
      (repo): Item => ({
        url: repo.htmlUrl,
        title: repo.fullName,
        text: repo.description || "Tanpa deskripsi.",
        kind: "github",
        stars: repo.stars,
        language: repo.language ?? undefined,
        updated: repo.updatedAt,
      }),
    )
    .sort((a, b) =>
      byStars
        ? (b.stars ?? 0) - (a.stars ?? 0)
        : (b.updated ?? "").localeCompare(a.updated ?? ""),
    );

  const toggleSaved = (item: Item) => {
    const next = saved.some((entry) => entry.url === item.url)
      ? saved.filter((entry) => entry.url !== item.url)
      : [item, ...saved];
    localStorage.setItem(SAVED_KEY, JSON.stringify(next));
    setSaved(next);
  };
  const toNote = async (item: Item) => {
    const created = await createNote.mutateAsync({
      title: item.title,
      folder: "Inbox",
      tags: "discover",
      body: `${item.text}\n\n${item.url}`,
      parentId: null,
    });
    toast.success("Note dibuat dari hasil pencarian");
    navigate(`/notes?note=${created.id}`);
  };

  const query = tab === "web" ? web : tab === "github" ? repos : null;
  const items = tab === "web" ? webItems : tab === "github" ? repoItems : saved;
  const tabs: Array<[Tab, string, typeof Globe, number | null]> = [
    ["web", "Web", Globe, submitted ? webItems.length : null],
    ["github", "GitHub", Github, submitted ? repoItems.length : null],
    ["saved", "Tersimpan", Bookmark, saved.length],
  ];

  return (
    <div className="col discover">
      <Crumbs items={["Library", "Discover"]} />
      <label className="card row discover-search">
        <Search className="mut" />
        <input
          className="inp grow"
          value={term}
          onChange={(event) => setTerm(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") setSubmitted(term.trim());
          }}
          placeholder="Cari dokumentasi, library, atau repo…"
          aria-label="Cari di web dan GitHub"
          // biome-ignore lint/a11y/noAutofocus: kolom cari adalah tujuan utama halaman ini
          autoFocus
        />
        <span className="sp kbd">Enter</span>
      </label>
      <div className="tabs">
        {tabs.map(([id, label, Icon, count]) => (
          <button
            key={id}
            type="button"
            className={cn("tab", tab === id && "on")}
            onClick={() => setTab(id)}
          >
            <Icon />
            {label}
            {count !== null ? <span className="dim">{count}</span> : null}
          </button>
        ))}
        <span className="sp row" style={{ paddingBottom: 5 }}>
          {tab === "github" ? (
            <button
              type="button"
              className="btn sm"
              onClick={() => setByStars((value) => !value)}
            >
              <ArrowUpDown />
              {byStars ? "Bintang" : "Terbaru"}
            </button>
          ) : null}
          <span className="note">
            {tab === "github"
              ? "GitHub tanpa token: 10 permintaan / menit"
              : tab === "web"
                ? "Web lewat Brave Search"
                : "Tersimpan di perangkat ini"}
          </span>
        </span>
      </div>
      <div className="col discover-list">
        {tab !== "saved" && submitted.length < 2 ? (
          <p className="mut">
            Ketik minimal 2 karakter lalu tekan Enter untuk mencari.
          </p>
        ) : query?.isPending ? (
          <p className="mut">Mencari…</p>
        ) : query?.error ? (
          <p className="red">{query.error.message}</p>
        ) : items.length === 0 ? (
          <p className="mut">
            {tab === "saved"
              ? "Belum ada yang disimpan."
              : `Tidak ada hasil untuk "${submitted}".`}
          </p>
        ) : (
          items.map((item) => {
            const isSaved = saved.some((entry) => entry.url === item.url);
            return (
              <div key={item.url} className="card pad row discover-item">
                <span className="pg-ic lg">
                  {item.kind === "github" ? <BookMarked /> : <Globe />}
                </span>
                <div className="grow" style={{ minWidth: 0 }}>
                  <b
                    className="trunc"
                    style={{ fontSize: 13.5, display: "block" }}
                  >
                    {item.title}
                  </b>
                  <p className="mut trunc">{item.text}</p>
                  <div className="row note" style={{ marginTop: 5, gap: 12 }}>
                    {item.kind === "github" ? (
                      <>
                        <span className="row" style={{ gap: 4 }}>
                          <Star style={{ width: 12, height: 12 }} />
                          {formatCount(item.stars ?? 0)}
                        </span>
                        {item.language ? <span>{item.language}</span> : null}
                        {item.updated ? (
                          <span>diperbarui {relativeDate(item.updated)}</span>
                        ) : null}
                      </>
                    ) : (
                      <span className="trunc">{item.url}</span>
                    )}
                  </div>
                </div>
                <button
                  type="button"
                  className="btn sm"
                  aria-pressed={isSaved}
                  onClick={() => toggleSaved(item)}
                >
                  <Bookmark />
                  {isSaved ? "Tersimpan" : "Simpan"}
                </button>
                <button
                  type="button"
                  className="btn sm"
                  disabled={createNote.isPending}
                  onClick={() => toNote(item)}
                >
                  <FilePlus />
                  Jadi note
                </button>
                <button
                  type="button"
                  className="ib b"
                  aria-label={`Buka ${item.title} di browser`}
                  onClick={() => openExternal.mutate(item.url)}
                >
                  <ExternalLink />
                </button>
              </div>
            );
          })
        )}
      </div>
    </div>
  );
}

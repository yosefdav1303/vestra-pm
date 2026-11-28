import {
  Compass,
  ExternalLink,
  GitBranch as GitHub,
  Globe,
  Loader2,
  Search,
  Star,
} from "lucide-react";
import { useState } from "react";
import { Button } from "@/renderer/components/ui/button";
import { Input } from "@/renderer/components/ui/input";
import {
  Tabs,
  TabsContent,
  TabsList,
  TabsTrigger,
} from "@/renderer/components/ui/tabs";
import {
  useGithubSearch,
  useOpenExternal,
  useWebSearch,
} from "@/renderer/hooks/use-discovery";
import { formatCount } from "@/renderer/lib/format";

function relativeDate(value: string): string {
  if (!value) return "";
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString("id-ID", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

export function DiscoverPage() {
  const [term, setTerm] = useState("");
  const [submitted, setSubmitted] = useState("");
  const [tab, setTab] = useState("web");
  const openExternal = useOpenExternal();

  const web = useWebSearch(submitted);
  const repos = useGithubSearch(submitted);

  const submit = () => setSubmitted(term.trim());

  return (
    <div className="grid gap-4">
      <header>
        <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
          Discover
        </h1>
        <p className="mt-1.5 max-w-2xl text-sm leading-6 text-muted-foreground">
          Cari di web lewat Brave Search, atau temukan repository di GitHub.
          Hasil dibuka di browser default, dan pencarian workspace tetap
          terpisah.
        </p>
      </header>

      <section className="rounded-xl border border-border/70 bg-card/40 p-3">
        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              value={term}
              onChange={(event) => setTerm(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") submit();
              }}
              placeholder="Cari dokumentasi, library, atau repo…"
              className="h-10 pl-9 text-sm"
              autoFocus
            />
          </div>
          <Button
            className="h-10 text-sm"
            disabled={term.trim().length < 2}
            onClick={submit}
          >
            Cari
          </Button>
        </div>
      </section>

      <Tabs value={tab} onValueChange={setTab}>
        <TabsList className="grid w-full max-w-[320px] grid-cols-2">
          <TabsTrigger value="web" className="gap-1.5 text-xs">
            <Globe className="size-3.5" /> Web
          </TabsTrigger>
          <TabsTrigger value="GitHub" className="gap-1.5 text-xs">
            <GitHub className="size-3.5" /> GitHub
          </TabsTrigger>
        </TabsList>

        <TabsContent value="web" className="mt-3 grid gap-2">
          {submitted.length < 2 ? (
            <Hint
              icon={Compass}
              title="Mulai dengan kata kunci"
              body="Minimal dua karakter. Pencarian dikirim dari backend Rust, bukan dari browser."
            />
          ) : web.isPending ? (
            <Loading label="Mencari di web…" />
          ) : web.error ? (
            <ErrorBox message={web.error.message} />
          ) : web.data?.length === 0 ? (
            <Hint
              icon={Globe}
              title="Tidak ada hasil"
              body="Brave Search tidak mengembalikan hasil untuk kata kunci ini. Coba kata yang lebih umum."
            />
          ) : (
            (web.data ?? []).map((result) => (
              <article
                key={result.url}
                className="rounded-xl border border-border/70 bg-card/40 p-3.5"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <p className="truncate text-sm font-bold">{result.title}</p>
                    <p className="mt-0.5 truncate text-xs text-emerald-400/80">
                      {result.url}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 shrink-0 text-xs"
                    onClick={() => openExternal.mutate(result.url)}
                  >
                    <ExternalLink className="size-3" /> Buka
                  </Button>
                </div>
                {result.snippet ? (
                  <p className="mt-1.5 text-xs leading-6 text-muted-foreground">
                    {result.snippet}
                  </p>
                ) : null}
              </article>
            ))
          )}
        </TabsContent>

        <TabsContent value="GitHub" className="mt-3 grid gap-2">
          {submitted.length < 2 ? (
            <Hint
              icon={GitHub}
              title="Cari repository"
              body="Hasil diurutkan berdasarkan bintang. Rate limit GitHub tanpa token adalah 10 permintaan per menit."
            />
          ) : repos.isPending ? (
            <Loading label="Mencari repository…" />
          ) : repos.error ? (
            <ErrorBox message={repos.error.message} />
          ) : repos.data?.length === 0 ? (
            <Hint
              icon={GitHub}
              title="Tidak ada repo"
              body="Coba kata kunci lain, atau tambahkan bahasa pemrograman di pencarian."
            />
          ) : (
            (repos.data ?? []).map((repo) => (
              <article
                key={repo.fullName}
                className="rounded-xl border border-border/70 bg-card/40 p-3.5"
              >
                <div className="flex items-start justify-between gap-3">
                  <div className="min-w-0">
                    <p className="truncate text-sm font-bold">
                      {repo.fullName}
                    </p>
                    <p className="mt-1 line-clamp-2 text-xs leading-6 text-muted-foreground">
                      {repo.description || "Tanpa deskripsi."}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    className="h-7 shrink-0 text-xs"
                    onClick={() => openExternal.mutate(repo.htmlUrl)}
                  >
                    <ExternalLink className="size-3" /> Repo
                  </Button>
                </div>

                <div className="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
                  <span className="flex items-center gap-1 font-bold text-amber-300">
                    <Star className="size-3" /> {formatCount(repo.stars)}
                  </span>
                  {repo.language ? (
                    <span className="rounded-full bg-secondary px-2 py-0.5 font-bold">
                      {repo.language}
                    </span>
                  ) : null}
                  {repo.updatedAt ? (
                    <span>diperbarui {relativeDate(repo.updatedAt)}</span>
                  ) : null}
                </div>
              </article>
            ))
          )}
        </TabsContent>
      </Tabs>
    </div>
  );
}

function Loading({ label }: { label: string }) {
  return (
    <div className="flex items-center justify-center gap-2 rounded-xl border border-dashed border-border/70 px-4 py-12 text-sm text-muted-foreground">
      <Loader2 className="size-4 animate-spin" /> {label}
    </div>
  );
}

function ErrorBox({ message }: { message: string }) {
  return (
    <div className="rounded-xl border border-destructive/30 bg-destructive/5 px-4 py-6 text-center">
      <p className="text-sm font-bold text-destructive">Pencarian gagal</p>
      <p className="mt-1 text-xs leading-6 text-muted-foreground">{message}</p>
    </div>
  );
}

function Hint({
  icon: Icon,
  title,
  body,
}: {
  icon: typeof Compass;
  title: string;
  body: string;
}) {
  return (
    <div className="rounded-xl border border-dashed border-border/70 px-4 py-12 text-center">
      <Icon className="mx-auto size-6 text-muted-foreground" />
      <p className="mt-2 text-sm font-bold">{title}</p>
      <p className="mx-auto mt-1 max-w-md text-xs leading-6 text-muted-foreground">
        {body}
      </p>
    </div>
  );
}

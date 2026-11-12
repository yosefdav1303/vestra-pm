import {
  ArrowUp,
  Bot,
  Loader2,
  Settings2,
  Sparkles,
  SquareCheckBig,
  User,
} from "lucide-react";
import { useRef, useState } from "react";
import { Link } from "react-router-dom";
import { Button } from "@/renderer/components/ui/button";
import { Textarea } from "@/renderer/components/ui/textarea";
import { useProviderSettings } from "@/renderer/hooks/use-settings";
import {
  buildContext,
  callProvider,
  keywords,
  localAnswer,
  providerReady,
} from "@/renderer/lib/assistant";
import type { SearchHit } from "@/renderer/lib/ipc/schemas";
import { searchWorkspace } from "@/renderer/lib/ipc/search";
import { cn } from "@/renderer/lib/utils";
import { useUiStore } from "@/renderer/stores/ui-store";

type Message = {
  id: number;
  role: "user" | "assistant";
  text: string;
  sources?: SearchHit[];
};

const suggestions = [
  "Apa keputusan terakhir soal arsitektur?",
  "Task apa yang masih blocked?",
  "Ringkas note riset terbaru",
  "File apa yang terkait sprint ini?",
];

export function AssistantPage() {
  const provider = useProviderSettings();
  const apiKey = useUiStore((state) => state.apiKey);
  const seed = useUiStore((state) => state.assistantSeed);
  const setSeed = useUiStore((state) => state.setAssistantSeed);
  const openQuickAdd = useUiStore((state) => state.openQuickAdd);

  const [messages, setMessages] = useState<Message[]>([]);
  const [question, setQuestion] = useState(seed);
  const [busy, setBusy] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const nextMessageId = useRef(1);

  const ready = providerReady(provider.data ?? null, apiKey);

  const collectHits = async (value: string): Promise<SearchHit[]> => {
    const merged = new Map<string, SearchHit>();
    const push = (hits: SearchHit[]) => {
      for (const hit of hits) merged.set(`${hit.entityType}-${hit.id}`, hit);
    };

    push(await searchWorkspace(value));
    for (const word of keywords(value)) {
      push(await searchWorkspace(word));
    }

    return [...merged.values()].slice(0, 6);
  };

  const ask = async (value: string) => {
    const trimmed = value.trim();
    if (!trimmed || busy) return;

    setSeed("");
    setQuestion("");
    setMessages((current) => [
      ...current,
      { id: nextMessageId.current++, role: "user", text: trimmed },
    ]);
    setBusy(true);

    try {
      const hits = await collectHits(trimmed);
      const answer =
        provider.data && ready
          ? await callProvider(provider.data, apiKey, trimmed, hits)
          : localAnswer(trimmed, hits);

      setMessages((current) => [
        ...current,
        {
          id: nextMessageId.current++,
          role: "assistant",
          text: answer,
          sources: hits,
        },
      ]);
    } catch (error) {
      setMessages((current) => [
        ...current,
        {
          id: nextMessageId.current++,
          role: "assistant",
          text: `Gagal menjawab: ${
            error instanceof Error ? error.message : String(error)
          }`,
        },
      ]);
    } finally {
      setBusy(false);
      requestAnimationFrame(() => {
        scroller.current?.scrollTo({
          top: scroller.current.scrollHeight,
          behavior: "smooth",
        });
      });
    }
  };

  return (
    <div className="grid gap-4">
      <header className="flex flex-col justify-between gap-3 sm:flex-row sm:items-end">
        <div>
          <p className="text-[10px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Context engine
          </p>
          <h1 className="mt-1 font-display text-[clamp(22px,2.4vw,30px)] font-extrabold tracking-tight">
            Assistant
          </h1>
          <p className="mt-1.5 max-w-2xl text-[12px] leading-6 text-muted-foreground">
            Jawaban dibangun dari hasil{" "}
            <span className="font-bold">search_workspace</span>. Tanpa provider,
            assistant hanya merangkum sumber lokal dan tidak mengarang.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <span
            className={cn(
              "flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[10px] font-bold",
              ready
                ? "bg-emerald-500/15 text-emerald-300"
                : "bg-secondary text-muted-foreground",
            )}
          >
            <Sparkles className="size-3" />
            {ready
              ? `${provider.data?.name ?? "Provider"} aktif`
              : "Mode lokal"}
          </span>
          <Button
            asChild
            variant="outline"
            size="sm"
            className="h-9 text-[11.5px]"
          >
            <Link to="/settings">
              <Settings2 className="size-3.5" /> Provider
            </Link>
          </Button>
        </div>
      </header>

      <section className="flex min-h-[420px] flex-col rounded-xl border border-border/70 bg-card/40">
        <div
          ref={scroller}
          className="min-h-0 flex-1 space-y-3 overflow-y-auto p-4"
        >
          {messages.length === 0 ? (
            <div className="grid gap-3">
              <div className="rounded-[12px] border border-border/60 bg-background/50 p-4">
                <div className="flex items-center gap-2">
                  <Bot className="size-4 text-muted-foreground" />
                  <p className="text-[12px] font-bold">
                    Tanya soal workspace kamu
                  </p>
                </div>
                <p className="mt-1.5 max-w-lg text-[11.5px] leading-6 text-muted-foreground">
                  {ready
                    ? "Provider sudah siap, jadi jawaban datang dari model dengan konteks lokal."
                    : "Belum ada provider siap. Assistant akan merangkum hasil pencarian lokal saja."}
                </p>
              </div>

              <div className="grid gap-1.5 sm:grid-cols-2">
                {suggestions.map((suggestion) => (
                  <button
                    key={suggestion}
                    type="button"
                    onClick={() => ask(suggestion)}
                    className="rounded-[10px] border border-border/60 px-3 py-2 text-left text-[11.5px] text-muted-foreground transition-colors hover:border-border hover:bg-secondary/50 hover:text-foreground"
                  >
                    {suggestion}
                  </button>
                ))}
              </div>
            </div>
          ) : (
            messages.map((message) => (
              <div
                key={message.id}
                className={cn(
                  "flex gap-2.5",
                  message.role === "user" ? "justify-end" : "justify-start",
                )}
              >
                {message.role === "assistant" ? (
                  <div className="mt-0.5 grid size-7 shrink-0 place-items-center rounded-full bg-secondary">
                    <Bot className="size-3.5" />
                  </div>
                ) : null}

                <div
                  className={cn(
                    "max-w-[85%] rounded-[12px] px-3 py-2.5",
                    message.role === "user"
                      ? "bg-foreground text-background"
                      : "border border-border/60 bg-background/60",
                  )}
                >
                  <pre className="whitespace-pre-wrap font-sans text-[12px] leading-6">
                    {message.text}
                  </pre>

                  {message.sources?.length ? (
                    <div className="mt-2.5 border-t border-border/50 pt-2">
                      <p className="mb-1 text-[9px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
                        Sumber
                      </p>
                      <div className="grid gap-0.5">
                        {message.sources.map((hit) => (
                          <Link
                            key={`${hit.entityType}-${hit.id}`}
                            to={
                              hit.entityType === "note"
                                ? `/notes?note=${hit.id}`
                                : hit.entityType === "file"
                                  ? "/files"
                                  : "/scrum"
                            }
                            className="truncate rounded px-1 py-0.5 text-[10.5px] text-muted-foreground hover:bg-secondary hover:text-foreground"
                          >
                            [{hit.entityType}] {hit.title}
                          </Link>
                        ))}
                      </div>
                      <Button
                        variant="outline"
                        size="sm"
                        className="mt-2 h-7 text-[10px]"
                        onClick={() =>
                          openQuickAdd("task", {
                            title: `Tindak lanjut: ${
                              message.sources?.[0]?.title ?? "sumber workspace"
                            }`,
                            description: buildContext(message.sources ?? []),
                          })
                        }
                      >
                        <SquareCheckBig className="size-3" /> Draft task dari
                        sumber
                      </Button>
                    </div>
                  ) : null}
                </div>

                {message.role === "user" ? (
                  <div className="mt-0.5 grid size-7 shrink-0 place-items-center rounded-full bg-gradient-to-br from-amber-200 to-rose-300 text-rose-900">
                    <User className="size-3.5" />
                  </div>
                ) : null}
              </div>
            ))
          )}

          {busy ? (
            <div className="flex items-center gap-2 text-[11.5px] text-muted-foreground">
              <Loader2 className="size-3.5 animate-spin" />
              Mencari sumber lokal{ready ? " dan memanggil provider…" : "…"}
            </div>
          ) : null}
        </div>

        <div className="border-t border-border/60 p-3">
          <div className="flex items-end gap-2">
            <Textarea
              value={question}
              onChange={(event) => setQuestion(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  ask(question);
                }
              }}
              placeholder="Tanya sesuatu tentang note, task, atau file…"
              className="min-h-[44px] resize-none text-[12px]"
            />
            <Button
              size="icon"
              className="size-10 shrink-0"
              aria-label="Kirim pertanyaan"
              disabled={busy || !question.trim()}
              onClick={() => ask(question)}
            >
              {busy ? (
                <Loader2 className="size-4 animate-spin" />
              ) : (
                <ArrowUp className="size-4" />
              )}
            </Button>
          </div>
          <p className="mt-1.5 text-[9.5px] text-muted-foreground">
            Enter mengirim, Shift+Enter menambah baris. Assistant tidak pernah
            menulis ke database tanpa kamu menekan submit di dialog task.
          </p>
        </div>
      </section>
    </div>
  );
}

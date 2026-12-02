import { useQuery, useQueryClient } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { t } from "@/renderer/lib/i18n";
import {
  AI_TALLY_EVENT,
  type AiProvider,
  type AiUsage,
  aiUsage,
  aiUsageKey,
  readAiTally,
} from "@/renderer/lib/ipc/ai";
import { cn } from "@/renderer/lib/utils";

const number = new Intl.NumberFormat();
export const formatTokens = (value: number) => number.format(value);

function resetText(at: number | null) {
  if (!at) return "";
  const date = new Date(at);
  const sameDay = date.toDateString() === new Date().toDateString();
  return t(
    "Resets {0}",
    date.toLocaleString(
      undefined,
      sameDay
        ? { hour: "2-digit", minute: "2-digit" }
        : { weekday: "short", day: "numeric", month: "short" },
    ),
  );
}

/** Batas langganan dibaca ulang paling cepat tiap lima menit. */
export function useAiUsage(provider: AiProvider | null, enabled: boolean) {
  const id = provider ?? "chatgpt";
  const cacheKey = `vestra-ai-usage-${id}`;
  const cached = (() => {
    try {
      const stored = JSON.parse(localStorage.getItem(cacheKey) ?? "null");
      if (!stored || typeof stored !== "object") return undefined;
      // Format baru menyimpan waktu snapshot; format lama dianggap sangat
      // basi supaya mount langsung revalidate di background.
      if ("value" in stored && typeof stored.at === "number") {
        return { data: stored.value as AiUsage, at: stored.at as number };
      }
      return { data: stored as AiUsage, at: 0 };
    } catch {
      return undefined;
    }
  })();
  return useQuery({
    queryKey: aiUsageKey(id),
    queryFn: async () => {
      const value = await aiUsage(id);
      // Snapshot terakhir langsung tampil saat Settings dibuka; React Query
      // tetap refresh di background karena provider agent bisa lambat.
      localStorage.setItem(cacheKey, JSON.stringify({ at: Date.now(), value }));
      return value;
    },
    enabled: enabled && provider !== null,
    initialData: cached?.data,
    initialDataUpdatedAt: cached?.at,
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** Nama batas diterjemahkan; nama model di belakang " · " dibiarkan. */
function usageLabel(t: (text: string) => string, label: string): string {
  const [kind, ...rest] = label.split(" · ");
  return [t(kind), ...rest].join(" · ");
}

function UsageMeters({ usage }: { usage: AiUsage }) {
  return (
    <div className={"ai-meters"}>
      {usage.windows.map((window, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: daftar tetap, nama bisa kembar
        <div key={`${index}-${window.label}`} className="ai-meter">
          <span className="ai-meter-label" title={usageLabel(t, window.label)}>
            {usageLabel(t, window.label)}
          </span>
          <span
            className="ai-bar"
            role="progressbar"
            aria-label={usageLabel(t, window.label)}
            aria-valuenow={Math.round(window.percent)}
            aria-valuemin={0}
            aria-valuemax={100}
          >
            <i
              className={
                window.percent >= 90 ? "r" : window.percent >= 60 ? "a" : ""
              }
              style={{ width: `${window.percent}%` }}
            />
          </span>
          <span className="num">{Math.round(window.percent)}%</span>
          <span className="note">{resetText(window.resetsAt)}</span>
        </div>
      ))}
    </div>
  );
}

/** Bagian "Usage" di kartu penyedia di Settings. */
export function ProviderUsage({ provider }: { provider: AiProvider }) {
  const client = useQueryClient();
  const usage = useAiUsage(provider, true);
  const data = usage.data;
  return (
    <div className="ai-way ai-usage">
      <div className="grow">
        <div className="row">
          <b>{t("Usage")}</b>
          {data?.plan ? <span className="chip sq">{data.plan}</span> : null}
        </div>
        {data?.status === "ok" ? (
          <UsageMeters usage={data} />
        ) : (
          <p className="note">
            {usage.isLoading
              ? t("Reading usage…")
              : data?.status === "signed_out"
                ? t("Sign in to see usage.")
                : (data?.message ?? t("This provider did not report usage."))}
          </p>
        )}
      </div>
      <button
        type="button"
        className="btn sm"
        disabled={usage.isFetching}
        onClick={() =>
          client.invalidateQueries({ queryKey: aiUsageKey(provider) })
        }
      >
        <RefreshCw className={cn(usage.isFetching && "spin")} />
        {t("Refresh")}
      </button>
    </div>
  );
}

/** Jawaban dan token bulan ini yang lewat Vestra, per penyedia. */
export function AiTallyCard({ names }: { names: Record<AiProvider, string> }) {
  const [tally, setTally] = useState(readAiTally);
  useEffect(() => {
    const refresh = () => setTally(readAiTally());
    window.addEventListener(AI_TALLY_EVENT, refresh);
    return () => window.removeEventListener(AI_TALLY_EVENT, refresh);
  }, []);
  const rows = (Object.keys(names) as AiProvider[]).filter(
    (id) => tally.providers[id],
  );
  return (
    <section className="ai-card">
      <header className="row">
        <b className="grow">{t("Used in Vestra")}</b>
        <span className="note">{t("This month")}</span>
      </header>
      {rows.length === 0 ? (
        <p className="note ai-tally-empty">
          {t("No answers from an AI provider yet this month.")}
        </p>
      ) : (
        rows.map((id) => (
          <div key={id} className="ai-tally">
            <span>{names[id]}</span>
            <span className="note">
              {t("{0} answers", tally.providers[id].chats)}
            </span>
            <span className="num">
              {tally.providers[id].tokens > 0
                ? t("{0} tokens", formatTokens(tally.providers[id].tokens))
                : t("Tokens not reported")}
            </span>
          </div>
        ))
      )}
      <p className="note">
        {t(
          "Counted from the answers Vestra received. Kept on this computer only.",
        )}
      </p>
    </section>
  );
}

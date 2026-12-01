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
  return useQuery({
    queryKey: aiUsageKey(provider ?? "chatgpt"),
    queryFn: () => aiUsage(provider ?? "chatgpt"),
    enabled: enabled && provider !== null,
    staleTime: 5 * 60_000,
    retry: false,
  });
}

/** Jendela yang paling penuh; itu yang paling dulu menghentikan pemakaian. */
export function fullestWindow(usage: AiUsage | undefined) {
  return usage?.windows.reduce<AiUsage["windows"][number] | null>(
    (top, window) => (top && top.percent >= window.percent ? top : window),
    null,
  );
}

/** Nama batas diterjemahkan; nama model di belakang " · " dibiarkan. */
export function usageLabel(t: (text: string) => string, label: string): string {
  const [kind, ...rest] = label.split(" · ");
  return [t(kind), ...rest].join(" · ");
}

export function UsageMeters({
  usage,
  compact,
}: {
  usage: AiUsage;
  compact?: boolean;
}) {
  return (
    <div className={cn("ai-meters", compact && "compact")}>
      {usage.windows.map((window, index) => (
        // biome-ignore lint/suspicious/noArrayIndexKey: daftar tetap, nama bisa kembar
        <div key={`${index}-${window.label}`} className="ai-meter">
          <span className="trunc" title={usageLabel(t, window.label)}>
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
          {compact ? null : (
            <span className="note">{resetText(window.resetsAt)}</span>
          )}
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

import { useQueries } from "@tanstack/react-query";
import { t } from "@/renderer/lib/i18n";
import {
  AI_INFO,
  type AiChoice,
  type AiConnection,
  aiStatus,
  aiStatusKey,
  readCachedAiStatus,
  readKeyModel,
} from "@/renderer/lib/ipc/ai";

const encode = (choice: AiChoice) =>
  `${choice.provider}|${choice.via}|${choice.model}`;

/** Pilihan model di kotak chat: semua model dari sambungan yang siap dipakai. */
export function AiModelPicker({
  connections,
  choice,
  fallback,
  onChange,
}: {
  connections: AiConnection[];
  choice: AiChoice | null;
  /** Label untuk "tanpa sambungan ini" (mode lokal atau penyedia lain). */
  fallback: string;
  onChange: (choice: AiChoice | null) => void;
}) {
  const installed = connections.filter((connection) => connection.installed);
  const statuses = useQueries({
    queries: installed.map((connection) => ({
      queryKey: aiStatusKey(connection.id),
      queryFn: () => aiStatus(connection.id),
      initialData: () => readCachedAiStatus(connection.id),
      initialDataUpdatedAt: 0,
      staleTime: 5 * 60_000,
    })),
  });

  const defaults = new Map<string, string>();
  const groups = connections.flatMap((connection) => {
    const info = AI_INFO[connection.id];
    const status = statuses[installed.indexOf(connection)]?.data;
    const options: { choice: AiChoice; label: string }[] = [];
    if (status?.signedIn) {
      const models = status.models.length
        ? status.models
        : [{ id: "", name: t("Default model") }];
      // Pilihan langganan tanpa model berarti model bawaan agen.
      defaults.set(
        connection.id,
        models.some((model) => model.id === status.current)
          ? status.current
          : (models[0]?.id ?? ""),
      );
      for (const model of models) {
        options.push({
          choice: {
            provider: connection.id,
            via: "subscription",
            model: model.id,
          },
          label: model.name,
        });
      }
    }
    if (connection.hasKey) {
      const model =
        choice?.provider === connection.id && choice.via === "key"
          ? choice.model
          : readKeyModel(connection.id);
      options.push({
        choice: { provider: connection.id, via: "key", model },
        label: `${model} · ${t("API key")}`,
      });
    }
    return options.length ? [{ name: info.name, options }] : [];
  });

  const all = groups.flatMap((group) => group.options);
  if (all.length === 0 && !choice) {
    return <span className="sp note">{fallback}</span>;
  }
  const byValue = new Map(all.map((option) => [encode(option.choice), option]));
  const wanted =
    choice?.via === "subscription" && choice.model === ""
      ? { ...choice, model: defaults.get(choice.provider) ?? "" }
      : choice;
  // Pilihan yang sedang dipakai tetapi belum (atau tidak lagi) terdaftar,
  // mis. login-nya masih diperiksa atau sudah keluar: tetap ditampilkan
  // supaya pengguna bisa pindah ke pilihan lain.
  const pending = wanted && !byValue.has(encode(wanted)) ? wanted : null;
  const value = wanted ? encode(wanted) : "";

  return (
    <select
      className="sp ai-pick"
      aria-label={t("AI model")}
      value={value}
      onChange={(event) =>
        onChange(
          event.target.value === value
            ? choice
            : (byValue.get(event.target.value)?.choice ?? null),
        )
      }
    >
      <option value="">{fallback}</option>
      {pending ? (
        <option value={encode(pending)}>
          {AI_INFO[pending.provider].name} ·{" "}
          {pending.via === "key" ? t("API key") : t("Subscription")}
        </option>
      ) : null}
      {groups.map((group) => (
        <optgroup key={group.name} label={group.name}>
          {group.options.map((option) => (
            <option key={encode(option.choice)} value={encode(option.choice)}>
              {option.label}
            </option>
          ))}
        </optgroup>
      ))}
    </select>
  );
}

import { useQueries } from "@tanstack/react-query";
import { t } from "@/renderer/lib/i18n";
import {
  AI_INFO,
  type AiChoice,
  type AiConnection,
  aiStatus,
  aiStatusKey,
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
      staleTime: 5 * 60_000,
    })),
  });

  const groups = connections.flatMap((connection) => {
    const info = AI_INFO[connection.id];
    const status = statuses[installed.indexOf(connection)]?.data;
    const options: { choice: AiChoice; label: string }[] = [];
    if (status?.signedIn) {
      const models = status.models.length
        ? status.models
        : [{ id: "", name: t("Default model") }];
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
  if (all.length === 0) return <span className="sp note">{fallback}</span>;
  const byValue = new Map(all.map((option) => [encode(option.choice), option]));
  // Pilihan langganan tanpa model berarti model bawaan agen.
  const current = choice
    ? byValue.has(encode(choice))
      ? encode(choice)
      : (all.find(
          (option) =>
            option.choice.provider === choice.provider &&
            option.choice.via === choice.via,
        )?.choice ?? null)
    : null;
  const value =
    current === null
      ? ""
      : typeof current === "string"
        ? current
        : encode(current);

  return (
    <select
      className="sp ai-pick"
      aria-label={t("AI model")}
      value={value}
      onChange={(event) =>
        onChange(byValue.get(event.target.value)?.choice ?? null)
      }
    >
      <option value="">{fallback}</option>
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

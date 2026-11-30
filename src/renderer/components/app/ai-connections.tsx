import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, ExternalLink } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { t } from "@/renderer/lib/i18n";
import {
  AI_INFO,
  type AiChoice,
  type AiConnection,
  type AiVia,
  aiConnections,
  aiDeleteKey,
  aiSaveKey,
  choiceUsable,
  readAiChoice,
  writeAiChoice,
} from "@/renderer/lib/ipc/ai";
import { openExternal } from "@/renderer/lib/ipc/integrations";
import { cn } from "@/renderer/lib/utils";

export const AI_CONNECTIONS_KEY = ["ai-connections"];

function Card({
  connection,
  choice,
  onUse,
}: {
  connection: AiConnection;
  choice: AiChoice | null;
  onUse: (choice: AiChoice) => void;
}) {
  const info = AI_INFO[connection.id];
  const client = useQueryClient();
  const [key, setKey] = useState("");
  const active = choice?.provider === connection.id ? choice : null;
  const [model, setModel] = useState(
    active?.via === "key" ? active.model : info.model,
  );
  const refresh = () =>
    client.invalidateQueries({ queryKey: AI_CONNECTIONS_KEY });
  const save = useMutation({
    mutationFn: () => aiSaveKey(connection.id, key),
    onSuccess: () => {
      setKey("");
      toast.success(t("API key saved"));
      refresh();
    },
    onError: (error) => toast.error(String(error)),
  });
  const remove = useMutation({
    mutationFn: () => aiDeleteKey(connection.id),
    onSuccess: refresh,
    onError: (error) => toast.error(String(error)),
  });
  const use = (via: AiVia) =>
    onUse({
      provider: connection.id,
      via,
      model: via === "key" ? model.trim() : "",
    });
  const installed = connection.cli !== null;

  return (
    <section className={cn("ai-card", active && "on")}>
      <header className="row">
        <b className="grow">{info.name}</b>
        {active ? (
          <span className="chip sq ok">
            <Check /> {t("Used by Assistant")}
          </span>
        ) : null}
      </header>

      <div className="ai-way">
        <div className="grow">
          <b>{t("Subscription")}</b>
          {!connection.subscription ? (
            <p className="note">
              {t(
                "Not available yet for this provider. Use an API key for now.",
              )}
            </p>
          ) : installed ? (
            <p className="note">
              {t("{0} found on this computer.", info.app)}{" "}
              {t("If answers fail, sign in by running: {0}", info.login)}
            </p>
          ) : (
            <p className="note">
              {t("{0} is not installed.", info.app)}{" "}
              {t("Install it, sign in, then reopen Vestra:")}
              <code>{info.install}</code>
              <code>{info.login}</code>
            </p>
          )}
        </div>
        {connection.subscription ? (
          <button
            type="button"
            className="btn sm"
            disabled={!installed || active?.via === "subscription"}
            onClick={() => use("subscription")}
          >
            {t("Use")}
          </button>
        ) : null}
      </div>

      <div className="ai-way">
        <div className="grow">
          <b>{info.keyLabel}</b>
          <p className="note">
            {connection.hasKey
              ? t("Saved in this computer's credential store.")
              : t(
                  "Pay per use. Stored in this computer's credential store.",
                )}{" "}
            <button
              type="button"
              className="lnk"
              onClick={() => void openExternal(info.keyUrl)}
            >
              {t("Get a key")} <ExternalLink />
            </button>
          </p>
          <div className="row" style={{ gap: 6, marginTop: 6 }}>
            {connection.hasKey ? (
              <>
                <input
                  className="set-inp"
                  aria-label={t("{0} model", info.name)}
                  value={model}
                  onChange={(event) => setModel(event.target.value)}
                  placeholder={info.model}
                />
                <button
                  type="button"
                  className="btn sm"
                  disabled={remove.isPending}
                  onClick={() => remove.mutate()}
                >
                  {t("Remove key")}
                </button>
              </>
            ) : (
              <>
                <input
                  className="set-inp"
                  type="password"
                  autoComplete="off"
                  aria-label={info.keyLabel}
                  value={key}
                  onChange={(event) => setKey(event.target.value)}
                  placeholder={t("Paste the key here")}
                />
                <button
                  type="button"
                  className="btn sm"
                  disabled={!key.trim() || save.isPending}
                  onClick={() => save.mutate()}
                >
                  {t("Save")}
                </button>
              </>
            )}
          </div>
        </div>
        <button
          type="button"
          className="btn sm"
          disabled={
            !connection.hasKey ||
            !model.trim() ||
            (active?.via === "key" && active.model === model.trim())
          }
          onClick={() => use("key")}
        >
          {t("Use")}
        </button>
      </div>
    </section>
  );
}

export function AiConnections() {
  const connections = useQuery({
    queryKey: AI_CONNECTIONS_KEY,
    queryFn: aiConnections,
  });
  const [choice, setChoice] = useState(readAiChoice);
  const usable = choiceUsable(choice, connections.data) ? choice : null;
  const pick = (next: AiChoice | null) => {
    writeAiChoice(next);
    setChoice(next);
  };

  return (
    <div className="ai-cards">
      {(connections.data ?? []).map((connection) => (
        <Card
          key={connection.id}
          connection={connection}
          choice={usable}
          onUse={pick}
        />
      ))}
      {connections.isError ? (
        <p className="note">{String(connections.error)}</p>
      ) : null}
      {usable ? (
        <button type="button" className="lnk" onClick={() => pick(null)}>
          {t("Stop using these in Assistant")}
        </button>
      ) : null}
    </div>
  );
}

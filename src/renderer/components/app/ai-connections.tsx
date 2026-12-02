import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Check, ExternalLink } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { AiTallyCard, ProviderUsage } from "@/renderer/components/app/ai-usage";
import { t } from "@/renderer/lib/i18n";
import {
  AI_INFO,
  type AiChoice,
  type AiConnection,
  type AiVia,
  aiCancelLogin,
  aiConnections,
  aiDeleteKey,
  aiDeliverAuthRedirect,
  aiFinishSignIn,
  aiInstall,
  aiLogin,
  aiSaveKey,
  aiSignInPrompt,
  aiStatus,
  aiStatusKey,
  choiceUsable,
  readAiChoice,
  readKeyModel,
  writeAiChoice,
  writeKeyModel,
} from "@/renderer/lib/ipc/ai";
import { writeClipboardText } from "@/renderer/lib/ipc/clipboard";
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
  const byAccountOnly = connection.id === "antigravity";
  const [key, setKey] = useState("");
  const [redirectUrl, setRedirectUrl] = useState("");
  const active = choice?.provider === connection.id ? choice : null;
  const [model, setModel] = useState(() =>
    active?.via === "key" ? active.model : readKeyModel(connection.id),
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
  const use = (via: AiVia) => {
    if (via === "key") writeKeyModel(connection.id, model.trim());
    onUse({
      provider: connection.id,
      via,
      model: via === "key" ? model.trim() : "",
    });
  };
  const status = useQuery({
    queryKey: aiStatusKey(connection.id),
    queryFn: () => aiStatus(connection.id),
    enabled: connection.installed,
    staleTime: 5 * 60_000,
  });
  // Pemasangan tetap berjalan saat halaman ditinggalkan, jadi statusnya
  // dibaca dari backend, bukan dari komponen ini.
  const install = useMutation({
    mutationFn: async () => {
      const done = aiInstall(connection.id).finally(refresh);
      void refresh();
      await done;
    },
    onError: (error) => toast.error(String(error)),
  });
  const installing = install.isPending || connection.installing;
  const login = useMutation({
    mutationFn: async () => {
      const done = aiLogin(connection.id).finally(() => {
        void refresh();
        void client.invalidateQueries({
          queryKey: aiStatusKey(connection.id),
        });
      });
      void refresh();
      await done;
    },
    onError: (error) => {
      if (String(error).includes("Cancelled")) return;
      toast.error(String(error));
    },
  });
  const signingIn = login.isPending || connection.signingIn;
  // Done hanya aktif setelah agen mengirim URL OAuth dan menunggu jawaban;
  // mengirimnya lebih awal memutus callback 127.0.0.1.
  const signInPrompt = useQuery({
    queryKey: ["ai-sign-in-prompt", connection.id],
    queryFn: () => aiSignInPrompt(connection.id),
    enabled: signingIn,
    refetchInterval: signingIn ? 1_000 : false,
  });
  const promptUrl = signInPrompt.data?.url ?? null;
  const openSignInPage = () => {
    if (!promptUrl) return;
    // Seperti Troupe: accept berarti halaman dibuka. Agent tetap menunggu
    // callback loopback sampai login browser benar-benar selesai. Tombol Copy
    // tetap ada kalau browser gagal dibuka.
    void openExternal(promptUrl).catch((error) => toast.error(String(error)));
    if (signInPrompt.data?.waiting === true) {
      void aiFinishSignIn(connection.id);
    }
  };
  const copySignInUrl = async () => {
    if (!promptUrl) return;
    try {
      await writeClipboardText(promptUrl);
      if (signInPrompt.data?.waiting === true) {
        void aiFinishSignIn(connection.id);
      }
      toast.success(t("Sign-in URL copied"));
    } catch (error) {
      toast.error(String(error));
    }
  };
  const sendRedirect = async () => {
    try {
      const statusCode = await aiDeliverAuthRedirect(redirectUrl.trim());
      if (statusCode < 400) {
        toast.success(t("Redirect delivered. Finishing sign-in."));
      } else {
        toast.error(t("The sign-in listener rejected that redirect."));
      }
    } catch (error) {
      toast.error(String(error));
    }
  };
  const signedIn = status.data?.signedIn === true;

  return (
    <section className={cn("ai-card", active && "on")}>
      <header className="row">
        <b className="grow">{info.name}</b>
        {connection.detected && !connection.installed ? (
          <span className="chip sq">{t("Found on this computer")}</span>
        ) : null}
        {active ? (
          <span className="chip sq ok">
            <Check /> {t("Used by Assistant")}
          </span>
        ) : null}
      </header>

      <div className="ai-way">
        <div className="grow">
          <b>{byAccountOnly ? t("Google account") : t("Subscription")}</b>
          <p className="note">
            {!connection.supported
              ? byAccountOnly
                ? t("Not available for this computer.")
                : t("Not available for this computer. Use an API key.")
              : installing
                ? connection.installPercent !== null
                  ? t(
                      "Downloading… {0}% of {1}",
                      connection.installPercent,
                      info.size,
                    )
                  : t("Installing… this can take several minutes.")
                : !connection.installed
                  ? connection.needsNode
                    ? t("Needs Node.js on this computer first.")
                    : connection.detected
                      ? t(
                          "{0} is already on this computer. Connect it to use it here (about {1}).",
                          info.app,
                          info.size,
                        )
                      : t(
                          "Installs the official {0} agent (about {1}).",
                          info.app,
                          info.size,
                        )
                  : signingIn
                    ? t("Finish signing in in your browser…")
                    : status.isLoading
                      ? t("Checking sign-in…")
                      : status.isError
                        ? String(status.error)
                        : signedIn
                          ? t("Signed in with your {0} account.", info.name)
                          : t("Installed. Sign in to use your subscription.")}
            {connection.supported &&
            !connection.installed &&
            connection.needsNode ? (
              <>
                {" "}
                <button
                  type="button"
                  className="lnk"
                  onClick={() => void openExternal("https://nodejs.org/")}
                >
                  {t("Get Node.js")} <ExternalLink />
                </button>
              </>
            ) : null}
          </p>
        </div>
        {!connection.supported ? null : !connection.installed ? (
          <button
            type="button"
            className="btn sm"
            disabled={connection.needsNode || installing}
            onClick={() => install.mutate()}
          >
            {connection.detected ? t("Connect") : t("Install")}
          </button>
        ) : signedIn ? (
          <button
            type="button"
            className="btn sm"
            disabled={active?.via === "subscription"}
            onClick={() => use("subscription")}
          >
            {t("Use")}
          </button>
        ) : signingIn ? (
          <div className="col" style={{ gap: 8, alignItems: "flex-end" }}>
            <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
              {promptUrl ? (
                <>
                  <button
                    type="button"
                    className="btn sm p"
                    onClick={openSignInPage}
                  >
                    {t("Open sign-in page")}
                  </button>
                  <button
                    type="button"
                    className="btn sm"
                    onClick={() => void copySignInUrl()}
                  >
                    {t("Copy sign-in URL")}
                  </button>
                  {signInPrompt.data?.waiting === false ? (
                    <span className="mut" style={{ fontSize: 11 }}>
                      {t("Finish signing in in your browser.")}
                    </span>
                  ) : null}
                </>
              ) : (
                <span className="mut" style={{ fontSize: 11 }}>
                  {t("Waiting for the sign-in page…")}
                </span>
              )}
              <button
                type="button"
                className="btn sm"
                onClick={() => void aiCancelLogin(connection.id).then(refresh)}
              >
                {t("Cancel")}
              </button>
            </div>
            {promptUrl ? (
              <div className="col" style={{ gap: 5, width: "100%" }}>
                <div className="row" style={{ gap: 6, width: "100%" }}>
                  <input
                    className="input sm grow"
                    value={redirectUrl}
                    onChange={(event) => setRedirectUrl(event.target.value)}
                    placeholder={t("Paste the failed localhost redirect")}
                  />
                  <button
                    type="button"
                    className="btn sm"
                    disabled={!redirectUrl.trim()}
                    onClick={() => void sendRedirect()}
                  >
                    {t("Complete sign-in")}
                  </button>
                </div>
                <span className="mut" style={{ fontSize: 10.5 }}>
                  {t(
                    "If the browser cannot load localhost, copy the full address bar URL here.",
                  )}
                </span>
              </div>
            ) : null}
          </div>
        ) : (
          <button
            type="button"
            className="btn sm"
            onClick={() => login.mutate()}
          >
            {t("Sign in")}
          </button>
        )}
      </div>

      {connection.installed && signedIn ? (
        <ProviderUsage provider={connection.id} />
      ) : null}

      {/* Antigravity hanya lewat login akun Google (ACP); key lama tetap tampil supaya bisa dihapus. */}
      {byAccountOnly && !connection.hasKey ? null : (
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
                    onBlur={() => {
                      if (!model.trim()) return;
                      writeKeyModel(connection.id, model.trim());
                      if (active?.via === "key") use("key");
                    }}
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
      )}
    </section>
  );
}

export function AiConnections() {
  const connections = useQuery({
    queryKey: AI_CONNECTIONS_KEY,
    queryFn: aiConnections,
    // Pemasangan yang dimulai sebelum halaman ini dibuka: pantau sampai selesai.
    refetchInterval: (query) =>
      query.state.data?.some(
        (connection) => connection.installing || connection.signingIn,
      )
        ? 2000
        : false,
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
      {(connections.data ?? []).length > 0 ? (
        <AiTallyCard
          names={{
            chatgpt: AI_INFO.chatgpt.name,
            claude: AI_INFO.claude.name,
            antigravity: AI_INFO.antigravity.name,
          }}
        />
      ) : null}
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

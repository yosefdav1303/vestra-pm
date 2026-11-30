import { type FormEvent, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { VestraMark } from "@/renderer/components/app/vestra-mark";
import { WindowControls } from "@/renderer/components/app/window-controls";
import { getLang, setLang, t } from "@/renderer/lib/i18n";
import {
  finishOnboarding,
  getName,
  isOnboarded,
  setName,
} from "@/renderer/lib/profile";
import { getTheme, setTheme, type Theme } from "@/renderer/lib/theme";
import { cn } from "@/renderer/lib/utils";

/** Tampil sekali saat pertama dibuka: nama, bahasa, dan tema. */
export function Onboarding() {
  const [open, setOpen] = useState(() => !isOnboarded());
  const [name, setDraft] = useState(getName);
  const [theme, setThemeState] = useState<Theme>(getTheme);
  // Selama dialog terbuka, app di belakangnya tidak bisa difokus atau diklik.
  useEffect(() => {
    const root = document.getElementById("root");
    if (!open || !root) return;
    root.inert = true;
    return () => {
      root.inert = false;
    };
  }, [open]);
  if (!open) return null;

  const done = (event: FormEvent) => {
    event.preventDefault();
    if (!name.trim()) return;
    setName(name);
    finishOnboarding();
    setOpen(false);
  };

  return createPortal(
    <div className="onb" role="dialog" aria-modal="true" aria-label="Welcome">
      <div className="onb-bar" data-tauri-drag-region>
        <WindowControls />
      </div>
      <form className="onb-card" onSubmit={done}>
        <VestraMark className="ws-mark onb-mark" />
        <h1 className="h1">{t("Welcome to Vestra")}</h1>
        <p className="mut">
          {t("Three quick choices. You can change them later in Settings.")}
        </p>

        <label className="onb-k" htmlFor="onb-name">
          {t("What should we call you?")}
        </label>
        <input
          id="onb-name"
          className="onb-in"
          // biome-ignore lint/a11y/noAutofocus: first field of a first-run dialog
          autoFocus
          maxLength={40}
          placeholder={t("Your name")}
          value={name}
          onChange={(event) => {
            setDraft(event.target.value);
            // Disimpan langsung supaya tidak hilang saat ganti bahasa memuat ulang.
            setName(event.target.value);
          }}
        />

        <div className="onb-k">{t("Language")}</div>
        <div className="row" style={{ gap: 6 }}>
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
        </div>

        <div className="onb-k">{t("Theme")}</div>
        <div className="row" style={{ gap: 6 }}>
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
        </div>

        <button
          type="submit"
          className="btn p center onb-go"
          disabled={!name.trim()}
        >
          {t("Start using Vestra")}
        </button>
        <p className="note">
          {t("Everything stays on this computer. No account needed.")}
        </p>
      </form>
    </div>,
    document.body,
  );
}

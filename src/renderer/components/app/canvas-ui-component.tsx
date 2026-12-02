import type { UiElement } from "@/renderer/lib/ui-design";
import { cn } from "@/renderer/lib/utils";

export type CanvasUiPayload = UiElement & { v: 1 };

const ACCENT: Record<string, string> = {
  zinc: "#52525b",
  slate: "#475569",
  blue: "#2563eb",
  emerald: "#059669",
  amber: "#b45309",
  red: "#dc2626",
  violet: "#7c3aed",
  pink: "#db2777",
  orange: "#ea580c",
};

export function encodeCanvasUi(element: UiElement): string {
  const payload: CanvasUiPayload = { v: 1, ...element };
  return JSON.stringify(payload);
}

export function parseCanvasUi(text: string): CanvasUiPayload | null {
  try {
    const value = JSON.parse(text) as CanvasUiPayload;
    return value?.v === 1 &&
      typeof value.kind === "string" &&
      typeof value.label === "string" &&
      typeof value.x === "number" &&
      typeof value.y === "number" &&
      typeof value.w === "number" &&
      typeof value.h === "number" &&
      typeof value.color === "string"
      ? value
      : null;
  } catch {
    return null;
  }
}

function words(value: string): string[] {
  return value
    .split(/[|,;•]/)
    .map((item) => item.trim())
    .filter(Boolean)
    .slice(0, 6);
}

function cells(row: string): string[] {
  const explicit = row
    .split(/[|;]/)
    .map((cell) => cell.trim())
    .filter(Boolean);
  if (explicit.length > 1) return explicit.slice(0, 6);
  const spaced = row
    .split(/\s{2,}|\t/)
    .map((cell) => cell.trim())
    .filter(Boolean);
  return (spaced.length > 1 ? spaced : [row]).slice(0, 6);
}

function rows(payload: CanvasUiPayload): string[] {
  if (payload.items?.length) return payload.items.slice(0, 6);
  return words(payload.detail ?? "");
}

function initials(label: string) {
  const parts = label.split(/\s+/).filter(Boolean);
  return (parts[0]?.[0] ?? "U") + (parts[1]?.[0] ?? "");
}

function hash(label: string) {
  let value = 0;
  for (const char of label) value = (value * 31 + char.charCodeAt(0)) % 997;
  return value;
}

function Shell({ payload }: { payload: CanvasUiPayload }) {
  const browser = payload.kind === "browser" || payload.variant === "browser";
  const phone = payload.kind === "phone" || payload.variant === "phone";
  return (
    <div className={cn("ui-shell", phone && "phone", browser && "browser")}>
      {browser ? (
        <div className="ui-chrome">
          <span className="ui-dots">
            <i />
            <i />
            <i />
          </span>
          <span className="ui-url">
            {payload.detail || payload.label || "app.local"}
          </span>
        </div>
      ) : null}
      {phone ? <div className="ui-phone-notch" /> : null}
      {!browser && !phone && payload.label ? (
        <div className="ui-shell-title">{payload.label}</div>
      ) : null}
    </div>
  );
}

export function CanvasUiComponent({ payload }: { payload: CanvasUiPayload }) {
  const accent = ACCENT[payload.color] ?? ACCENT.blue;
  const items = rows(payload);
  const style = { "--ui-accent": accent } as React.CSSProperties;
  const kind = payload.kind;

  if (kind === "frame" || kind === "browser" || kind === "phone") {
    return (
      <div className="ui-component fill" style={style}>
        <Shell payload={payload} />
      </div>
    );
  }
  if (kind === "nav") {
    return (
      <div className="ui-component ui-nav" style={style}>
        <span className="ui-logo" />
        <b>{payload.label}</b>
        <span className="ui-nav-links">
          {items.map((item) => (
            <span key={item}>{item}</span>
          ))}
        </span>
      </div>
    );
  }
  if (kind === "sidebar") {
    return (
      <div className="ui-component ui-sidebar" style={style}>
        <b>{payload.label}</b>
        {items.map((item, index) => (
          <span key={item} className={cn(index === 0 && "active")}>
            {item}
          </span>
        ))}
      </div>
    );
  }
  if (kind === "heading" || kind === "hero" || kind === "header") {
    return (
      <div className={cn("ui-component ui-heading", kind)} style={style}>
        <h2>{payload.label}</h2>
        {payload.detail ? <p>{payload.detail}</p> : null}
      </div>
    );
  }
  if (kind === "text") {
    return (
      <div className="ui-component ui-textblock" style={style}>
        <p>{payload.label}</p>
        {payload.detail ? <span>{payload.detail}</span> : null}
      </div>
    );
  }
  if (kind === "button") {
    return (
      <div
        className={cn("ui-component ui-button", payload.variant)}
        style={style}
      >
        {payload.label}
      </div>
    );
  }
  if (kind === "input") {
    return (
      <div className="ui-component ui-input" style={style}>
        <span className="ui-input-icon">⌕</span>
        <span>{payload.label}</span>
      </div>
    );
  }
  if (kind === "image") {
    return (
      <div className="ui-component ui-image" style={style}>
        <i className="a" />
        <i className="b" />
        <i className="c" />
        <span>{payload.label}</span>
      </div>
    );
  }
  if (kind === "chart") {
    const seed = hash(payload.label);
    return (
      <div className="ui-component ui-chart" style={style}>
        <b>{payload.label}</b>
        <div className="ui-bars">
          {Array.from({ length: 8 }, (_, index) => (
            <i
              key={`bar-${"abcdefgh"[index]}`}
              style={{ height: `${24 + ((seed + index * 37) % 68)}%` }}
            />
          ))}
        </div>
      </div>
    );
  }
  if (kind === "table") {
    const body = items.length
      ? items
      : [payload.detail ?? "Nama | Status | Tanggal"];
    return (
      <div className="ui-component ui-table" style={style}>
        <b>{payload.label}</b>
        {body.map((row, index) => (
          <div key={row} className={cn(index === 0 && "head")}>
            {cells(row).map((cell) => (
              <span key={cell}>{cell}</span>
            ))}
          </div>
        ))}
      </div>
    );
  }
  if (kind === "avatar") {
    return (
      <div className="ui-component ui-avatar" style={style}>
        {initials(payload.label)}
      </div>
    );
  }
  if (kind === "badge") {
    return (
      <div className="ui-component ui-badge" style={style}>
        {payload.label}
      </div>
    );
  }
  if (kind === "metric") {
    return (
      <div className="ui-component ui-metric" style={style}>
        <span>{payload.detail || payload.label}</span>
        <b>{payload.detail ? payload.label : items[0] || "—"}</b>
      </div>
    );
  }
  if (kind === "list") {
    return (
      <div className="ui-component ui-list" style={style}>
        <b>{payload.label}</b>
        {items.map((item) => (
          <span key={item}>{item}</span>
        ))}
      </div>
    );
  }
  if (kind === "progress") {
    const value = Math.max(
      4,
      Math.min(100, Number.parseInt(payload.detail || payload.label, 10) || 64),
    );
    return (
      <div className="ui-component ui-progress" style={style}>
        <span>{payload.label}</span>
        <div>
          <i style={{ width: `${value}%` }} />
        </div>
      </div>
    );
  }
  if (kind === "tabs") {
    return (
      <div className="ui-component ui-tabs" style={style}>
        {(items.length ? items : words(payload.label)).map((item, index) => (
          <span key={item} className={cn(index === 0 && "active")}>
            {item}
          </span>
        ))}
      </div>
    );
  }
  if (kind === "divider")
    return <div className="ui-component ui-divider" style={style} />;

  return (
    <div className="ui-component ui-card" style={style}>
      <b>{payload.label}</b>
      {payload.detail ? <p>{payload.detail}</p> : null}
      {items.length
        ? items.map((item) => <span key={item}>{item}</span>)
        : null}
    </div>
  );
}

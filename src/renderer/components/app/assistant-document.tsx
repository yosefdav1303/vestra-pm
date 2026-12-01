import { FileDown, FilePlus, Printer, X } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { BlockEditor } from "@/renderer/components/app/block-editor";
import type { GeneratedDocument } from "@/renderer/lib/assistant-skills";
import { printDocument } from "@/renderer/lib/document-html";
import { t } from "@/renderer/lib/i18n";
import { exportDocx } from "@/renderer/lib/ipc/documents";

/**
 * Panel kanan Assistant: dokumen hasil AI yang bisa langsung diedit, disimpan
 * ke Notes, atau diekspor. Isinya milik pesan chat, jadi setiap ketikan ikut
 * tersimpan bersama riwayat chat.
 */
export function AssistantDocument({
  document,
  saving,
  onChange,
  onSave,
  onClose,
}: {
  document: GeneratedDocument;
  saving: boolean;
  onChange: (next: GeneratedDocument) => void;
  onSave: () => void;
  onClose: () => void;
}) {
  const [exporting, setExporting] = useState(false);
  const docx = async () => {
    setExporting(true);
    try {
      const path = await exportDocx(document.title, document.body);
      if (path) toast.success(t("Saved to {0}", path));
    } catch (error) {
      toast.error(String(error));
    } finally {
      setExporting(false);
    }
  };

  return (
    <aside className="col asst-doc" aria-label={t("Document")}>
      <div className="row asst-doc-bar">
        <span className="eyebrow grow">{t("Document")}</span>
        <button
          type="button"
          className="btn sm"
          disabled={saving}
          onClick={onSave}
        >
          <FilePlus />
          {t("Save to Notes")}
        </button>
        <button
          type="button"
          className="btn sm"
          disabled={exporting}
          onClick={docx}
        >
          <FileDown />
          DOCX
        </button>
        <button
          type="button"
          className="btn sm"
          onClick={() => printDocument(document.title, document.body)}
        >
          <Printer />
          PDF
        </button>
        <button
          type="button"
          className="ib"
          aria-label={t("Close document")}
          onClick={onClose}
        >
          <X />
        </button>
      </div>
      <div className="asst-doc-page">
        <input
          className="asst-doc-title"
          value={document.title}
          aria-label={t("Document title")}
          placeholder={t("Untitled")}
          onChange={(event) =>
            onChange({ ...document, title: event.target.value })
          }
        />
        <BlockEditor
          value={document.body}
          onChange={(body) => onChange({ ...document, body })}
          placeholder={t("Type '/' for commands…")}
        />
      </div>
    </aside>
  );
}

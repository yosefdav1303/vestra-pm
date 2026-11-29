import { FilePlus2, LayoutTemplate, Trash2 } from "lucide-react";
import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { toast } from "sonner";
import { PageHeader } from "@/renderer/components/app/page-header";
import { Button } from "@/renderer/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/renderer/components/ui/select";
import { useNotes } from "@/renderer/hooks/use-notes";
import {
  BUILTIN_TEMPLATES,
  loadCustomTemplates,
  type NoteTemplate,
  saveCustomTemplates,
} from "@/renderer/lib/templates";

export function TemplatesPage() {
  const notes = useNotes();
  const navigate = useNavigate();
  const [custom, setCustom] = useState<NoteTemplate[]>(loadCustomTemplates);
  const [source, setSource] = useState("none");

  const candidates = (notes.data ?? []).filter(
    (note) => note.folder !== "Archive",
  );

  const persist = (next: NoteTemplate[]) => {
    try {
      saveCustomTemplates(next);
      setCustom(next);
      return true;
    } catch {
      toast.error("Template tidak bisa disimpan: penyimpanan lokal penuh.");
      return false;
    }
  };

  const addFromNote = () => {
    const note = candidates.find((item) => item.id === Number(source));
    if (!note) return;
    const saved = persist([
      ...custom,
      {
        id: `custom-${Date.now()}`,
        name: note.title,
        description: `Dari note "${note.title}"`,
        folder: note.folder || "Work",
        tags: note.tags,
        body: note.body,
        builtin: false,
      },
    ]);
    if (saved) {
      setSource("none");
      toast.success(`Template "${note.title}" disimpan`);
    }
  };

  const card = (template: NoteTemplate) => (
    <article
      key={template.id}
      className="flex flex-col rounded-xl border border-border/70 bg-card/40 p-3.5"
    >
      <div className="flex items-start gap-2">
        <LayoutTemplate className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="min-w-0 flex-1">
          <h3 className="truncate text-[13px] font-bold">{template.name}</h3>
          <p className="mt-0.5 line-clamp-2 text-[11px] leading-5 text-muted-foreground">
            {template.description}
          </p>
        </div>
      </div>
      <pre className="mt-2.5 max-h-[110px] flex-1 overflow-hidden whitespace-pre-wrap rounded-lg bg-background/60 p-2.5 font-sans text-[10.5px] leading-5 text-muted-foreground">
        {template.body.slice(0, 260) || "Template kosong."}
      </pre>
      <div className="mt-2.5 flex items-center gap-2">
        <span className="rounded-full bg-secondary px-2 py-0.5 text-[9.5px] font-bold text-muted-foreground">
          {template.folder}
        </span>
        <div className="ml-auto flex items-center gap-1.5">
          {template.builtin ? null : (
            <Button
              variant="outline"
              size="icon"
              className="size-7"
              aria-label={`Hapus template ${template.name}`}
              onClick={() =>
                persist(custom.filter((item) => item.id !== template.id))
              }
            >
              <Trash2 className="size-3" />
            </Button>
          )}
          <Button
            size="sm"
            className="h-7 text-[10.5px]"
            onClick={() =>
              navigate(
                `/notes?new=1&template=${encodeURIComponent(template.id)}`,
              )
            }
          >
            <FilePlus2 className="size-3" /> Pakai
          </Button>
        </div>
      </div>
    </article>
  );

  return (
    <div className="grid gap-4">
      <PageHeader
        eyebrow="Library"
        title="Templates"
        description="Pakai template untuk membuka draft note baru. Note baru tersimpan setelah kamu menekan Buat note."
      />

      <section className="flex flex-wrap items-center gap-2 rounded-xl border border-border/70 bg-card/40 p-3">
        <span className="text-[11.5px] font-bold">
          Simpan note sebagai template
        </span>
        <Select value={source} onValueChange={setSource}>
          <SelectTrigger
            aria-label="Pilih note sumber"
            className="h-8 min-w-[220px] flex-1 text-[11.5px]"
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="none">Pilih note…</SelectItem>
            {candidates.map((note) => (
              <SelectItem key={note.id} value={String(note.id)}>
                {note.title}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Button
          size="sm"
          className="h-8 text-[10.5px]"
          disabled={source === "none"}
          onClick={addFromNote}
        >
          Simpan template
        </Button>
      </section>

      {custom.length > 0 ? (
        <section>
          <h2 className="mb-2 text-[10px] font-bold uppercase tracking-[0.12em] text-muted-foreground">
            Template saya · {custom.length}
          </h2>
          <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
            {custom.map(card)}
          </div>
        </section>
      ) : null}

      <section>
        <h2 className="mb-2 text-[10px] font-bold uppercase tracking-[0.12em] text-muted-foreground">
          Bawaan · {BUILTIN_TEMPLATES.length}
        </h2>
        <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
          {BUILTIN_TEMPLATES.map(card)}
        </div>
      </section>
    </div>
  );
}

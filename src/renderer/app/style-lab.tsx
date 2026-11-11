import type { ReactNode } from "react";
import {
  ArrowUpRight,
  CalendarClock,
  Check,
  CircleAlert,
  MoreHorizontal,
  Plus,
  Sparkles
} from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/renderer/components/ui/badge";
import { Button } from "@/renderer/components/ui/button";
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle
} from "@/renderer/components/ui/card";
import { Checkbox } from "@/renderer/components/ui/checkbox";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger
} from "@/renderer/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger
} from "@/renderer/components/ui/dropdown-menu";
import { Input } from "@/renderer/components/ui/input";
import { Label } from "@/renderer/components/ui/label";
import { Progress } from "@/renderer/components/ui/progress";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue
} from "@/renderer/components/ui/select";
import { Separator } from "@/renderer/components/ui/separator";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/renderer/components/ui/tabs";
import { Textarea } from "@/renderer/components/ui/textarea";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger
} from "@/renderer/components/ui/tooltip";
import { useNotes } from "@/renderer/hooks/use-notes";
import { useProjects } from "@/renderer/hooks/use-projects";
import { useTasks } from "@/renderer/hooks/use-tasks";
import { useWorkspace } from "@/renderer/hooks/use-workspace";

function Section({
  title,
  description,
  children
}: {
  title: string;
  description: string;
  children: ReactNode;
}) {
  return (
    <section className="rounded-xl border border-border/70 bg-card/40 p-5">
      <header className="mb-4">
        <h2 className="text-[13px] font-semibold tracking-tight">{title}</h2>
        <p className="mt-1 text-[11.5px] leading-5 text-muted-foreground">{description}</p>
      </header>
      {children}
    </section>
  );
}

export function StyleLab() {
  const status = useWorkspace();
  const notes = useNotes();
  const tasks = useTasks();
  const projects = useProjects();
  const pendingTriage =
    tasks.data?.filter((task) => task.needsTriage).length ?? 0;

  return (
    <main className="mx-auto w-full max-w-5xl px-7 py-10">
      <header className="mb-8">
        <p className="mb-2 text-[10.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
          Fase 3 · data layer
        </p>
        <h1 className="font-display text-[32px] font-extrabold leading-tight tracking-tight">
          Data SQLite sudah bertipe dan tercache
        </h1>
        <p className="mt-3 max-w-2xl text-[13px] leading-6 text-muted-foreground">
          Notes, tasks, dan projects dibaca lewat hook TanStack Query dengan schema zod di batas
          IPC. Tidak ada lagi <span className="font-mono text-[11.5px]">any</span> yang menyelinap
          dari Rust ke UI.
        </p>
        <div className="mt-4 flex flex-wrap items-center gap-2">
          <Badge variant="outline" className="gap-1.5 font-medium">
            <span
              className={`size-1.5 rounded-full ${status.data ? "bg-emerald-400" : "bg-muted-foreground"}`}
            />
            {status.isPending
              ? "menghubungi backend"
              : status.data
                ? `SQLite v${status.data.schemaVersion}`
                : "mode browser"}
          </Badge>
          <Badge variant="secondary" className="font-medium">
            Tailwind v4
          </Badge>
          <Badge variant="secondary" className="font-medium">
            React 18
          </Badge>
        </div>
      </header>

      <div className="mb-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
        {[
          { label: "Notes", value: notes.data?.length },
          { label: "Tasks", value: tasks.data?.length },
          { label: "Perlu triage", value: pendingTriage },
          { label: "Projects", value: projects.data?.length }
        ].map((item) => (
          <div
            key={item.label}
            className="rounded-xl border border-border/70 bg-card/40 px-4 py-3"
          >
            <strong className="block font-display text-2xl font-extrabold leading-none tracking-tight">
              {item.value ?? "–"}
            </strong>
            <span className="mt-1.5 block text-[10px] font-bold uppercase tracking-[0.1em] text-muted-foreground">
              {item.label}
            </span>
          </div>
        ))}
      </div>

      <div className="grid items-start gap-4 md:grid-cols-2">
        <Section title="Button" description="Semua varian dan ukuran yang dipakai di aplikasi.">
          <div className="flex flex-wrap items-center gap-2">
            <Button>
              <Plus className="size-4" />
              Quick add
            </Button>
            <Button variant="secondary">Secondary</Button>
            <Button variant="outline">Outline</Button>
            <Button variant="ghost">Ghost</Button>
            <Button variant="destructive">
              <CircleAlert className="size-4" />
              Hapus
            </Button>
            <Button variant="link" className="gap-1">
              Buka <ArrowUpRight className="size-3.5" />
            </Button>
          </div>
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <Button size="sm">Small</Button>
            <Button size="default">Default</Button>
            <Button size="lg">Large</Button>
            <Button size="icon" aria-label="Tambah">
              <Plus className="size-4" />
            </Button>
            <Button disabled>Disabled</Button>
          </div>
        </Section>

        <Section title="Form" description="Input, textarea, select, dan checkbox dengan label.">
          <div className="grid gap-3">
            <div className="grid gap-1.5">
              <Label htmlFor="lab-title">Judul task</Label>
              <Input id="lab-title" placeholder="Map onboarding friction" />
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="lab-priority">Prioritas</Label>
              <Select defaultValue="medium">
                <SelectTrigger id="lab-priority" className="w-full">
                  <SelectValue placeholder="Pilih prioritas" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="low">Low</SelectItem>
                  <SelectItem value="medium">Medium</SelectItem>
                  <SelectItem value="high">High</SelectItem>
                  <SelectItem value="urgent">Urgent</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="grid gap-1.5">
              <Label htmlFor="lab-note">Konteks</Label>
              <Textarea id="lab-note" placeholder="Definisi selesai, sumber, atau catatan…" />
            </div>
            <div className="flex items-center gap-2">
              <Checkbox id="lab-check" defaultChecked />
              <Label htmlFor="lab-check" className="text-[12px] font-medium">
                Masukkan ke sprint aktif
              </Label>
            </div>
          </div>
        </Section>

        <Section title="Feedback" description="Badge, progress, tooltip, dan toast.">
          <div className="flex flex-wrap items-center gap-2">
            <Badge>Default</Badge>
            <Badge variant="secondary">Sprint 24</Badge>
            <Badge variant="outline">Draft</Badge>
            <Badge variant="destructive">Blocked</Badge>
          </div>

          <div className="mt-5">
            <div className="mb-2 flex items-center justify-between text-[11px] font-medium text-muted-foreground">
              <span>Progres sprint</span>
              <span>68%</span>
            </div>
            <Progress value={68} />
          </div>

          <div className="mt-5 flex flex-wrap items-center gap-2">
            <Tooltip>
              <TooltipTrigger asChild>
                <Button variant="outline" size="sm">
                  Hover saya
                </Button>
              </TooltipTrigger>
              <TooltipContent>Tooltip memakai token popover yang sama.</TooltipContent>
            </Tooltip>
            <Button size="sm" variant="secondary" onClick={() => toast.success("Note tersimpan lokal")}>
              Toast sukses
            </Button>
            <Button size="sm" variant="outline" onClick={() => toast.error("Backend menolak aksi")}>
              Toast error
            </Button>
          </div>
        </Section>

        <Section title="Dialog, tabs, menu" description="Pola interaksi yang akan dipakai modul Notes dan Scrum.">
          <div className="flex flex-wrap items-center gap-2">
            <Dialog>
              <DialogTrigger asChild>
                <Button size="sm">Buka dialog</Button>
              </DialogTrigger>
              <DialogContent>
                <DialogHeader>
                  <DialogTitle>New task</DialogTitle>
                  <DialogDescription>
                    Dialog ini memakai wrapper yang sama untuk semua form di aplikasi.
                  </DialogDescription>
                </DialogHeader>
                <div className="grid gap-3">
                  <div className="grid gap-1.5">
                    <Label htmlFor="dialog-title">Judul</Label>
                    <Input id="dialog-title" placeholder="Apa yang perlu maju?" />
                  </div>
                </div>
                <DialogFooter>
                  <DialogClose asChild>
                    <Button variant="outline">Batal</Button>
                  </DialogClose>
                  <Button onClick={() => toast.success("Task dibuat")}>Buat task</Button>
                </DialogFooter>
              </DialogContent>
            </Dialog>

            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button size="sm" variant="outline">
                  Menu <MoreHorizontal className="size-4" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start">
                <DropdownMenuLabel>Aksi task</DropdownMenuLabel>
                <DropdownMenuSeparator />
                <DropdownMenuItem>
                  <Check className="size-4" /> Tandai selesai
                </DropdownMenuItem>
                <DropdownMenuItem>
                  <CalendarClock className="size-4" /> Pindah sprint
                </DropdownMenuItem>
                <DropdownMenuItem>
                  <Sparkles className="size-4" /> Tanya assistant
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>

          <Separator className="my-4" />

          <Tabs defaultValue="notes">
            <TabsList>
              <TabsTrigger value="notes">Notes</TabsTrigger>
              <TabsTrigger value="tasks">Tasks</TabsTrigger>
            </TabsList>
            <TabsContent value="notes" className="pt-3 text-[12px] leading-6 text-muted-foreground">
              Tab ini nantinya berisi daftar note dengan preview dan backlink.
            </TabsContent>
            <TabsContent value="tasks" className="pt-3 text-[12px] leading-6 text-muted-foreground">
              Tab ini nantinya berisi task yang terhubung ke note sumber.
            </TabsContent>
          </Tabs>
        </Section>
      </div>

      <Card className="mt-4 border-border/70 bg-card/40">
        <CardHeader>
          <CardTitle className="text-[13px]">Contoh kartu task</CardTitle>
          <CardDescription className="text-[11.5px]">
            Kombinasi badge, dropdown, dan tipografi dalam satu unit yang akan muncul di Scrum board.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <div className="flex items-start justify-between gap-3 rounded-lg border border-border/60 bg-background/60 p-3">
            <div className="min-w-0">
              <div className="mb-2 flex items-center gap-2">
                <Badge variant="destructive" className="text-[10px]">
                  High
                </Badge>
                <span className="font-mono text-[10px] text-muted-foreground">UX-142</span>
              </div>
              <p className="truncate text-[12.5px] font-semibold">Map onboarding friction</p>
              <p className="mt-1 text-[11px] text-muted-foreground">3 poin · Sprint 24</p>
            </div>
            <Button size="icon" variant="ghost" aria-label="Aksi task">
              <MoreHorizontal className="size-4" />
            </Button>
          </div>
        </CardContent>
      </Card>
    </main>
  );
}

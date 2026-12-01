import { create } from "zustand";

export type QuickAddTab = "note" | "task" | "file";

type TaskDraft = {
  title: string;
  description: string;
};

type UiState = {
  sidebarCollapsed: boolean;
  commandOpen: boolean;
  quickAddOpen: boolean;
  quickAddTab: QuickAddTab;
  taskDraft: TaskDraft | null;
  assistantSeed: string;
  /** API key sesi berjalan; sumber permanennya credential store OS. */
  apiKey: string;
  toggleSidebar: () => void;
  setCommandOpen: (open: boolean) => void;
  openQuickAdd: (tab?: QuickAddTab, draft?: TaskDraft) => void;
  closeQuickAdd: () => void;
  setQuickAddTab: (tab: QuickAddTab) => void;
  setAssistantSeed: (value: string) => void;
  setApiKey: (value: string) => void;
};

export const useUiStore = create<UiState>((set) => ({
  sidebarCollapsed: false,
  commandOpen: false,
  quickAddOpen: false,
  quickAddTab: "note",
  taskDraft: null,
  assistantSeed: "",
  apiKey: "",
  toggleSidebar: () =>
    set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
  setCommandOpen: (open) => set({ commandOpen: open }),
  openQuickAdd: (tab = "note", draft) =>
    set({
      quickAddOpen: true,
      quickAddTab: tab,
      taskDraft: draft ?? null,
    }),
  closeQuickAdd: () => set({ quickAddOpen: false, taskDraft: null }),
  setQuickAddTab: (tab) => set({ quickAddTab: tab }),
  setAssistantSeed: (value) => set({ assistantSeed: value }),
  setApiKey: (value) => set({ apiKey: value }),
}));

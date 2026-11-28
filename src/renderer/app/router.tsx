import { BrowserRouter, Navigate, Route, Routes } from "react-router-dom";
import { ArchivePage } from "@/renderer/pages/archive";
import { AssistantPage } from "@/renderer/pages/assistant";
import { CalendarPage } from "@/renderer/pages/calendar";
import { DiscoverPage } from "@/renderer/pages/discover";
import { FilesPage } from "@/renderer/pages/files";
import { InboxPage } from "@/renderer/pages/inbox";
import { NotesPage } from "@/renderer/pages/notes";
import { OverviewPage } from "@/renderer/pages/overview";
import { ProjectsPage } from "@/renderer/pages/projects";
import { ScrumPage } from "@/renderer/pages/scrum";
import { SettingsPage } from "@/renderer/pages/settings";
import { TodayPage } from "@/renderer/pages/today";
import { AppShell } from "./app-shell";

export function AppRouter() {
  return (
    <BrowserRouter
      future={{ v7_startTransition: true, v7_relativeSplatPath: true }}
    >
      <Routes>
        <Route element={<AppShell />}>
          <Route index element={<Navigate to="/today" replace />} />
          <Route path="/today" element={<TodayPage />} />
          <Route path="/calendar" element={<CalendarPage />} />
          <Route path="/overview" element={<OverviewPage />} />
          <Route path="/notes" element={<NotesPage />} />
          <Route path="/scrum" element={<ScrumPage />} />
          <Route path="/projects" element={<ProjectsPage />} />
          <Route path="/files" element={<FilesPage />} />
          <Route path="/assistant" element={<AssistantPage />} />
          <Route path="/discover" element={<DiscoverPage />} />
          <Route path="/inbox" element={<InboxPage />} />
          <Route path="/archive" element={<ArchivePage />} />
          <Route path="/settings" element={<SettingsPage />} />
          <Route path="*" element={<Navigate to="/today" replace />} />
        </Route>
      </Routes>
    </BrowserRouter>
  );
}

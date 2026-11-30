/** Template kerja: membuat project atau sprint berikut task awalnya. */
export type WorkTemplate = {
  id: string;
  kind: "project" | "sprint";
  name: string;
  description: string;
  goal: string;
  tasks: Array<{ title: string; priority: "high" | "medium" | "low" }>;
};

export const WORK_TEMPLATES: WorkTemplate[] = [
  {
    id: "launch",
    kind: "project",
    name: "Product launch",
    description: "From scope to release day, with a first sprint ready to run.",
    goal: "Ship the first public version",
    tasks: [
      { title: "Write the launch scope", priority: "high" },
      { title: "List release blockers", priority: "high" },
      { title: "Prepare release notes", priority: "medium" },
      { title: "Test the install on a clean machine", priority: "medium" },
      { title: "Announce the release", priority: "low" },
    ],
  },
  {
    id: "client",
    kind: "project",
    name: "Client project",
    description: "Kickoff, deliverables, review rounds, and handover.",
    goal: "Deliver the first milestone",
    tasks: [
      { title: "Hold the kickoff call", priority: "high" },
      { title: "Agree on deliverables and dates", priority: "high" },
      { title: "Send the first draft", priority: "medium" },
      { title: "Collect review feedback", priority: "medium" },
      { title: "Hand over files and close out", priority: "low" },
    ],
  },
  {
    id: "sprint-2w",
    kind: "sprint",
    name: "Two-week sprint",
    description: "Planning, mid-sprint check, demo, and retro over 14 days.",
    goal: "Finish the committed backlog items",
    tasks: [
      { title: "Sprint planning", priority: "high" },
      { title: "Mid-sprint check", priority: "medium" },
      { title: "Sprint demo", priority: "medium" },
      { title: "Sprint retro", priority: "low" },
    ],
  },
  {
    id: "sprint-bugs",
    kind: "sprint",
    name: "Bug bash week",
    description: "One week to triage, fix, and verify open bugs.",
    goal: "Close the open bug list",
    tasks: [
      { title: "Triage the open bugs", priority: "high" },
      { title: "Fix the high-priority bugs", priority: "high" },
      { title: "Verify the fixes", priority: "medium" },
      { title: "Note what caused the bugs", priority: "low" },
    ],
  },
];

export const SPRINT_DAYS: Record<string, number> = {
  launch: 14,
  client: 14,
  "sprint-2w": 14,
  "sprint-bugs": 7,
};

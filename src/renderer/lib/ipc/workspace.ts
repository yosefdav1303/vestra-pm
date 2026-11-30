import { call, callParsed } from "./client";
import { type WorkspaceStatus, workspaceStatusSchema } from "./schemas";

export function bootstrapWorkspace(): Promise<WorkspaceStatus> {
  return callParsed("bootstrap_workspace", (value) =>
    workspaceStatusSchema.parse(value),
  );
}

export function openWorkspaceFolder(folder: string): Promise<string> {
  return call<string>("open_workspace_folder", { folder });
}

export type WorkspaceMove = {
  root: string;
  adopted: boolean;
  previous: string;
};

/** Target kosong mengembalikan workspace ke folder bawaan. */
export function moveWorkspace(target: string): Promise<WorkspaceMove> {
  return call<WorkspaceMove>("move_workspace", { target });
}

export function exportWorkspaceBackup(): Promise<string> {
  return call<string>("export_workspace_backup");
}

export function exportWorkspaceCopy(): Promise<string> {
  return call<string>("export_workspace_copy");
}

export function checkWorkspaceIntegrity(): Promise<string> {
  return call<string>("check_workspace_integrity");
}

export function restoreWorkspaceBackup(bytes: number[]): Promise<string> {
  return call<string>("restore_workspace_backup", { bytes });
}

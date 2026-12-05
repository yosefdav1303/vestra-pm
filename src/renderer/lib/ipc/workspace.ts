import { z } from "zod";
import { call, callParsed } from "./client";
import { type WorkspaceStatus, workspaceStatusSchema } from "./schemas";

const backupSafetyStatusSchema = z
  .object({
    enabled: z.boolean(),
    last_backup_at: z.number().int().nullable(),
    retention_days: z.number().int(),
    snapshot_count: z.number().int(),
    total_bytes: z.number().int(),
    integrity: z.string(),
  })
  .transform(
    ({
      last_backup_at,
      retention_days,
      snapshot_count,
      total_bytes,
      ...rest
    }) => ({
      ...rest,
      lastBackupAt: last_backup_at,
      retentionDays: retention_days,
      snapshotCount: snapshot_count,
      totalBytes: total_bytes,
    }),
  );
export type BackupSafetyStatus = z.infer<typeof backupSafetyStatusSchema>;

const workspaceSnapshotSchema = z
  .object({
    path: z.string(),
    name: z.string(),
    source: z.string(),
    created_at: z.number().int(),
    size_bytes: z.number().int(),
    note_count: z.number().int(),
    task_count: z.number().int(),
    copied_attachments: z.number().int().default(0),
    missing_attachments: z.number().int().default(0),
    error_attachments: z.number().int().default(0),
    integrity: z.string(),
  })
  .transform(
    ({
      created_at,
      size_bytes,
      note_count,
      task_count,
      copied_attachments,
      missing_attachments,
      error_attachments,
      ...rest
    }) => ({
      ...rest,
      createdAt: created_at,
      sizeBytes: size_bytes,
      noteCount: note_count,
      taskCount: task_count,
      copiedAttachments: copied_attachments,
      missingAttachments: missing_attachments,
      errorAttachments: error_attachments,
    }),
  );
export type WorkspaceSnapshot = z.infer<typeof workspaceSnapshotSchema>;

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

/** Restore lewat dialog OS supaya workspace copy portable membawa lampiran dan chat. */
export function restoreWorkspaceBackupFile(): Promise<string> {
  return call<string>("restore_workspace_backup_file");
}

export function tickWorkspaceAutoBackup(): Promise<boolean> {
  return call<boolean>("tick_workspace_auto_backup");
}

export function backupWorkspaceNow(): Promise<string> {
  return call<string>("backup_workspace_now");
}

export function backupSafetyStatus(): Promise<BackupSafetyStatus> {
  return callParsed("backup_safety_status", (value) =>
    backupSafetyStatusSchema.parse(value),
  );
}

export function setAutoBackupEnabled(
  enabled: boolean,
): Promise<BackupSafetyStatus> {
  return callParsed(
    "set_auto_backup_enabled",
    (value) => backupSafetyStatusSchema.parse(value),
    { enabled },
  );
}

export function listWorkspaceSnapshots(): Promise<WorkspaceSnapshot[]> {
  return callParsed("list_workspace_snapshots", (value) =>
    z.array(workspaceSnapshotSchema).parse(value),
  );
}

export function restoreWorkspaceSnapshot(path: string): Promise<string> {
  return call<string>("restore_workspace_snapshot", { path });
}

export function exportWorkspaceJson(): Promise<string> {
  return call<string>("export_workspace_json");
}

export function exportNotesMarkdownZip(): Promise<string> {
  return call<string>("export_notes_markdown_zip");
}

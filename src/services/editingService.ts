import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface EditBranch {
  id: number;
  original_photo_id: number;
  name: string | null;
  head_version_id: number | null;
  created_from_version_id: number | null;
  is_default: boolean;
  created_at: string;
  updated_at: string;
}

export interface PhotoVersionNode {
  id: number;
  original_photo_id: number;
  version_number: number;
  file_path: string;
  file_name: string;
  source_app: string | null;
  file_size: number | null;
  hash: string | null;
  created_at: string;
  parent_version_id: number | null;
  branch_id: number | null;
  source_session_id: number | null;
  managed_path: string | null;
  source_path: string | null;
  status: string;
  is_final: boolean;
  note: string | null;
}

export interface EditSession {
  id: number;
  project_id: number;
  original_photo_id: number;
  input_version_id: number | null;
  branch_id: number | null;
  target_app: string;
  input_path: string;
  status: string;
  started_at: string;
  ended_at: string | null;
  detected_version_id: number | null;
}

export interface VersionGraph {
  original_photo_id: number;
  current_version_id: number | null;
  branches: EditBranch[];
  versions: PhotoVersionNode[];
}

export const editingService = {
  async getVersionGraph(photoId: number): Promise<VersionGraph> {
    return invoke<VersionGraph>("get_version_graph", { photoId });
  },

  async startEditSession(
    photoId: number,
    appName: string,
    inputVersionId?: number
  ): Promise<EditSession> {
    return invoke<EditSession>("start_edit_session", {
      photoId,
      appName,
      inputVersionId: inputVersionId ?? null,
    });
  },

  async completeEditSession(
    sessionId: number,
    exportedFilePath: string
  ): Promise<PhotoVersionNode> {
    return invoke<PhotoVersionNode>("complete_edit_session", {
      sessionId,
      exportedFilePath,
    });
  },

  async cancelEditSession(sessionId: number): Promise<void> {
    return invoke<void>("cancel_edit_session", { sessionId });
  },

  async checkoutVersion(photoId: number, versionId: number | null): Promise<void> {
    return invoke<void>("checkout_version", { photoId, versionId });
  },

  async createBranchFromVersion(
    photoId: number,
    versionId: number | null,
    branchName?: string
  ): Promise<EditBranch> {
    return invoke<EditBranch>("create_branch_from_version", {
      photoId,
      versionId,
      branchName: branchName ?? null,
    });
  },

  async markVersionFinal(versionId: number, isFinal: boolean): Promise<void> {
    return invoke<void>("mark_version_final", { versionId, isFinal });
  },

  async listOpenEditSessions(projectId: number): Promise<EditSession[]> {
    return invoke<EditSession[]>("list_open_edit_sessions", { projectId });
  },

  async onEditSessionStarted(
    callback: (data: { session_id: number; photo_id: number; target_app: string }) => void
  ): Promise<() => void> {
    return listen("edit-session-started", (event) => callback(event.payload as any));
  },

  async onEditSessionCompleted(
    callback: (data: { session_id: number; version: PhotoVersionNode }) => void
  ): Promise<() => void> {
    return listen("edit-session-completed", (event) => callback(event.payload as any));
  },
};

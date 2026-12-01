import { createContext, useContext } from "react";

/**
 * Who is driving this console. A tenant renting the Client through the Client
 * Market sees the same console as the owner; panels read this to switch to the
 * tenant endpoints or to render locked. The backend still enforces what a
 * tenant may call (`tenant_path` and `workspaceAccess` in the runtime contract).
 */
export type WorkspaceRole = "owner" | "tenant";

export interface WorkspaceScopeValue {
  role: WorkspaceRole;
  /** Commands this session may invoke; `null` means unrestricted (owner). */
  commands: ReadonlySet<string> | null;
  leaseId?: string;
  /** Lease end, Unix seconds. */
  leaseExpiresAt?: number;
  tenantEmail?: string | null;
  /** Owner only: the Client is listed on the Client Market. */
  marketListed?: boolean;
  onSignOut?: () => void;
}

export const OWNER_SCOPE: WorkspaceScopeValue = { role: "owner", commands: null };

export const WorkspaceScope = createContext<WorkspaceScopeValue>(OWNER_SCOPE);

export function useWorkspaceScope(): WorkspaceScopeValue {
  return useContext(WorkspaceScope);
}

export function useIsTenant(): boolean {
  return useContext(WorkspaceScope).role === "tenant";
}

export function useWorkspaceCommand(command: string): boolean {
  const { commands } = useContext(WorkspaceScope);
  return commands === null || commands.has(command);
}

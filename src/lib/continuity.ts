export type HandoffStatus = {
  libraryId: string; mount: string; revision: number; wasDirty: boolean; device: string; closedAt: number | null;
  reviewed: number; total: number; finder: number; shortcuts: number; deliveries: number; bulk: string | null;
  xmp: {sidecar: string; paths: string[]; error: string; attempted: number | null}[];
};
export type SyncPreview = { token: string; rows: {path: string; action: string; detail: string}[] };
export type ArchiveRecord = { id: string; created: number; excluded: number; verification: string;
  primary: string; secondary?: string | null; count: number; error?: string | null };
export type CheckRequest = {id:string; role:string; primary:string; secondary:string; source:string;
  newCopy:boolean; imported?:string; library?:string};
export type AuditProgress = {processed:number; total:number; bytes:number; totalBytes:number};
export type CopyAudit = {token:string; rows:{role:string;path:string;size:number;status:string;problem:string;from:string|null}[];
  bytes:number;required:number;verified:number;missing:number;conflicts:number;unreadable:number;unchecked:number;
  repairable:number;repaired:number;cancelled:boolean;warnings:string[];checkedAt:number;excluded:number};

export function branchWarning(root:string, state:HandoffStatus, remember=false) {
  const {libraryId, mount, revision} = state;
  try {
    const key = "cadris.mount." + libraryId;
    const previous = JSON.parse(localStorage.getItem(key) || "null");
    const path = "cadris.path." + root;
    const oldId = localStorage.getItem(path);
    if (remember) {
      localStorage.setItem(key, JSON.stringify({mount, revision}));
      localStorage.setItem(path, libraryId);
    }
    if (previous && (previous.mount !== mount || revision < previous.revision))
      return "圖庫識別碼相同，但位置身分已變更或版本回退，可能是複製的分支。請核對路徑，系統不會自動合併。";
    if (oldId && oldId !== libraryId) return "同一路徑的圖庫識別碼與上次不同，請確認磁碟。";
  } catch { /* optional device history */ }
  return "";
}

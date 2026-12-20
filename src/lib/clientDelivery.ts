import type { Decision } from "../types/photo";

export type Reply = { decision: Decision; rating: number; note: string };
export type ComparisonRow = { id: string; item: string; path: string; mine: Reply; client: Reply | null };
export type Comparison = {
  packs: { id: string; title: string }[];
  pack: string;
  token: string;
  undo: string | null;
  rows: ComparisonRow[];
  missing: number;
};
export type AdoptFields = { flags: boolean; stars: boolean; notes: boolean };
export type AdoptRequest = AdoptFields & { pack: string; token: string; items: string[]; undo: string | null };
export type AdoptChange = { path: string; before: Reply; after: Reply };
export type DeliveryBatch = {
  id: string; kind: "copy" | "single-html" | "folder"; title: string;
  destination: string; output: string | null; state: "running" | "interrupted" | "failed" | "done" | "paused";
  problem: string | null; started: number; updated: number; attempts: number;
  total: number; groups: number; ready: number; issues: string[];
};

export const filters = {
  all: "全部", chosen: "客戶選中", mine: "我保留但客戶未選", notes: "客戶有留言", different: "意見差異",
};
export type ReplyFilter = keyof typeof filters;

export function matchesReply({ mine, client }: ComparisonRow, filter: ReplyFilter) {
  switch (filter) {
    case "all": return true;
    case "chosen": return client?.decision === "keep";
    case "mine": return mine.decision === "keep" && client?.decision !== "keep";
    case "notes": return Boolean(client?.note.trim());
    case "different": return !!client && (
      (client.decision !== "unreviewed" && client.decision !== mine.decision) ||
      (client.rating > 0 && client.rating !== mine.rating) ||
      (!!client.note.trim() && client.note.trim() !== mine.note.trim()));
  }
}

export function changesReply({ mine, client }: ComparisonRow, fields: AdoptFields) {
  if (!client) return false;
  const note = "客戶：" + client.note.trim();
  return (fields.flags && client.decision !== "unreviewed" && client.decision !== mine.decision)
    || (fields.stars && client.rating > 0 && client.rating !== mine.rating)
    || (fields.notes && !!client.note.trim() && mine.note !== note && !mine.note.endsWith("\n" + note));
}

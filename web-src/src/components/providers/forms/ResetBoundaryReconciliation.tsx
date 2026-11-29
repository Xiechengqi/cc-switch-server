import React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { shareKeys } from "@/lib/query/share";
import { Button } from "@/components/ui/button";
import { codexBankedResetApi as api, parseResetBoundaryUtc, type CodexBankedResetTarget } from "@/lib/api/codexBankedReset";

const utc = (ms: number) => new Date(ms).toISOString();
const inputClass = "rounded border border-border-default bg-background px-2 py-1";
const prefix = "codexBankedReset.reconciliation.";

export function ResetBoundaryReconciliation({ target }: { target: CodexBankedResetTarget }) {
  const { t } = useTranslation();
  const [open, setOpen] = React.useState(false);
  const [id, setId] = React.useState("");
  const operations = useQuery({
    queryKey: ["codex_reset_operations", target], queryFn: () => api.listOperations(target), enabled: open, retry: false,
  });
  const pending = operations.data?.operations.filter(op => op.status !== "confirmed" && op.status !== "rejected") ?? [];
  const confirmed = operations.data?.operations.filter(op => op.status === "confirmed") ?? [];
  const operation = operations.data?.operations.find(op => op.operationId === id);
  return <details className="text-sm" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary className="cursor-pointer font-medium">{t(prefix + "title")}</summary>
    {open && <div className="mt-2 space-y-2">
      {operations.error && <p role="alert">{operations.error.message}</p>}
      {operations.isPending ? <p>{t("common.loading")}</p> : !operations.error && (pending.length + confirmed.length === 0
        ? <p>{t(prefix + "empty")}</p>
        : <select className={inputClass} aria-label={t(prefix + "operation")} value={operation?.operationId ?? ""} onChange={e => setId(e.target.value)}>
          <option value="">{t(prefix + "operation")}</option>
          {pending.map(op => <option key={op.operationId} value={op.operationId}>{utc(op.createdAtMs)} · {op.operationId}</option>)}
          {confirmed.length > 0 && <optgroup label={t(prefix + "confirmed")}>{confirmed.map(op =>
            <option key={op.operationId} value={op.operationId}>{utc(op.createdAtMs)} · {op.operationId}</option>)}</optgroup>}
        </select>)}
      {operation?.status === "confirmed" && <StoredReceipt id={operation.operationId} />}
      {operation && operation.status !== "confirmed" && <><p>{t(prefix + (operation.receiptRecognized ? "recognized" : "unknown"))}</p>
        <BoundaryReview key={operation.operationId} target={target} id={operation.operationId} /></>}
    </div>}
  </details>;
}

function StoredReceipt({ id }: { id: string }) {
  const { t } = useTranslation();
  const query = useQuery({ queryKey: ["codex_reset_receipt", id], queryFn: () => api.getReceipt(id), retry: false });
  const receipt = query.data?.receipt;
  const audit = receipt?.reconciliation;
  if (query.error) return <p role="alert">{query.error.message}</p>;
  if (query.isPending) return <p>{t("common.loading")}</p>;
  if (!audit) {
    const at = receipt?.effective_at_ms ?? receipt?.received_at_ms;
    return <p>{t(prefix + "confirmed")}{at != null && " · " + utc(at)}</p>;
  }
  return <div className="space-y-1">
    <p>{t(prefix + "audit", { actor: audit.actor, applied: utc(audit.appliedAtMs), effective: utc(audit.effectiveAtMs), mark: audit.usageWatermark })}</p>
    <p>{audit.evidence}</p>
    <ul>{audit.userDifferences.map(row => <li key={row.shareId + "/" + row.email}>
      {row.shareId} · {row.email} · {t(prefix + "disputed")} {row.disputedTokens ?? "—"} · {t(prefix + "newWindow")} {row.selectedDisputedTokens ?? "—"}
    </li>)}</ul>
  </div>;
}

function BoundaryReview({ target, id }: { target: CodexBankedResetTarget; id: string }) {
  const { t } = useTranslation();
  const client = useQueryClient();
  const [input, setInput] = React.useState("");
  const [selection, setSelection] = React.useState<number | null>(null);
  const [evidence, setEvidence] = React.useState("");
  const [offset, setOffset] = React.useState(0);
  const [needsPreview, setNeedsPreview] = React.useState(false);
  const query = useQuery({
    queryKey: ["codex_reset_review", target, id, selection, offset],
    queryFn: () => api.reviewBoundary(target, id, selection, offset),
    retry: false, refetchOnWindowFocus: false,
  });
  const data = query.data;
  const apply = useMutation({
    mutationFn: () => api.applyBoundary(target, id, selection!, data!.fingerprint, evidence.trim()),
    onError: () => setNeedsPreview(true),
    onSuccess: async () => {
      setNeedsPreview(true);
      await Promise.all([
        client.invalidateQueries({ queryKey: ["codex_reset_operations", target] }),
        client.invalidateQueries({ queryKey: shareKeys.all }),
      ]);
    },
  });
  const parsed = parseResetBoundaryUtc(input);
  const preview = async () => {
    if (!Number.isFinite(parsed)) return;
    setNeedsPreview(false);
    if (selection === parsed && offset === 0) await query.refetch();
    else { setSelection(parsed); setOffset(0); }
  };
  const busy = query.isFetching || apply.isPending;
  const choose = (text: string) => { setInput(text); setNeedsPreview(true); apply.reset(); };
  const times = data && [["created", data.createdAtMs], ["inferred", data.inferredStartMs],
    ["received", data.receivedAtMs], ["upstream", data.upstreamEffectiveAtMs]] as const;
  return <div className="space-y-2">
    {query.error && <p role="alert">{query.error.message}</p>}
    {data && <>
      {data.coverageFromMs != null && <p>{t(prefix + "coverage", { time: utc(data.coverageFromMs), mark: data.usageWatermark })}</p>}
      {!data.complete && <p>{t(prefix + "incomplete")}</p>}
      <div className="flex flex-wrap gap-2">{times?.map(([label, at]) => at != null &&
        <button type="button" className="underline" disabled={apply.isPending} key={label}
          onClick={() => choose(utc(at))}>{t(prefix + label)} · {utc(at)}</button>)}</div>
      <div className="overflow-x-auto"><table className="text-left text-xs"><thead><tr>
        {["user", "current", "disputed", "candidates", "baseline", "value"].map(key =>
          <th className="p-1" key={key}>{t(prefix + key)}</th>)}
      </tr></thead><tbody>{data.rows.map(row => <tr key={row.shareId + "/" + row.email}>
        <td className="p-1">{row.email}<br/>{row.shareId}</td><td>{row.currentPeriod} · {row.currentTokens ?? "—"}</td>
        <td>{row.disputedTokens ?? "—"}<br/>{t(prefix + "newWindow")} · {row.selectedDisputedTokens ?? "—"}</td><td>{row.candidates.map(c => <div key={c.startsAtMs}>{utc(c.startsAtMs)} · {c.tokens ?? "—"}</div>)}</td>
        <td>{row.baseline ? [row.baseline.targetTokens, row.baseline.cycleId, row.baseline.usageWatermark].join(" · ") : row.ordinaryBaseline ? [row.ordinaryBaseline.targetTokens, row.ordinaryBaseline.period, row.ordinaryBaseline.usageWatermark].join(" · ") : "—"}</td>
        <td>{row.disputedValue ? [row.disputedValue.observedPicos ?? "—", row.disputedValue.pendingRiskPicos ?? "—", row.disputedValue.status].join(" / ") : "—"}
          {row.selectedDisputedValue && <div>{t(prefix + "newWindow")} · {[row.selectedDisputedValue.observedPicos ?? "—",row.selectedDisputedValue.pendingRiskPicos ?? "—",row.selectedDisputedValue.status].join(" / ")}</div>}</td>
      </tr>)}</tbody></table></div>
      {data.requests.length > 0 && <details><summary>{t(prefix + "requests", { count: data.requestCount ?? undefined })}</summary>
        <ul>{data.requests.map(r => <li className="break-all text-xs" key={r.requestId}>{utc(r.startedAtMs)} · {r.shareId} · {r.email} · {r.requestId} · {r.tokens} Token · {t(prefix + (r.newWindow ? "newWindow" : "oldWindow"))}</li>)}</ul>
        <Button type="button" size="sm" disabled={!offset || busy} onClick={() => setOffset(offset - 100)}>←</Button>
        <Button type="button" size="sm" disabled={offset + data.requests.length >= (data.requestCount ?? 0) || busy} onClick={() => setOffset(offset + 100)}>→</Button>
      </details>}
      <p>{t(prefix + "selected", { time: utc(data.selectedAtMs) })}</p>
    </>}
    <label className="grid gap-1">{t(prefix + "boundary")}
      <input className={inputClass} disabled={apply.isPending} value={input} onChange={e => choose(e.target.value)} placeholder="YYYY-MM-DDTHH:mm:ss.sssZ" /></label>
    <Button type="button" size="sm" variant="outline" disabled={busy || !Number.isFinite(parsed)} onClick={preview}>{t(prefix + "preview")}</Button>
    <label className="grid gap-1">{t(prefix + "evidence")}
      <textarea className={inputClass} disabled={apply.isPending} maxLength={1024} value={evidence} onChange={e => setEvidence(e.target.value)} /></label>
    <Button type="button" size="sm" disabled={busy || query.isError || needsPreview || !data?.canApply || !evidence.trim() || selection !== parsed || selection !== data.selectedAtMs}
      onClick={() => apply.mutate()}>{t(prefix + "apply")}</Button>
    {apply.error && <p role="alert">{t(prefix + "recheck")} · {apply.error.message}</p>}
  </div>;
}

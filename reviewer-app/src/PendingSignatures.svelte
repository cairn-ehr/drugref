<script lang="ts">
  /** Resumable queue for revisions without a registry-unobjected signature. */

  import { errorText } from "./lib/commandError";
  import { onMount } from "svelte";
  import ReviewSigning from "./ReviewSigning.svelte";
  import { classKeyParts, loadClassRecord } from "./lib/classLabEffects";
  import { loadReviewDecision } from "./lib/decisions";
  import { loadLabEffectRecord } from "./lib/labEffects";
  import { workingRecordDate, wireLabel as label } from "./lib/presentation";
  import { loadPendingReviewSignatures } from "./lib/signing";
  import type { PendingReviewSignature, SignedRevisionRecord } from "./lib/types";

  let pending = $state<PendingReviewSignature[]>([]);
  let selected = $state<PendingReviewSignature | null>(null);
  let record = $state<SignedRevisionRecord | null>(null);
  let loading = $state(true);
  let recordLoading = $state(false);
  let errorMessage = $state("");

  /** The selected row's revision inside its record; revision ids are unique only within a kind. */
  let revision = $derived.by(() => {
    if (!record || !selected) return null;
    const revisions = "history" in record ? record.history : record.rulings;
    return revisions.find((item): boolean => item.revisionId === selected?.revisionId) ?? null;
  });

  onMount((): void => void refresh());

  /** Reload the database-derived sign-off queue and retain a stable selection. */
  async function refresh(): Promise<void> {
    loading = true;
    errorMessage = "";
    try {
      pending = await loadPendingReviewSignatures();
      selected =
        pending.find(
          (item): boolean =>
            `${item.kind}-${item.revisionId}` === `${selected?.kind}-${selected?.revisionId}`,
        ) ??
        pending[0] ??
        null;
      if (selected) await loadSelected(selected);
      else record = null;
    } catch (error) {
      errorMessage = errorText(error);
    } finally {
      loading = false;
    }
  }

  /** Load complete immutable history for the selected resumable revision. */
  async function loadSelected(item: PendingReviewSignature): Promise<void> {
    selected = item;
    record = null;
    recordLoading = true;
    errorMessage = "";
    try {
      let loaded: SignedRevisionRecord;
      if (item.kind === "lab_effect") loaded = await loadLabEffectRecord(item.targetKey);
      else if (item.kind === "class_lab_effect") {
        const { classUuid, analyteCode } = classKeyParts(item.targetKey);
        loaded = await loadClassRecord(classUuid, analyteCode);
      } else loaded = await loadReviewDecision({ kind: item.kind, targetKey: item.targetKey });
      // A slower load for an earlier click must not show its record under a newer selection.
      if (selected === item) record = loaded;
    } catch (error) {
      if (selected === item) errorMessage = errorText(error);
    } finally {
      if (selected === item) recordLoading = false;
    }
  }

  /** Remove a newly signed row by refreshing the authoritative resume queue. */
  function signed(updated: SignedRevisionRecord): void {
    record = updated;
    void refresh();
  }
</script>

<section class="pending-layout">
  <div class="pending-list-panel">
    <div class="admin-card-head"><div><p class="section-label">Detached workflow</p><h2>Pending signatures</h2></div><span class="count-pill">{pending.length}</span></div>
    {#if loading}<p class="admin-empty">Loading sign-off queue…</p>{/if}
    {#if errorMessage}<div class="record-error" role="alert"><span>{errorMessage}</span><button type="button" onclick={() => void refresh()}>Try again</button></div>{/if}
    <div class="pending-list">
      {#each pending as item (`${item.kind}-${item.revisionId}`)}
        <button class="pending-row" class:active={selected?.kind === item.kind && selected?.revisionId === item.revisionId} type="button" onclick={() => void loadSelected(item)}>
          <span><strong>{item.subjectName}</strong><small>{item.objectName}</small></span>
          <span><b>{item.pendingReason === "needs_counter_signature" ? "Counter-sign" : item.pendingReason === "bad_signature" ? "Re-sign" : label(item.decision)}</b><small>#{item.revisionId} · {workingRecordDate(item.reviewedAt)}</small></span>
        </button>
      {:else}
        {#if !loading && !errorMessage}<p class="admin-empty">Every current GUI revision has a verified, registry-unobjected detached signature.</p>{/if}
      {/each}
    </div>
  </div>

  <article class="pending-detail-panel">
    {#if selected && record}
      <p class="section-label">Resume sign-off</p><h2>{selected.subjectName}</h2><p class="pending-object">{selected.objectName}</p>
      <p class="pending-attribution">{label(selected.decision)} · recorded by {selected.reviewedBy} at {workingRecordDate(selected.reviewedAt)}</p>
      {#if selected.pendingReason === "needs_counter_signature"}
        <p class="counter-sign-notice"><strong>Counter-signature required.</strong> The registry objects to {selected.objectedSignatureCount} existing {selected.objectedSignatureCount === 1 ? "signature" : "signatures"}. Confirm the complete current payload before adding an independent signature.</p>
      {:else if selected.pendingReason === "bad_signature"}
        <p class="counter-sign-notice"><strong>Signature does not verify.</strong> No recorded signature verifies over this revision's current content (for example, one was copied from another revision, or the revision was altered after signing). Confirm the complete current payload before signing it again.</p>
      {/if}
      {#if revision}
        <ReviewSigning item={selected} {revision} onSigned={signed} />
      {:else}
        <p class="signature-status-warning" role="alert">Revision #{selected.revisionId} is not in this record any more; refresh the queue.</p>
      {/if}
    {:else if recordLoading}
      <p class="admin-empty">Loading revision history…</p>
    {:else if selected && errorMessage}
      <p class="admin-empty">Revision #{selected.revisionId} could not be loaded; see the error beside the queue.</p>
    {:else}
      <p class="admin-empty">Choose a revision to resume signing.</p>
    {/if}
  </article>
</section>

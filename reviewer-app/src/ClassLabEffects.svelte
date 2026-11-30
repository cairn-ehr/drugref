<script lang="ts">
  /**
   * Class lab-effect rulings (#294): find a drug class, pick an analyte, see every member's
   * label evidence, and rule once for the whole class (or take a class ruling back). Signing
   * happens later, from Pending signatures, as for every other ruling.
   */

  import ClassMemberTable from "./ClassMemberTable.svelte";
  import ClassRulingForm from "./ClassRulingForm.svelte";
  import LabEffectReview from "./LabEffectReview.svelte";
  import {
    classCoMedicationChoices,
    loadClassRecord,
    searchClasses,
    summaryLine,
    type ClassDraft,
  } from "./lib/classLabEffects";
  import { liveRevisionFor, onsetLabel, rulingFormFromRuling, rulingGroups, type LabEffectRulingForm } from "./lib/labEffects";
  import { signatureStatusLabel, workingRecordDate } from "./lib/presentation";
  import type {
    ClassLabEffectRecord,
    ClassMemberEvidence,
    ClassSearchResponse,
    ClassSearchResult,
    CreateClassLabEffectRulingRequest,
  } from "./lib/classLabEffectTypes";
  import type { LabEffectRuling } from "./lib/labEffectTypes";
  import type { ReviewRecordQuery } from "./lib/types";

  /** The analyte a freshly picked class opens on; the picker then offers every analyte. */
  const DEFAULT_ANALYTE = "potassium";

  let { reviewerName }: { reviewerName: string } = $props();
  let query = $state("");
  let results = $state<ClassSearchResponse | null>(null);
  let searching = $state(false);
  let searchError = $state("");
  let selected = $state<ClassSearchResult | null>(null);
  let analyteCode = $state(DEFAULT_ANALYTE);
  let record = $state<ClassLabEffectRecord | null>(null);
  let loading = $state(false);
  let loadError = $state("");
  let status = $state("");
  let warning = $state("");
  let form = $state<LabEffectRulingForm>(blankForm());
  let withdrawing = $state<LabEffectRuling | null>(null);
  /**
   * Bumped whenever the draft is replaced (cancel, revise, withdraw, re-assert, after a write).
   * The form is keyed on it, so a replaced draft always remounts the form: an open preview or a
   * typed member count never carries over to a different request.
   */
  let draftVersion = $state(0);
  let drugItem = $state<(ReviewRecordQuery & { name: string }) | null>(null);

  let draft = $derived<ClassDraft | null>(
    form.role === null ? null : { direction: form.direction, role: form.role, coMedication: form.coMedication },
  );
  let choices = $derived(record ? classCoMedicationChoices(record) : []);
  let groups = $derived(record ? rulingGroups(record) : []);

  /** An empty draft: role unchosen, so no default can record "causes" by accident. */
  function blankForm(): LabEffectRulingForm {
    return { direction: "high", role: null, coMedication: { kind: "none" }, verdict: "holds", onsetMinDays: null, onsetMaxDays: null, method: "" };
  }

  /** Search class names for the literal text typed. */
  async function search(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    searching = true;
    searchError = "";
    results = null; // a failed search must not leave the previous search's classes under its error
    try {
      results = await searchClasses(query.trim());
    } catch (error) {
      // A native (Tauri) refusal is a plain string; the preview refusal is an Error, shown without its "Error: " prefix.
      searchError = error instanceof Error ? error.message : String(error);
    } finally {
      searching = false;
    }
  }

  /** Load the selected class's record for the chosen analyte; false when the load failed. */
  async function load(): Promise<boolean> {
    if (!selected) return false;
    const wanted = `${selected.classUuid}:${analyteCode}`;
    loading = true;
    loadError = "";
    try {
      const loaded = await loadClassRecord(selected.classUuid, analyteCode);
      // A slower load for an earlier pick must not replace a newer one.
      if (wanted === `${selected?.classUuid}:${analyteCode}`) {
        // A reload (e.g. after a write in a member's drug panel) found other members: the draft's preview is void.
        if (record && `${record.classUuid}:${record.analyteCode}` === wanted && record.reachDigest !== loaded.reachDigest) {
          resetDraft();
          warning = "The class's members changed since this record was loaded. The record has been reloaded; check it, then draft the ruling again.";
        }
        record = loaded;
      }
      return true;
    } catch (error) {
      loadError = error instanceof Error ? error.message : String(error);
      return false;
    } finally {
      loading = false;
    }
  }

  /** Open a class (or another analyte of it) with a fresh draft. */
  function open(next: ClassSearchResult, code: string): void {
    selected = next;
    analyteCode = code;
    record = null;
    resetDraft();
    status = "";
    warning = "";
    drugItem = null;
    void load();
  }

  /** Clear the draft back to blank. */
  function resetDraft(): void {
    form = blankForm();
    withdrawing = null;
    draftVersion += 1;
  }

  /** Prefill a `holds` draft from a live ruling: revise a `holds`, re-assert a withdrawn key, or revise any other verdict to `holds`. */
  function revise(ruling: LabEffectRuling): void {
    form = { ...rulingFormFromRuling(ruling), verdict: "holds" };
    withdrawing = null;
    draftVersion += 1;
    status = "";
  }

  /** Put a live class ruling (any verdict but `withdrawn`) into the form's withdraw mode. */
  function withdraw(ruling: LabEffectRuling): void {
    form = rulingFormFromRuling(ruling);
    withdrawing = ruling;
    draftVersion += 1;
    status = "";
  }

  /** Show the service's record after a write and say whether it wrote anything. */
  function recorded(updated: ClassLabEffectRecord, request: CreateClassLabEffectRulingRequest): void {
    const unchanged = request.expectedRevisionId !== null && liveRevisionFor(updated, request) === request.expectedRevisionId;
    status = unchanged
      ? `No change: identical to revision #${request.expectedRevisionId}. Nothing was written.`
      : `${request.verdict === "withdrawn" ? "Withdrawal" : "Class ruling"} recorded for ${updated.memberCount} members. Sign it from Pending signatures.`;
    record = updated;
    warning = "";
    resetDraft();
  }

  /** Drop the draft, reload the record, and say why (`lead`) and how the reload went. */
  function reloadSaying(lead: string): void {
    resetDraft();
    status = "";
    void load().then((reloaded): void => {
      warning = `${lead} ${reloaded ? "The record has been reloaded; check it, then draft the ruling again." : "Reloading failed too; reload the record before drafting again."}`;
    });
  }

  /** The key's live revision or the class's members moved meanwhile: reload and say so. */
  function stale(message: string): void {
    reloadSaying(`Nothing was saved: ${message}.`);
  }

  /**
   * The write's reply was lost, so nobody knows whether it was recorded; if it was, it is already
   * live for every member. Reload so the rulings list shows what the service holds.
   */
  function unconfirmed(message: string): void {
    reloadSaying(`The review service's reply was lost (${message}), so the ruling may or may not have been recorded. If it is in the list of class rulings, it is already in force.`);
  }

  /** Open a member's drug panel below the table. */
  function openDrug(member: ClassMemberEvidence): void {
    if (member.drugTargetKey) drugItem = { kind: "lab_effect", targetKey: member.drugTargetKey, name: member.displayName };
  }

  /** Render a wire spelling as words. */
  function label(value: string): string {
    return value.replaceAll("_", " ");
  }
</script>

<section class="pending-layout">
  <div class="pending-list-panel">
    <div class="admin-card-head"><div><p class="section-label">Rule once for a whole class</p><h2>Class rulings</h2></div><span class="count-pill">{results ? results.classes.length : "–"}</span></div>
    <form class="queue-tools" onsubmit={search}>
      <label class="search-box"><span aria-hidden="true">⌕</span><input aria-label="Search class names" placeholder="Search class names" bind:value={query} /></label>
      <button class="secondary-button lab-rule-button" type="submit" disabled={searching}>{searching ? "Searching…" : "Search"}</button>
    </form>
    {#if searchError}<p class="record-error" role="alert">{searchError}</p>{/if}
    {#if results?.truncated}<p class="record-status">More classes match; showing the first {results.classes.length}. Refine the search.</p>{/if}
    <div class="pending-list">
      {#each results?.classes ?? [] as item (item.classUuid)}
        <button class="pending-row" class:active={selected?.classUuid === item.classUuid} type="button" onclick={() => open(item, DEFAULT_ANALYTE)}>
          <span><strong>{item.className}</strong><small>{item.source}{item.conceptType ? ` · ${item.conceptType}` : ""}</small></span>
          <span><b>{item.memberCount} {item.memberCount === 1 ? "member" : "members"}</b></span>
        </button>
      {:else}
        {#if results}<p class="admin-empty">No class that reaches a drug matches this text.</p>{/if}
      {/each}
    </div>
  </div>

  <article class="pending-detail-panel">
    {#if loading}<p class="record-status">Loading class record…</p>{/if}
    {#if loadError}<div class="record-error" role="alert"><span>{loadError}</span>{#if selected}<button type="button" onclick={() => void load()}>Reload record</button>{/if}</div>{/if}
    {#if status}<p class="form-success" role="status">{status}</p>{/if}
    {#if warning}<p class="signature-status-warning" role="alert">{warning}</p>{/if}
    {#if record && selected && !loadError}
      <p class="section-label">{record.classSource}{record.conceptType ? ` · ${record.conceptType}` : ""} · {record.memberCount} members</p>
      <h2>{record.className}</h2>
      <p class="counter-sign-notice" role="note"><strong>Machine-read label statements, not confirmed. No reading is not the same as no effect.</strong></p>
      <div class="decision-grid">
        <label class="wide"><span>Analyte</span><select value={record.analyteCode} onchange={(event) => selected && open(selected, event.currentTarget.value)}>{#each record.analytes as analyte (analyte.analyteCode)}<option value={analyte.analyteCode}>{analyte.analyteName} — {analyte.membersWithReadings} {analyte.membersWithReadings === 1 ? "member" : "members"} with readings</option>{/each}</select></label>
      </div>
      <p class="record-status" aria-live="polite">{draft ? summaryLine(record, draft) : "Choose a role below to count which members support the drafted ruling."}</p>

      <div class="section-heading"><div><p class="section-label">Draft</p><h3>{withdrawing ? "Withdraw a class ruling" : "New or revised class ruling"}</h3></div></div>
      {#key draftVersion}<ClassRulingForm {record} bind:form {withdrawing} onRecorded={recorded} onStale={stale} onUnconfirmed={unconfirmed} onCancel={resetDraft} />{/key}

      <div class="section-heading"><div><p class="section-label">Clinical judgement</p><h3>Class rulings on {record.analyteName}</h3></div><span>{record.rulings.length} revisions</span></div>
      <div class="decision-history">
        {#each groups as group (group[0].revisionId)}
          {#each group as ruling (ruling.revisionId)}
            <article class="decision-revision" class:decision-revision--current={ruling.supersededBy === null} class:lab-ruling--history={ruling.supersededBy !== null}>
              <div><strong>{label(ruling.verdict)} · {label(ruling.role)} · {label(ruling.direction)}</strong><span>{ruling.supersededBy === null ? "Current" : `Superseded by #${ruling.supersededBy}`} · #{ruling.revisionId} · {signatureStatusLabel(ruling.signatureStatus)}</span></div>
              <small>{ruling.coMedication.kind === "none" ? "drug alone" : `with ${ruling.coMedicationName ?? ruling.coMedication.uuid} (${ruling.coMedication.kind})`}</small>
              {#if ruling.onsetMinDays !== null || ruling.onsetMaxDays !== null}<small><b>Onset</b> {onsetLabel(ruling.onsetMinDays, ruling.onsetMaxDays)}</small>{/if}
              {#if ruling.method}<small><b>Assay method</b> {ruling.method}</small>{/if}
              <footer>{ruling.reviewedBy} · {workingRecordDate(ruling.reviewedAt)} · against {ruling.reviewedAgainst}</footer>
              {#if ruling.supersededBy === null}
                <div class="decision-preview-actions">
                  {#if ruling.verdict === "withdrawn"}
                    <button class="secondary-button lab-rule-button" type="button" onclick={() => revise(ruling)}>Re-assert</button>
                  {:else}
                    <!-- A class `does_not_hold` (written by the Python CLI) can only become `holds` or be withdrawn here. -->
                    <button class="secondary-button lab-rule-button" type="button" onclick={() => revise(ruling)}>{ruling.verdict === "holds" ? "Revise" : "Revise to holds"}</button>
                    <button class="secondary-button lab-rule-button" type="button" onclick={() => withdraw(ruling)}>Withdraw</button>
                  {/if}
                </div>
              {/if}
            </article>
          {/each}
        {:else}
          <p class="record-empty">No class ruling has been recorded on this class and analyte.</p>
        {/each}
      </div>

      <div class="section-heading"><div><p class="section-label">Evidence</p><h3>Members</h3></div><span>{record.members.length}</span></div>
      <ClassMemberTable members={record.members} {draft} {choices} onOpenDrug={openDrug} />

      {#if drugItem}
        <div class="section-heading"><div><p class="section-label">Drug panel</p><h3>{drugItem.name}</h3></div><button class="secondary-button" type="button" onclick={() => (drugItem = null)}>Close</button></div>
        {#key drugItem.targetKey}<LabEffectReview item={drugItem} {reviewerName} onRecorded={() => void load()} />{/key}
      {/if}
    {:else if !loading && !loadError}
      <p class="admin-empty">Search for a class and choose it to see its members' label evidence.</p>
    {/if}
  </article>
</section>

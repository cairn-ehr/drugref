<script lang="ts">
  /**
   * Class lab-effect rulings (#294): find a drug class, pick an analyte, see every member's
   * label evidence, and rule once for the whole class (or take a class ruling back). Signing
   * happens later, from Pending signatures, as for every other ruling. Under each live class
   * "does not hold" the screen names the members that joined after it (#321): the ruling does
   * not cover them until it is extended to the current members.
   */

  import { errorText } from "./lib/commandError";
  import ClassMemberTable from "./ClassMemberTable.svelte";
  import ClassRulingForm from "./ClassRulingForm.svelte";
  import LabEffectReview from "./LabEffectReview.svelte";
  import {
    classCoMedicationChoices,
    classFormFromRuling,
    classVerdictOf,
    extendOffered,
    joinerNotice,
    loadClassRecord,
    searchClasses,
    summaryLine,
    type ClassDraft,
  } from "./lib/classLabEffects";
  import { liveRevisionFor, onsetLabel, rulingFormFromRuling, rulingGroups, type LabEffectRulingForm } from "./lib/labEffects";
  import { signatureStatusLabel, workingRecordDate, wireLabel as label, coMedicationText } from "./lib/presentation";
  import type {
    ClassLabEffectRecord,
    ClassMemberEvidence,
    ClassSearchResponse,
    ClassSearchResult,
    CreateClassLabEffectRulingRequest,
  } from "./lib/classLabEffectTypes";
  import type { LabEffectRuling } from "./lib/labEffectTypes";
  import type { ReviewRecordQuery } from "./lib/types";

  let { reviewerName }: { reviewerName: string } = $props();
  let query = $state("");
  let results = $state<ClassSearchResponse | null>(null);
  let searching = $state(false);
  let searchError = $state("");
  let selected = $state<ClassSearchResult | null>(null);
  /** The analyte shown; null until a freshly picked class's record says which one it opened on. */
  let analyteCode = $state<string | null>(null);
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
  /**
   * True while the form's write is in flight. The buttons that replace the draft are disabled,
   * and a drug panel's reload waits (`reloadAfterWrite`), so the form stays mounted to show the
   * write's reply and a membership change is never applied under a draft nobody re-checked.
   */
  let saving = $state(false);
  /** A member's drug panel recorded during a class write: reload once that write settles. */
  let reloadAfterWrite = $state(false);
  /**
   * Counts loads and writes. Only the newest may set the record or the loading/error lines, so
   * a slower earlier load never replaces a newer pick or the record a write just returned.
   * A plain number, not state: nothing renders it.
   */
  let loadSeq = 0;
  let drugItem = $state<(ReviewRecordQuery & { name: string }) | null>(null);

  let draft = $derived<ClassDraft | null>(
    form.role === null
      ? null
      : { direction: form.direction, role: form.role, coMedication: form.coMedication, verdict: classVerdictOf(form) },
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
      searchError = errorText(error);
    } finally {
      searching = false;
    }
  }

  /** Load the selected class's record for the chosen analyte; false when the load failed. */
  async function load(): Promise<boolean> {
    if (!selected) return false;
    const mine = ++loadSeq;
    loading = true;
    loadError = "";
    try {
      const loaded = await loadClassRecord(selected.classUuid, analyteCode);
      // Superseded: report "reloaded" to the caller; the newer load or write sets the screen.
      if (mine !== loadSeq) return true;
      // A reload of the same record (e.g. after a write in a member's drug panel) found other
      // members: the draft's preview is void. No load runs mid-write (drug-panel reloads wait for
      // `saving` to clear), so resetting here never remounts the form under an in-flight write.
      const membersMoved = record?.targetKey === loaded.targetKey && record.reachDigest !== loaded.reachDigest;
      if (membersMoved) {
        resetDraft();
        status = "";
        warning =
          "The class's members changed since this record was loaded. The record has been reloaded; check it, then draft the ruling again.";
      }
      record = loaded;
      analyteCode = loaded.analyteCode; // a later reload stays on the analyte the class opened on
      return true;
    } catch (error) {
      if (mine !== loadSeq) return true;
      loadError = errorText(error);
      return false;
    } finally {
      if (mine === loadSeq) loading = false;
    }
  }

  /** Open a class (or another analyte of it) with a fresh draft; null = the service picks the analyte. */
  function open(next: ClassSearchResult, code: string | null): void {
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

  /**
   * Prefill a draft from a live ruling, keeping its verdict: revise it, re-assert a withdrawn key
   * (as `holds`), or extend a "does not hold" to the current members (the same values; the
   * preview and the write are the ordinary ones, and the new revision covers today's members).
   */
  function revise(ruling: LabEffectRuling): void {
    form = classFormFromRuling(ruling);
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
    loadSeq += 1; // a load started before the write must not replace the record it returned
    loading = false;
    loadError = ""; // a reload that failed mid-write must not hide the record the write returned
    record = updated;
    warning = "";
    resetDraft();
  }

  /**
   * Drop the draft, reload the record, and say why (`lead`) and how the reload went. The warning
   * is dropped if the reviewer opened another class or analyte, or recorded, meanwhile.
   */
  function reloadSaying(lead: string): void {
    resetDraft();
    status = "";
    const at = selected;
    const code = analyteCode;
    reloadAfterWrite = false; // this reload also picks up any drug-panel write that was waiting
    void load().then((reloaded): void => {
      if (selected !== at || analyteCode !== code || status) return;
      warning = `${lead} ${reloaded ? "The record has been reloaded; check it, then draft the ruling again." : "Reloading failed too; reload the record before drafting again."}`;
    });
  }

  /** The key's live revision or the class's members moved meanwhile: reload and say so. */
  function stale(message: string): void {
    reloadSaying(`Nothing was saved: ${message}.`);
  }

  /**
   * The write's reply was lost, so nobody knows whether it was recorded; if it was, it is already
   * live for every member. With `recorded` (#397) it was, but could not be read back. Reload so the
   * rulings list shows what the service holds.
   */
  function unconfirmed(message: string, recorded = false): void {
    if (recorded) return reloadSaying("The class ruling was recorded, but the review service could not read the record back.");
    reloadSaying(`The review service's reply was lost (${message}), so the ruling may or may not have been recorded. If it is in the list of class rulings, it is already in force.`);
  }

  /** A drug panel recorded: reload now, or once the class write in flight settles. */
  function drugRecorded(): void {
    if (saving) reloadAfterWrite = true;
    else void load();
  }

  $effect(() => {
    if (!saving && reloadAfterWrite) {
      reloadAfterWrite = false;
      void load();
    }
  });

  /** Open a member's drug panel below the table. */
  function openDrug(member: ClassMemberEvidence): void {
    if (member.drugTargetKey) drugItem = { kind: "lab_effect", targetKey: member.drugTargetKey, name: member.displayName };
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
        <button class="pending-row" class:active={selected?.classUuid === item.classUuid} type="button" disabled={saving} onclick={() => open(item, null)}>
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
        <label class="wide"><span>Analyte</span><select value={record.analyteCode} disabled={saving} onchange={(event) => selected && open(selected, event.currentTarget.value)}>{#each record.analytes as analyte (analyte.analyteCode)}<option value={analyte.analyteCode}>{analyte.analyteName} — {analyte.membersWithReadings} {analyte.membersWithReadings === 1 ? "member" : "members"} with readings</option>{/each}</select></label>
      </div>
      <p class="record-status" aria-live="polite">{draft ? summaryLine(record, draft) : "Choose a role below to count which members support the drafted ruling."}</p>

      <div class="section-heading"><div><p class="section-label">Draft</p><h3>{withdrawing ? "Withdraw a class ruling" : "New or revised class ruling"}</h3></div></div>
      {#key draftVersion}<ClassRulingForm {record} bind:form bind:saving {withdrawing} onRecorded={recorded} onStale={stale} onUnconfirmed={unconfirmed} onCancel={resetDraft} />{/key}

      <div class="section-heading"><div><p class="section-label">Clinical judgement</p><h3>Class rulings on {record.analyteName}</h3></div><span>{record.rulings.length} revisions</span></div>
      <div class="decision-history">
        {#each groups as group (group[0].revisionId)}
          {#each group as ruling (ruling.revisionId)}
            {@const joiners = joinerNotice(record, ruling)}
            <article class="decision-revision" class:decision-revision--current={ruling.supersededBy === null} class:lab-ruling--history={ruling.supersededBy !== null}>
              <div><strong>{label(ruling.verdict)} · {label(ruling.role)} · {label(ruling.direction)}</strong><span>{ruling.supersededBy === null ? "Current" : `Superseded by #${ruling.supersededBy}`} · #{ruling.revisionId} · {signatureStatusLabel(ruling.signatureStatus)}</span></div>
              <small>{coMedicationText(ruling.coMedication, ruling.coMedicationName)}</small>
              {#if ruling.onsetMinDays !== null || ruling.onsetMaxDays !== null}<small><b>Onset</b> {onsetLabel(ruling.onsetMinDays, ruling.onsetMaxDays)}</small>{/if}
              {#if ruling.method}<small><b>Assay method</b> {ruling.method}</small>{/if}
              <footer>{ruling.reviewedBy} · {workingRecordDate(ruling.reviewedAt)} · against {ruling.reviewedAgainst}</footer>
              {#if joiners}
                <p class="class-joiner-notice" role="note">{joiners.text}{joiners.members.length ? ":" : ""}</p>
                {#if joiners.members.length}<ul class="class-member-names">{#each joiners.members as member (member.moietyUuid)}<li>{member.displayName}</li>{/each}</ul>{/if}
              {/if}
              {#if ruling.supersededBy === null}
                <div class="decision-preview-actions">
                  {#if ruling.verdict === "withdrawn"}
                    <button class="secondary-button lab-rule-button" type="button" disabled={saving} onclick={() => revise(ruling)}>Re-assert</button>
                  {:else}
                    {#if extendOffered(joiners)}<button class="secondary-button lab-rule-button" type="button" disabled={saving} onclick={() => revise(ruling)}>Extend to current members</button>{/if}
                    <button class="secondary-button lab-rule-button" type="button" disabled={saving} onclick={() => revise(ruling)}>Revise</button>
                    <button class="secondary-button lab-rule-button" type="button" disabled={saving} onclick={() => withdraw(ruling)}>Withdraw</button>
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
        {#key drugItem.targetKey}<LabEffectReview item={drugItem} {reviewerName} onRecorded={drugRecorded} />{/key}
      {/if}
    {:else if !loading && !loadError}
      <p class="admin-empty">Search for a class and choose it to see its members' label evidence.</p>
    {/if}
  </article>
</section>

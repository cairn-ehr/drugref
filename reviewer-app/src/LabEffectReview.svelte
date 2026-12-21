<script lang="ts">
  /**
   * Lab-effect working panel for one (drug, analyte) pair: the open machine-read readings with
   * their quoted label spans, the rulings with their history and signing, and a ruling form.
   */

  import { errorText } from "./lib/commandError";
  import { onDestroy, onMount } from "svelte";
  import LabEffectRulingForm from "./LabEffectRulingForm.svelte";
  import ReviewSigning from "./ReviewSigning.svelte";
  import { groupEvidence, quoteParts } from "./lib/labEffectEvidence";
  import {
    loadLabEffectRecord,
    onsetLabel,
    rulingFormFromReading,
    rulingFormFromRuling,
    rulingGroups,
    type LabEffectRulingForm as RulingForm,
  } from "./lib/labEffects";
  import { classRulingVerdict, classesRulingOnKey, formAnchorPresent, readingKey, rulingOutcome, type ClosedReading, type RulingOutcome } from "./lib/labEffectOutcome";
  import { signatureStatusLabel, workingRecordDate, wireLabel as label, coMedicationText } from "./lib/presentation";
  import type {
    CreateLabEffectRulingRequest,
    LabEffectEvidence,
    LabEffectReading,
    LabEffectRecord,
    LabEffectRuling,
  } from "./lib/labEffectTypes";
  import type { ReviewRecordQuery, SignedRevisionRecord } from "./lib/types";

  let {
    item,
    reviewerName,
    onRecorded,
  }: {
    /** The pair to show: a queue item, or a class member's `LABEFFECT:` key from the class screen. */
    item: ReviewRecordQuery;
    /** The signed-in reviewer's full name (what the service stores as `reviewed_by`). */
    reviewerName: string;
    onRecorded: (targetKey: string) => void;
  } = $props();
  let record = $state<LabEffectRecord | null>(null);
  let loading = $state(false);
  let errorMessage = $state("");
  let outcome = $state<RulingOutcome | null>(null);
  let warning = $state("");
  let form = $state<RulingForm | null>(null);
  /** Where the open form sits: a reading's `readingKey`, or `ruling:<id>` for a revision or a withdrawal. */
  let formReading = $state("");
  /** The live ruling the open form takes back (db/096); null when it rules or revises. */
  let withdrawing = $state.raw<LabEffectRuling | null>(null);
  /** The record as it was when the form opened: a reload must not re-target the open form. */
  let formRecord = $state.raw<LabEffectRecord | null>(null);
  let mounted = true;

  let grouped = $derived(record ? groupEvidence(record) : null);
  let groups = $derived(record ? rulingGroups(record) : []);

  onMount((): void => void refresh());
  onDestroy((): void => {
    mounted = false;
  });

  /** Load the pair's readings, evidence and rulings from the service; false when the load failed. */
  async function refresh(): Promise<boolean> {
    loading = true;
    errorMessage = "";
    try {
      const loaded = await loadLabEffectRecord(item.targetKey);
      if (mounted) show(loaded);
      return true;
    } catch (error) {
      if (mounted) errorMessage = errorText(error);
      return false;
    } finally {
      if (mounted) loading = false;
    }
  }

  /**
   * Show a freshly loaded record. If a form is open and the reading or ruling it sits under is
   * gone from the new record, close it and say so: otherwise it is hidden with its draft kept (#315).
   */
  function show(loaded: LabEffectRecord): void {
    record = loaded;
    if (form === null || formAnchorPresent(loaded, formReading)) return;
    closeForm();
    warning =
      "The ruling form was closed and nothing was saved: after the reload, the reading or ruling it was opened on is no longer current (another ruling may have answered or replaced it). Check the readings and rulings below before ruling again.";
  }

  /** Open the one ruling form under a reading, prefilled from it, on a frozen copy of the record. */
  function ruleOn(reading: LabEffectReading): void {
    form = rulingFormFromReading(reading);
    formReading = readingKey(reading);
    withdrawing = null;
    formRecord = $state.snapshot(record);
    outcome = null;
    warning = "";
  }

  /** Open the form under a live ruling, prefilled from it, to revise it (its reading may be closed). */
  function revise(ruling: LabEffectRuling): void {
    form = rulingFormFromRuling(ruling);
    formReading = `ruling:${ruling.revisionId}`;
    withdrawing = null;
    formRecord = $state.snapshot(record);
    outcome = null;
    warning = "";
  }

  /** Open the form under a live ruling in withdraw mode: it takes the ruling back, stating nothing. */
  function withdraw(ruling: LabEffectRuling): void {
    revise(ruling);
    withdrawing = $state.snapshot(ruling);
  }

  /** Close the ruling form without recording anything. */
  function closeForm(): void {
    form = null;
    formReading = "";
    formRecord = null;
    withdrawing = null;
  }

  /** Show the database's view after a ruling, say what it closed, and let the queue refresh. */
  function recorded(updated: LabEffectRecord, request: CreateLabEffectRulingRequest): void {
    if (!mounted) return;
    if (record) outcome = rulingOutcome(record, updated, request);
    record = updated;
    closeForm();
    warning = "";
    onRecorded(item.targetKey);
  }

  /** Close the form, reload the record, and say why (`lead`) and how the reload went. */
  function reloadSaying(lead: string): void {
    closeForm();
    outcome = null;
    void refresh().then((reloaded): void => {
      if (!mounted) return;
      const next = reloaded
        ? "The record has been reloaded; check the current rulings, then open the form again."
        : "Reloading the record failed too; use Reload record before opening the form again.";
      warning = `${lead} ${next}`;
    });
  }

  /** Another revision landed on this key first: reload, close the form, and say so. */
  function stale(message: string): void {
    reloadSaying(`Nothing was saved: another ruling was recorded on this direction, role and co-medication after the form was loaded (${message}).`);
  }

  /**
   * The write's reply was lost, so nobody knows whether it was recorded (or, with `recorded`, it was
   * but could not be read back, #397): reload to show what the service holds.
   */
  function unconfirmed(message: string, recorded = false): void {
    if (recorded) {
      reloadSaying("The ruling was recorded, but the review service could not read the record back.");
      // It is live, so the queue (and a class screen above) must learn of it as on a success.
      onRecorded(item.targetKey);
      return;
    }
    reloadSaying(`The review service's reply was lost (${message}), so the ruling may or may not have been recorded. If it is in the list of rulings, it is in force.`);
  }

  /** Replace the record after a verified signature; a reply of another kind cannot be shown, so reload. */
  function signed(updated: SignedRevisionRecord): void {
    if ("openReadings" in updated) show(updated);
    else void refresh();
  }
</script>

{#snippet reopenedList(readings: ClosedReading[])}
  <ul>{#each readings as reopened (readingKey(reopened.reading))}<li>{label(reopened.reading.direction)} · {label(reopened.reading.roleRead)} · {coMedicationText(reopened.reading.coMedication, reopened.reading.coMedicationName)}{#if reopened.partly} (for {reopened.closedDirections.join(" and ")}){/if}</li>{/each}</ul>
{/snippet}

{#snippet quote(evidence: LabEffectEvidence, showReading: boolean)}
  {@const parts = quoteParts(evidence)}
  <blockquote class="lab-quote" class:lab-quote--muted={evidence.roleRead === "not_an_effect"}>
    {#if parts}{parts.before}<mark>{parts.span}</mark>{parts.after}{:else}{evidence.quoteText ?? "The label text for this occurrence is not stored."}{/if}
    {#if !parts && evidence.quoteText !== null}<small class="lab-quote-warning">The matched words could not be located in this quote.</small>{/if}
    <footer>{label(evidence.section)} · label {evidence.setId} v{evidence.version} · {#if showReading}read as {label(evidence.roleRead)}, {label(evidence.direction)} · {/if}{evidence.roleRule ?? "no role rule fired"}</footer>
  </blockquote>
{/snippet}

<div class="section-heading"><div><p class="section-label">Label lab effect</p><h3>Machine-read readings</h3></div><span>{record?.openReadings.length ?? 0} open</span></div>
<p class="counter-sign-notice" role="note"><strong>Machine-read label statements, not confirmed. No reading is not the same as no effect.</strong></p>
{#if loading}<p class="record-status">Loading lab-effect record…</p>{/if}
{#if errorMessage}<div class="record-error" role="alert"><span>{errorMessage}</span><button type="button" onclick={() => void refresh()}>Reload record</button></div>{/if}
{#if outcome}
  <div class="form-success" role="status">
    {#if outcome.unchangedRevisionId !== null}
      <p>No change: identical to revision #{outcome.unchangedRevisionId}. Nothing was written.</p>
    {:else if outcome.withdrawn}
      <p>Withdrawal recorded: this drug has no ruling of its own on that direction, role and co-medication.{outcome.reopened.length === 0 ? " No reading has reopened." : " Readings open again since this panel last loaded:"}</p>
      {#if outcome.reopened.length}{@render reopenedList(outcome.reopened)}{/if}
      {#if outcome.statedByClasses.length}<p><strong>The effect is still stated for this drug: the class ruling on {outcome.statedByClasses.join(", ")} holds on the same direction, role and co-medication and reaches it (see "From a class ruling" below).</strong></p>{/if}
    {:else}
      <p>Ruling recorded.{outcome.closed.length === 0 ? " No reading the panel listed has closed." : " Readings closed since this panel last loaded:"}</p>
      {#if outcome.closed.length}
        <ul>{#each outcome.closed as closed (readingKey(closed.reading))}<li>{label(closed.reading.direction)} · {label(closed.reading.roleRead)} · {coMedicationText(closed.reading.coMedication, closed.reading.coMedicationName)}{#if closed.partly} (for {closed.closedDirections.join(" and ")} only){/if}</li>{/each}</ul>
      {/if}
      {#if outcome.reopened.length}<p>Readings open again since this panel last loaded:</p>{@render reopenedList(outcome.reopened)}{/if}
    {/if}
    <!-- #315: the lists are a before/after comparison of two database reads, so they must not credit this ruling alone. -->
    {#if outcome.closed.length || outcome.reopened.length}<p>These lists compare the panel as it was last loaded with the database now, so they can include the effect of a colleague's ruling recorded in between.</p>{/if}
    <p>{outcome.stillOpen ? "This pair is still open: the readings below are what the database lists as unanswered." : "No open readings remain for this pair; it has left the review queue."}</p>
  </div>
{/if}
{#if warning}<p class="signature-status-warning" role="alert">{warning}</p>{/if}

{#if record && grouped}
  {#if record.evidenceTruncated}<p class="record-status">Showing the first {record.evidence.length} label occurrences; the rest are not listed here.</p>{/if}
  <div class="decision-history">
    {#each record.openReadings as reading, index (readingKey(reading))}
      <article class="decision-revision lab-reading">
        <div><strong>{label(reading.roleRead)} · {label(reading.direction)}</strong><span>{reading.labelCount} {reading.labelCount === 1 ? "label" : "labels"} · strongest in {label(reading.strongestSection)}</span></div>
        <small>{coMedicationText(reading.coMedication, reading.coMedicationName)} · open for {reading.openDirections.join(" and ")}</small>
        {#each grouped.byReading[index] as evidence, position (position)}{@render quote(evidence, false)}{/each}
        {#if grouped.byReading[index].length === 0}
          <small>{record.evidenceTruncated ? "Occurrences not shown (list truncated)." : "No quoted occurrence was returned for this reading."}</small>
        {/if}
        {#if form && formRecord && formReading === readingKey(reading)}
          <LabEffectRulingForm record={formRecord} {reviewerName} bind:form onRecorded={recorded} onStale={stale} onUnconfirmed={unconfirmed} onCancel={closeForm} />
        {:else}
          <button class="secondary-button lab-rule-button" type="button" onclick={() => ruleOn(reading)}>Rule on this reading</button>
        {/if}
      </article>
    {:else}
      <p class="record-empty">No open label readings remain for this pair. That does not mean {record.subjectName} has no effect on {record.analyteName}; the rulings below record what reviewers found.</p>
    {/each}
  </div>

  <div class="section-heading"><div><p class="section-label">Clinical judgement</p><h3>Rulings</h3></div><span>{record.rulings.length} revisions</span></div>
  <div class="decision-history">
    {#each groups as group (group[0].revisionId)}
      {#each group as ruling (ruling.revisionId)}
        <article class="decision-revision" class:decision-revision--current={ruling.supersededBy === null} class:lab-ruling--history={ruling.supersededBy !== null}>
          <div><strong>{label(ruling.verdict)} · {label(ruling.role)} · {label(ruling.direction)}</strong><span>{ruling.supersededBy === null ? "Current" : `Superseded by #${ruling.supersededBy}`} · #{ruling.revisionId} · {signatureStatusLabel(ruling.signatureStatus)}</span></div>
          <small>{coMedicationText(ruling.coMedication, ruling.coMedicationName)}</small>
          {#if ruling.onsetMinDays !== null || ruling.onsetMaxDays !== null}<small><b>Onset</b> {onsetLabel(ruling.onsetMinDays, ruling.onsetMaxDays)}</small>{/if}
          {#if ruling.method}<small><b>Assay method</b> {ruling.method}</small>{/if}
          {#if ruling.verdict === "withdrawn" && ruling.supersededBy === null}{@const classes = classesRulingOnKey(record, ruling)}<small>Taken back: this drug has no ruling of its own on this direction, role and co-medication. This is not "no effect". {#if classes.length}The class ruling on {classes.join(", ")} states the effect for it (see "From a class ruling" below).{/if}</small>{/if}
          <footer>{ruling.reviewedBy} · {workingRecordDate(ruling.reviewedAt)} · against {ruling.reviewedAgainst}</footer>
          {#if ruling.supersededBy === null}
            {#if form && formRecord && formReading === `ruling:${ruling.revisionId}`}
              <LabEffectRulingForm record={formRecord} {reviewerName} bind:form {withdrawing} onRecorded={recorded} onStale={stale} onUnconfirmed={unconfirmed} onCancel={closeForm} />
            {:else}
              <div class="decision-preview-actions">
                <button class="secondary-button lab-rule-button" type="button" onclick={() => revise(ruling)}>{ruling.verdict === "withdrawn" ? "Rule on this again" : "Revise this ruling"}</button>
                <!-- db/096: a ruling filed under the wrong role or direction is withdrawn here, then ruled on the right key. -->
                {#if ruling.verdict !== "withdrawn"}<button class="secondary-button lab-rule-button" type="button" onclick={() => withdraw(ruling)}>Withdraw this ruling</button>{/if}
              </div>
            {/if}
          {/if}
        </article>
        {#if ruling.supersededBy === null}<ReviewSigning {item} revision={ruling} onSigned={signed} />{/if}
      {/each}
    {:else}
      <p class="record-empty">No ruling has been recorded for this pair yet; every reading above is unconfirmed.</p>
    {/each}
  </div>

  {#if record.classRulings === null}
    <!-- #322 (owner ruling): a service older than class rulings (#311) does not report them. Say so here, because
         showing nothing would read as "no class ruling reaches this drug". `counter-sign-notice` is the amber notice
         style; the name comes from its first use. -->
    <p class="counter-sign-notice" role="status"><strong>Class rulings unavailable.</strong> This service is older than the app and does not report them, so a class ruling may already state this effect for this drug. Ask for the service to be updated.</p>
  {:else if record.classRulings.length}
    <!-- #311: class rulings reach this drug read-only; they are ruled on (and withdrawn) on the Class rulings screen.
         #321: a class "does not hold" that covers the drug is listed too, so each row starts with its verdict. -->
    <div class="section-heading"><div><p class="section-label">Class rulings</p><h3>From a class ruling</h3></div><span>{record.classRulings.length}</span></div>
    <div class="decision-history">
      {#each record.classRulings as ruling (ruling.revisionId)}
        <article class="decision-revision">
          <div><strong>{label(classRulingVerdict(ruling))} · {label(ruling.role)} · {label(ruling.direction)}</strong><span>{ruling.carvedOut ? "Carved out" : "Reaches this drug"} · #{ruling.revisionId}</span></div>
          <small><b>Class</b> {ruling.className} ({ruling.classSource})</small>
          <small>{coMedicationText(ruling.coMedication, ruling.coMedicationName)}</small>
          {#if ruling.carvedOut}<small>Carved out: this drug's own "does not hold" on the same direction, role and co-medication keeps the class ruling off it.</small>{/if}
        </article>
      {/each}
    </div>
  {/if}

  {#if grouped.other.length}
    <div class="section-heading"><div><p class="section-label">Other label occurrences</p><h3>Already answered, or read as not an effect</h3></div><span>{grouped.other.length}</span></div>
    <div class="lab-other-evidence">{#each grouped.other as evidence, position (position)}{@render quote(evidence, true)}{/each}</div>
  {/if}
{/if}

<script lang="ts">
  /**
   * Lab-effect working panel for one (drug, analyte) pair: the open machine-read readings with
   * their quoted label spans, the rulings with their history and signing, and a ruling form.
   */

  import { onDestroy, onMount } from "svelte";
  import LabEffectRulingForm from "./LabEffectRulingForm.svelte";
  import ReviewSigning from "./ReviewSigning.svelte";
  import {
    coMedicationKey,
    groupEvidence,
    loadLabEffectRecord,
    onsetLabel,
    quoteParts,
    rulingFormFromReading,
    rulingGroups,
    type LabEffectRulingForm as RulingForm,
  } from "./lib/labEffects";
  import { signatureStatusLabel, workingRecordDate } from "./lib/presentation";
  import type {
    CoMedication,
    LabEffectEvidence,
    LabEffectReading,
    LabEffectRecord,
  } from "./lib/labEffectTypes";
  import type { ReviewQueueItem, SignedRevisionRecord } from "./lib/types";

  let { item, onRecorded }: { item: ReviewQueueItem; onRecorded: (targetKey: string) => void } =
    $props();
  let record = $state<LabEffectRecord | null>(null);
  let loading = $state(false);
  let errorMessage = $state("");
  let notice = $state("");
  let warning = $state("");
  let form = $state<RulingForm | null>(null);
  let formReading = $state("");
  let mounted = true;

  let grouped = $derived(record ? groupEvidence(record) : null);
  let groups = $derived(record ? rulingGroups(record) : []);

  onMount((): void => void refresh());
  onDestroy((): void => {
    mounted = false;
  });

  /** Load the pair's readings, evidence and rulings from the service. */
  async function refresh(): Promise<void> {
    loading = true;
    errorMessage = "";
    try {
      const loaded = await loadLabEffectRecord(item.targetKey);
      if (mounted) record = loaded;
    } catch (error) {
      if (mounted) errorMessage = String(error);
    } finally {
      if (mounted) loading = false;
    }
  }

  /** Identify a reading by what it claims, so the open form follows it, not a list position. */
  function readingKey(reading: LabEffectReading): string {
    return `${reading.direction}|${reading.roleRead}|${coMedicationKey(reading.coMedication)}`;
  }

  /** Open the one ruling form under a reading, prefilled from it. */
  function ruleOn(reading: LabEffectReading): void {
    form = rulingFormFromReading(reading);
    formReading = readingKey(reading);
    notice = "";
    warning = "";
  }

  /** Close the ruling form without recording anything. */
  function closeForm(): void {
    form = null;
    formReading = "";
  }

  /** Show the database's view after a ruling and let the queue refresh. */
  function recorded(updated: LabEffectRecord): void {
    if (!mounted) return;
    record = updated;
    closeForm();
    warning = "";
    notice = "Ruling recorded. The open readings below are what the database now lists as unanswered.";
    onRecorded(item.targetKey);
  }

  /** Another revision landed on this key first: reload, close the form, and say so. */
  function stale(message: string): void {
    closeForm();
    notice = "";
    void refresh().then((): void => {
      if (mounted) warning = `Nothing was saved: another ruling was recorded on this direction, role and co-medication after the form was loaded. The record has been reloaded; check the current rulings, then open the form again. (${message})`;
    });
  }

  /** Replace the record after a verified signature. */
  function signed(updated: SignedRevisionRecord): void {
    if ("rulings" in updated) record = updated;
  }

  /** Render a wire spelling as words. */
  function label(value: string): string {
    return value === "not_read" ? "role not read" : value.replaceAll("_", " ");
  }

  /** Say what the co-medication condition is, in words. */
  function coMedicationText(coMedication: CoMedication, name: string | null): string {
    return coMedication.kind === "none" ? "drug alone" : `with ${name ?? coMedication.uuid} (${coMedication.kind})`;
  }
</script>

{#snippet quote(evidence: LabEffectEvidence, showReading: boolean)}
  {@const parts = quoteParts(evidence)}
  <blockquote class="lab-quote" class:lab-quote--muted={evidence.roleRead === "not_an_effect"}>
    {#if parts}{parts.before}<mark>{parts.span}</mark>{parts.after}{:else}{evidence.quoteText ?? "The label text for this occurrence is not stored."}{/if}
    <footer>{label(evidence.section)} · label {evidence.setId} v{evidence.version} · {#if showReading}read as {label(evidence.roleRead)}, {label(evidence.direction)} · {/if}{evidence.roleRule ?? "no role rule fired"}</footer>
  </blockquote>
{/snippet}

<div class="section-heading"><div><p class="section-label">Label lab effect</p><h3>Machine-read readings</h3></div><span>{record?.openReadings.length ?? 0} open</span></div>
<p class="counter-sign-notice" role="note"><strong>Machine-read label statements, not confirmed. No reading is not the same as no effect.</strong></p>
{#if loading}<p class="record-status">Loading lab-effect record…</p>{/if}
{#if errorMessage}<div class="record-error" role="alert"><span>{errorMessage}</span><button type="button" onclick={() => void refresh()}>Reload record</button></div>{/if}
{#if notice}<p class="form-success" role="status">{notice}</p>{/if}
{#if warning}<p class="signature-status-warning" role="alert">{warning}</p>{/if}

{#if record && grouped}
  {#if record.evidenceTruncated}<p class="record-status">Showing the first {record.evidence.length} label occurrences; the rest are not listed here.</p>{/if}
  <div class="decision-history">
    {#each record.openReadings as reading, index (readingKey(reading))}
      <article class="decision-revision lab-reading">
        <div><strong>{label(reading.roleRead)} · {label(reading.direction)}</strong><span>{reading.labelCount} {reading.labelCount === 1 ? "label" : "labels"} · strongest section rank {reading.sectionRank}</span></div>
        <small>{coMedicationText(reading.coMedication, reading.coMedicationName)} · open for {reading.openDirections.join(" and ")}</small>
        {#each grouped.byReading[index] as evidence, position (position)}{@render quote(evidence, false)}{/each}
        {#if grouped.byReading[index].length === 0}
          <small>{record.evidenceTruncated ? "Occurrences not shown (list truncated)." : "No quoted occurrence was returned for this reading."}</small>
        {/if}
        {#if form && formReading === readingKey(reading)}
          <LabEffectRulingForm {record} bind:form onRecorded={recorded} onStale={stale} onCancel={closeForm} />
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
          <footer>{ruling.reviewedBy} · {workingRecordDate(ruling.reviewedAt)} · against {ruling.reviewedAgainst}</footer>
        </article>
        {#if ruling.supersededBy === null}<ReviewSigning {item} revision={ruling} onSigned={signed} />{/if}
      {/each}
    {:else}
      <p class="record-empty">No ruling has been recorded for this pair yet; every reading above is unconfirmed.</p>
    {/each}
  </div>

  {#if grouped.other.length}
    <div class="section-heading"><div><p class="section-label">Other label occurrences</p><h3>Already answered or not an effect</h3></div><span>{grouped.other.length}</span></div>
    <div class="lab-other-evidence">{#each grouped.other as evidence, position (position)}{@render quote(evidence, true)}{/each}</div>
  {/if}
{/if}

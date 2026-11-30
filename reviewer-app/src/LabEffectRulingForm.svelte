<script lang="ts">
  /**
   * One lab-effect ruling form: edit every field, preview the exact row, then record it.
   * `record` is the snapshot taken when the form opened (frozen by the panel), so a reload
   * of the panel never changes which revision this form claims to supersede.
   */

  import {
    LAB_EFFECT_DIRECTIONS,
    LAB_EFFECT_ROLES,
    LAB_EFFECT_VERDICTS,
    coMedicationChoices,
    coMedicationKey,
    createLabEffectRuling,
    formToRequest,
    liveRevisionFor,
    onsetLabel,
    onsetProblem,
    repeatsLiveRuling,
    type LabEffectRulingForm,
  } from "./lib/labEffects";
  import type { CreateLabEffectRulingRequest, LabEffectRecord } from "./lib/labEffectTypes";

  /** Words the service's 409 uses when another revision landed on this natural key first. */
  const STALE_FORM_MESSAGE = "changed since this form was loaded";

  let {
    record,
    reviewerName,
    form = $bindable(),
    onRecorded,
    onStale,
    onCancel,
  }: {
    /** The record as it was when the form opened; never the live, reloadable one. */
    record: LabEffectRecord;
    /** The signed-in reviewer's full name, which the service stores as `reviewed_by`. */
    reviewerName: string;
    form: LabEffectRulingForm;
    onRecorded: (record: LabEffectRecord, request: CreateLabEffectRulingRequest) => void;
    onStale: (message: string) => void;
    onCancel: () => void;
  } = $props();
  let previewing = $state(false);
  let saving = $state(false);
  let errorMessage = $state("");

  let choices = $derived(coMedicationChoices(record));
  let expectedRevisionId = $derived(
    form.role === null
      ? null
      : liveRevisionFor(record, {
          direction: form.direction,
          role: form.role,
          coMedication: form.coMedication,
        }),
  );
  let request = $derived(formToRequest(form, record.targetKey, expectedRevisionId));
  let onsetHint = $derived(onsetProblem(form));
  let repeatsLive = $derived(
    request !== null &&
      repeatsLiveRuling(
        request,
        record.rulings.find((ruling): boolean => ruling.revisionId === expectedRevisionId),
        reviewerName,
        record.nextReviewedAgainst,
      ),
  );
  let coMedicationLabel = $derived(
    choices.find((choice): boolean => coMedicationKey(choice.value) === coMedicationKey(form.coMedication))
      ?.label ?? coMedicationKey(form.coMedication),
  );

  /** Apply the co-medication chosen in the select (its value is the choice's key). */
  function pickCoMedication(key: string): void {
    const choice = choices.find((item): boolean => coMedicationKey(item.value) === key);
    if (choice) form.coMedication = choice.value;
  }

  /** Move a complete draft into the preview step; the fields lock until "Keep editing". */
  function preview(event: SubmitEvent): void {
    event.preventDefault();
    if (request) previewing = true;
    errorMessage = "";
  }

  /** Record the previewed ruling; a stale form goes back to the panel to reload. */
  async function submit(): Promise<void> {
    if (!request) return;
    saving = true;
    errorMessage = "";
    try {
      const updated = await createLabEffectRuling(request);
      previewing = false;
      onRecorded(updated, request);
    } catch (error) {
      const message = String(error);
      previewing = false;
      if (message.includes(STALE_FORM_MESSAGE)) onStale(message);
      else errorMessage = message;
    } finally {
      saving = false;
    }
  }

  /** Render a wire spelling as words. */
  function label(value: string): string {
    return value.replaceAll("_", " ");
  }
</script>

<form class="decision-grid lab-ruling-form" onsubmit={preview}>
  <p class="wide lab-form-note">Ruling on {record.subjectName} and {record.analyteName}. Every field stays editable: the machine's direction or role may be the error.</p>
  <label><span>Direction</span><select bind:value={form.direction} disabled={previewing || saving}>{#each LAB_EFFECT_DIRECTIONS as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <label><span>Role</span><select bind:value={form.role} required disabled={previewing || saving}><option value={null} disabled>Choose a role</option>{#each LAB_EFFECT_ROLES as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <label class="wide"><span>Co-medication</span><select value={coMedicationKey(form.coMedication)} onchange={(event) => pickCoMedication(event.currentTarget.value)} disabled={previewing || saving}>{#each choices as choice (coMedicationKey(choice.value))}<option value={coMedicationKey(choice.value)}>{choice.label}</option>{/each}</select></label>
  <label><span>Verdict</span><select bind:value={form.verdict} required disabled={previewing || saving}><option value={null} disabled>Choose a verdict</option>{#each LAB_EFFECT_VERDICTS as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <span></span>
  <label><span>Earliest onset (days, optional)</span><input type="number" min="0" step="1" bind:value={form.onsetMinDays} disabled={previewing || saving} /></label>
  <label><span>Latest onset (days, optional)</span><input type="number" min="0" step="1" bind:value={form.onsetMaxDays} disabled={previewing || saving} /></label>
  {#if form.role === "interferes"}
    <label class="wide"><span>Assay method affected (optional)</span><input bind:value={form.method} placeholder="e.g. immunoassay" disabled={previewing || saving} /></label>
  {/if}
  {#if errorMessage}<p class="wide form-error" role="alert">{errorMessage}</p>{/if}
  <div class="wide decision-preview-actions">
    {#if onsetHint}<span class="lab-form-note" role="alert">{onsetHint}</span>{:else if !request}<span class="lab-form-note">Choose a role and a verdict to preview.</span>{/if}
    <button class="secondary-button" type="button" disabled={saving} onclick={onCancel}>Cancel</button>
    <button class="secondary-button" type="submit" disabled={!request || previewing || saving}>Preview ruling</button>
  </div>
</form>

{#if previewing && request}
  <article class="decision-preview" aria-live="polite">
    <div><p class="section-label">Immutable ruling preview</p><strong>{label(request.verdict)}</strong><span>{label(request.role)} · {label(request.direction)} · {coMedicationLabel}</span></div>
    <small><b>Drug</b> {record.subjectName}</small>
    <small><b>Analyte</b> {record.analyteName} ({record.analyteCode})</small>
    <small><b>Onset</b> {onsetLabel(request.onsetMinDays, request.onsetMaxDays)}</small>
    {#if request.method}<small><b>Assay method</b> {request.method}</small>{/if}
    <small><b>Reviewed against</b> {record.nextReviewedAgainst ?? "the live ruling's release (this pair has no label readings left)"}</small>
    <small><b>Question</b> {record.questionUuid}</small>
    <p>{expectedRevisionId === null ? "This is the first ruling on this direction, role and co-medication." : repeatsLive ? `This is identical to revision #${expectedRevisionId}, so recording it writes nothing new.` : `This will supersede revision #${expectedRevisionId} on the same direction, role and co-medication.`} The database decides which readings it answers; after you submit, the panel shows what is still open.</p>
    <p><strong class="lab-preview-line">This ruling is read by consumers as soon as you submit it; signing comes after.</strong></p>
    <div class="decision-preview-actions"><button class="secondary-button" type="button" disabled={saving} onclick={() => (previewing = false)}>Keep editing</button><button class="primary-button primary-button--compact" type="button" disabled={saving} onclick={() => void submit()}>{saving ? "Recording…" : "Record ruling"}</button></div>
  </article>
{/if}

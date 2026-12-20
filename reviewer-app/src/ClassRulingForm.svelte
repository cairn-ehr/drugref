<script lang="ts">
  /**
   * One class lab-effect ruling form (#294): draft a `holds` ruling (or take a live one back),
   * preview the exact row with EVERY member it reaches, then record it. A class ruling is read
   * by consumers for every member the moment it is recorded, so the preview lists them all and,
   * for a large class, asks for the member count to be typed before Submit enables.
   */

  import { REVIEWED_AGAINST_CAVEAT, reviewedAgainstText, wireLabel as label } from "./lib/presentation";
  import {
    LAB_EFFECT_DIRECTIONS,
    LAB_EFFECT_ROLES,
    coMedicationKey,
    liveRevisionFor,
    onsetLabel,
    onsetProblem,
    type LabEffectRulingForm,
  } from "./lib/labEffects";
  import {
    COUNT_CONFIRMATION_THRESHOLD,
    carvedOut,
    classCoMedicationChoices,
    classRulingRequest,
    classWithdrawRequest,
    countConfirmed,
    createClassRuling,
    needsCountConfirmation,
  } from "./lib/classLabEffects";
  import type { ClassLabEffectRecord, CreateClassLabEffectRulingRequest } from "./lib/classLabEffectTypes";
  import type { LabEffectRuling } from "./lib/labEffectTypes";
  // A stale form (the key's live revision or the class's membership moved meanwhile) and an
  // unconfirmed write (request or reply lost: the ruling may already be live for every member)
  // come as the service's `code` and the shell's `unconfirmed` flag on CommandError, not as
  // wording to match (#320).
  import { errorText, isStaleForm, isUnconfirmed } from "./lib/commandError";

  /** Copy fixed by the design spec (§5.3), shown verbatim in the preview. */
  const HOLDS_COPY = "This ruling is read by consumers as soon as you submit it, for every member listed; signing comes after.";
  const WITHDRAW_COPY = "Every member loses this class-confirmed effect; members' own rulings and label readings are unchanged; nothing is marked 'no effect'.";
  /** Why a class has no release to review against. */
  const NO_READINGS = "no member has a label reading on this analyte";

  let {
    record,
    form = $bindable(),
    withdrawing,
    saving = $bindable(false),
    onRecorded,
    onStale,
    onUnconfirmed,
    onCancel,
  }: {
    /** The class record the screen shows; its members and digest are what the preview names and sends. */
    record: ClassLabEffectRecord;
    form: LabEffectRulingForm;
    /** The live class ruling being taken back (`holds`, or a CLI-written `does_not_hold`), or null when drafting a `holds`. */
    withdrawing: LabEffectRuling | null;
    /** True while a write is in flight; the screen disables what would replace the draft and holds drug-panel reloads until the reply. */
    saving?: boolean;
    onRecorded: (record: ClassLabEffectRecord, request: CreateClassLabEffectRulingRequest) => void;
    onStale: (message: string) => void;
    /** The write's outcome is unknown (its reply was lost): the screen reloads to show the truth. */
    onUnconfirmed: (message: string) => void;
    onCancel: () => void;
  } = $props();
  let previewing = $state(false);
  let errorMessage = $state("");
  let typedCount = $state("");

  let choices = $derived(classCoMedicationChoices(record));
  let expectedRevisionId = $derived(
    form.role === null
      ? null
      : liveRevisionFor(record, { direction: form.direction, role: form.role, coMedication: form.coMedication }),
  );
  let request = $derived(
    withdrawing ? classWithdrawRequest(withdrawing, record) : classRulingRequest(form, record, "holds", expectedRevisionId),
  );
  let onsetHint = $derived(withdrawing ? null : onsetProblem(form));
  /** The release the ruling will cite; null when it is a first ruling and no member has a reading, which the service refuses. */
  let reviewedAgainst = $derived(reviewedAgainstText(record.nextReviewedAgainst, expectedRevisionId, NO_READINGS));
  let needsCount = $derived(needsCountConfirmation(record.memberCount));
  let canSubmit = $derived(
    !saving && reviewedAgainst !== null && (!needsCount || countConfirmed(record.memberCount, typedCount)),
  );
  let coMedicationLabel = $derived(
    choices.find((choice): boolean => coMedicationKey(choice.value) === coMedicationKey(form.coMedication))?.label ??
      coMedicationKey(form.coMedication),
  );
  let locked = $derived(previewing || saving || withdrawing !== null);

  /** Apply the co-medication chosen in the select (its value is the choice's key). */
  function pickCoMedication(key: string): void {
    const choice = choices.find((item): boolean => coMedicationKey(item.value) === key);
    if (choice) form.coMedication = choice.value;
  }

  /** Move a complete draft into the preview step; the fields lock until "Keep editing". */
  function preview(event: SubmitEvent): void {
    event.preventDefault();
    if (request) previewing = true;
    typedCount = "";
    errorMessage = "";
  }

  /** Record the previewed ruling; a stale form or membership, or a lost reply, goes back to the screen to reload. */
  async function submit(): Promise<void> {
    if (!request || !canSubmit) return;
    // `request` is derived from the live record, which may reload while the write is in flight.
    const sent = request;
    saving = true;
    errorMessage = "";
    try {
      const updated = await createClassRuling(sent);
      previewing = false;
      onRecorded(updated, sent);
    } catch (error) {
      const message = errorText(error);
      previewing = false;
      if (isStaleForm(error)) onStale(message);
      else if (isUnconfirmed(error)) onUnconfirmed(message);
      else errorMessage = message;
    } finally {
      saving = false;
    }
  }
</script>

<form class="decision-grid lab-ruling-form" onsubmit={preview}>
  <p class="wide lab-form-note">{withdrawing ? `Withdrawing revision #${withdrawing.revisionId}` : "Class ruling"} on {record.className} and {record.analyteName}. A class ruling can only say the effect holds; to disagree for one drug, rule on that drug.</p>
  <label><span>Direction</span><select bind:value={form.direction} disabled={locked}>{#each LAB_EFFECT_DIRECTIONS as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <label><span>Role</span><select bind:value={form.role} required disabled={locked}><option value={null} disabled>Choose a role</option>{#each LAB_EFFECT_ROLES as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <label class="wide"><span>Co-medication</span><select value={coMedicationKey(form.coMedication)} onchange={(event) => pickCoMedication(event.currentTarget.value)} disabled={locked}>{#each choices as choice (coMedicationKey(choice.value))}<option value={coMedicationKey(choice.value)}>{choice.label}</option>{/each}</select></label>
  {#if !withdrawing}
    <label><span>Earliest onset (days, optional)</span><input type="number" min="0" step="1" bind:value={form.onsetMinDays} disabled={locked} /></label>
    <label><span>Latest onset (days, optional)</span><input type="number" min="0" step="1" bind:value={form.onsetMaxDays} disabled={locked} /></label>
    {#if form.role === "interferes"}
      <label class="wide"><span>Assay method affected (optional)</span><input bind:value={form.method} placeholder="e.g. immunoassay" disabled={locked} /></label>
    {/if}
  {/if}
  {#if errorMessage}<p class="wide form-error" role="alert">{errorMessage}</p>{/if}
  <div class="wide decision-preview-actions">
    {#if onsetHint}<span class="lab-form-note" role="alert">{onsetHint}</span>{:else if !request}<span class="lab-form-note">Choose a role to preview.</span>{/if}
    <button class="secondary-button" type="button" disabled={saving} onclick={onCancel}>Cancel</button>
    <button class="secondary-button" type="submit" disabled={!request || previewing || saving}>{withdrawing ? "Preview withdrawal" : "Preview ruling"}</button>
  </div>
</form>

{#if previewing && request}
  {@const key = { direction: request.direction, role: request.role, coMedication: request.coMedication }}
  <article class="decision-preview" aria-live="polite">
    <div><p class="section-label">Immutable class ruling preview</p><strong>{label(request.verdict)}</strong><span>{label(request.role)} · {label(request.direction)} · {coMedicationLabel}</span></div>
    <small><b>Class</b> {record.className} ({record.classSource}{record.conceptType ? ` ${record.conceptType}` : ""})</small>
    <small><b>Analyte</b> {record.analyteName} ({record.analyteCode})</small>
    {#if !withdrawing}
      <small><b>Onset</b> {onsetLabel(request.onsetMinDays, request.onsetMaxDays)}</small>
      {#if request.method}<small><b>Assay method</b> {request.method}</small>{/if}
      <small><b>Reviewed against</b> {reviewedAgainst ?? `nothing: ${NO_READINGS}, so a first class ruling on this direction, role and co-medication cannot be recorded`}{#if reviewedAgainst !== null} {REVIEWED_AGAINST_CAVEAT}{/if}</small>
    {/if}
    <p>{withdrawing ? `This takes back revision #${withdrawing.revisionId}.` : expectedRevisionId === null ? "This is the first class ruling on this direction, role and co-medication." : `This will supersede revision #${expectedRevisionId} on the same direction, role and co-medication.`}</p>
    <p><strong class="lab-preview-line">{withdrawing ? WITHDRAW_COPY : HOLDS_COPY}</strong></p>
    <small><b>Members</b> {record.memberCount}</small>
    <ul class="class-member-names">
      {#each record.members as member (member.moietyUuid)}<li>{member.displayName}{#if carvedOut(member, key)} — <b>carved out</b> (its own "does not hold" on this key){/if}</li>{/each}
    </ul>
    {#if needsCount}
      <div class="decision-grid"><label class="wide"><span>This class has more than {COUNT_CONFIRMATION_THRESHOLD} members. Type the member count ({record.memberCount}) to enable "{withdrawing ? "Record withdrawal" : "Record class ruling"}".</span><input inputmode="numeric" bind:value={typedCount} disabled={saving} /></label></div>
    {/if}
    <div class="decision-preview-actions"><button class="secondary-button" type="button" disabled={saving} onclick={() => (previewing = false)}>Keep editing</button><button class="primary-button primary-button--compact" type="button" disabled={!canSubmit} onclick={() => void submit()}>{saving ? "Recording…" : withdrawing ? "Record withdrawal" : "Record class ruling"}</button></div>
  </article>
{/if}

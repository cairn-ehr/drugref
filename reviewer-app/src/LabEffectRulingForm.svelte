<script lang="ts">
  /**
   * One lab-effect ruling form: edit every field, preview the exact row, then record it.
   * In withdraw mode (`withdrawing`) the fields are locked and only show the ruling taken back.
   * `record` is the snapshot taken when the form opened (frozen by the panel), so a reload
   * of the panel never changes which revision this form claims to supersede.
   *
   * Preview also asks the service which drugs the write would leave ruled out on all four roles
   * ("no effect", #321). Record enables only once that answer is for this very request, and the
   * write carries the answer's digest; if the service then finds the drugs changed, the form
   * shows the fresh preview instead of recording. Every decision lives in `lib/noEffect.ts`.
   */

  import { REVIEWED_AGAINST_CAVEAT, reviewedAgainstText, wireLabel as label } from "./lib/presentation";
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
    withdrawRequest,
    type LabEffectRulingForm,
  } from "./lib/labEffects";
  import { classesRulingOnKey } from "./lib/labEffectOutcome";
  import { currentAnswer, drugBlockShown, drugRevisionLine, drugWithdrawCopy, previewOutOfDate, previewRuling, STALE_PREVIEW_TEXT, withDigest, type PreviewAnswer } from "./lib/noEffect";
  import NoEffectPreview from "./NoEffectPreview.svelte";
  // `no_effect_changed`: the drugs the write would rule out changed since the preview (#321).
  import { errorText, isNoEffectChanged, isRecordedNotReloaded, isStaleForm, isUnconfirmed } from "./lib/commandError";
  import type { CreateLabEffectRulingRequest, LabEffectRecord, LabEffectRuling } from "./lib/labEffectTypes";

  let {
    record,
    reviewerName,
    form = $bindable(),
    withdrawing = null,
    onRecorded,
    onStale,
    onUnconfirmed,
    onCancel,
  }: {
    /** The record as it was when the form opened; never the live, reloadable one. */
    record: LabEffectRecord;
    /** The signed-in reviewer's full name, which the service stores as `reviewed_by`. */
    reviewerName: string;
    form: LabEffectRulingForm;
    /** The live ruling this form takes back (db/096); null for an ordinary ruling. */
    withdrawing?: LabEffectRuling | null;
    onRecorded: (record: LabEffectRecord, request: CreateLabEffectRulingRequest) => void;
    onStale: (message: string) => void;
    /**
     * The reply was lost: the ruling may already be live, so the panel reloads and says so.
     * `recorded`: it is known to be live, but the service could not read the record back (#397).
     */
    onUnconfirmed: (message: string, recorded?: boolean) => void;
    onCancel: () => void;
  } = $props();
  /** Why a pair has no release to review against. */
  const NO_READINGS = "this pair has no label readings left";

  let previewing = $state(false);
  let saving = $state(false);
  let errorMessage = $state("");
  /** True while the service runs the "no effect" check. */
  let checking = $state(false);
  /** The last check that answered, with the request it was for; null until one answers. */
  let answer = $state<PreviewAnswer<CreateLabEffectRulingRequest> | null>(null);
  /** True when the service refused the write because the drugs ruled out changed; the preview was run again. */
  let changed = $state(false);
  /** Counts checks, so a slower earlier answer never replaces a newer one. A plain number: nothing renders it. */
  let checkSeq = 0;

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
  let request = $derived(
    withdrawing ? withdrawRequest(withdrawing, record.targetKey) : formToRequest(form, record.targetKey, expectedRevisionId),
  );
  let onsetHint = $derived(withdrawing ? null : onsetProblem(form));
  /** The release the ruling will cite; null when it is a first ruling with no reading left, which the service refuses. */
  let reviewedAgainst = $derived(reviewedAgainstText(record.nextReviewedAgainst, expectedRevisionId, NO_READINGS));
  /** Classes whose ruling will state the effect for this drug once its own is taken back. */
  let statedByClasses = $derived(withdrawing ? classesRulingOnKey(record, withdrawing) : []);
  /** A withdrawal has nothing to edit: the fields only show the ruling being taken back. */
  let locked = $derived(previewing || saving || withdrawing !== null);
  let repeatsLive = $derived(
    request !== null &&
      repeatsLiveRuling(
        request,
        record.rulings.find((ruling): boolean => ruling.revisionId === expectedRevisionId),
        reviewerName,
        record.nextReviewedAgainst,
      ),
  );
  /** The answer, only while it is for the request on screen. */
  let current = $derived(currentAnswer(answer, request));
  /** An answer is on screen but was for another request: it must not read as this request's preview. */
  let outOfDate = $derived(previewOutOfDate(answer, request));
  let canSubmit = $derived(!saving && !checking && reviewedAgainst !== null && current !== null);
  let coMedicationLabel = $derived(
    choices.find((choice): boolean => coMedicationKey(choice.value) === coMedicationKey(form.coMedication))
      ?.label ?? coMedicationKey(form.coMedication),
  );

  /** Apply the co-medication chosen in the select (its value is the choice's key). */
  function pickCoMedication(key: string): void {
    const choice = choices.find((item): boolean => coMedicationKey(item.value) === key);
    if (choice) form.coMedication = choice.value;
  }

  /**
   * Move a complete draft into the preview step and ask the service; the fields lock until "Keep editing" ("Back"
   * for a withdrawal, whose fields stay locked).
   */
  function preview(event: SubmitEvent): void {
    event.preventDefault();
    changed = false;
    errorMessage = "";
    if (request) void check(request);
  }

  /** Run the "no effect" check for `asked`; the old answer is cleared at once, before the service replies. */
  async function check(asked: CreateLabEffectRulingRequest): Promise<void> {
    const mine = ++checkSeq;
    previewing = true;
    checking = true;
    answer = null;
    try {
      const result = await previewRuling(asked);
      if (mine === checkSeq) answer = { request: asked, preview: result };
    } catch (error) {
      if (mine !== checkSeq) return;
      previewing = false;
      // A preview writes nothing, so a lost reply is only an error here; a stale form reloads.
      if (isStaleForm(error)) onStale(errorText(error));
      else errorMessage = errorText(error);
    } finally {
      if (mine === checkSeq) checking = false;
    }
  }

  /** Record the previewed ruling with its digest; a stale form or a lost reply goes back to the panel to reload. */
  async function submit(): Promise<void> {
    if (!request || !canSubmit || !current) return;
    const asked = request;
    const sent = withDigest(asked, current.preview);
    saving = true;
    errorMessage = "";
    try {
      const updated = await createLabEffectRuling(sent);
      previewing = false;
      onRecorded(updated, sent);
    } catch (error) {
      const message = errorText(error);
      if (isNoEffectChanged(error)) {
        // The drugs this write would rule out changed since the preview: show the fresh list.
        changed = true;
        void check(asked);
        return;
      }
      previewing = false;
      if (isStaleForm(error)) onStale(message);
      else if (isRecordedNotReloaded(error)) onUnconfirmed(message, true);
      else if (isUnconfirmed(error)) onUnconfirmed(message);
      else errorMessage = message;
    } finally {
      saving = false;
    }
  }
</script>

<form class="decision-grid lab-ruling-form" onsubmit={preview}>
  <p class="wide lab-form-note">{#if withdrawing}Withdrawing revision #{withdrawing.revisionId} on {record.subjectName} and {record.analyteName}. The fields show the ruling being taken back.{:else}Ruling on {record.subjectName} and {record.analyteName}. Every field stays editable: the machine's direction or role may be the error.{/if}</p>
  <label><span>Direction</span><select bind:value={form.direction} disabled={locked}>{#each LAB_EFFECT_DIRECTIONS as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <label><span>Role</span><select bind:value={form.role} required disabled={locked}><option value={null} disabled>Choose a role</option>{#each LAB_EFFECT_ROLES as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <label class="wide"><span>Co-medication</span><select value={coMedicationKey(form.coMedication)} onchange={(event) => pickCoMedication(event.currentTarget.value)} disabled={locked}>{#each choices as choice (coMedicationKey(choice.value))}<option value={coMedicationKey(choice.value)}>{choice.label}</option>{/each}</select></label>
  <label><span>Verdict</span><select bind:value={form.verdict} required disabled={locked}><option value={null} disabled>Choose a verdict</option>{#each LAB_EFFECT_VERDICTS as value}<option {value}>{label(value)}</option>{/each}</select></label>
  <span></span>
  {#if !withdrawing}
  <label><span>Earliest onset (days, optional)</span><input type="number" min="0" step="1" bind:value={form.onsetMinDays} disabled={previewing || saving} /></label>
  <label><span>Latest onset (days, optional)</span><input type="number" min="0" step="1" bind:value={form.onsetMaxDays} disabled={previewing || saving} /></label>
  {#if form.role === "interferes"}
    <label class="wide"><span>Assay method affected (optional)</span><input bind:value={form.method} placeholder="e.g. immunoassay" disabled={previewing || saving} /></label>
  {/if}
  {/if}
  {#if errorMessage}<p class="wide form-error" role="alert">{errorMessage}</p>{/if}
  <div class="wide decision-preview-actions">
    {#if onsetHint}<span class="lab-form-note" role="alert">{onsetHint}</span>{:else if !request}<span class="lab-form-note">Choose a role and a verdict to preview.</span>{/if}
    <button class="secondary-button" type="button" disabled={saving} onclick={onCancel}>Cancel</button>
    <button class="secondary-button" type="submit" disabled={!request || (previewing && !outOfDate) || saving}>{withdrawing ? "Preview withdrawal" : "Preview ruling"}</button>
  </div>
</form>

{#if previewing && request}
  <article class="decision-preview" aria-live="polite">
    <div><p class="section-label">Immutable ruling preview</p><strong>{label(request.verdict)}</strong><span>{label(request.role)} · {label(request.direction)} · {coMedicationLabel}</span></div>
    <small><b>Drug</b> {record.subjectName}</small>
    <small><b>Analyte</b> {record.analyteName} ({record.analyteCode})</small>
    {#if !withdrawing}<small><b>Onset</b> {onsetLabel(request.onsetMinDays, request.onsetMaxDays)}</small>{/if}
    {#if request.method}<small><b>Assay method</b> {request.method}</small>{/if}
    <small><b>Reviewed against</b> {reviewedAgainst ?? `nothing: ${NO_READINGS}, so only an existing ruling can be revised and this one cannot be recorded`}{#if reviewedAgainst !== null} {REVIEWED_AGAINST_CAVEAT}{/if}</small>
    <small><b>Question</b> {record.questionUuid}</small>
    {#if withdrawing}
    <p>{drugWithdrawCopy(withdrawing.revisionId)}</p>
    {#if statedByClasses.length}<p><strong class="lab-preview-line">The effect will still be stated for this drug: the class ruling on {statedByClasses.join(", ")} holds on the same direction, role and co-medication and reaches it once this ruling is taken back.</strong></p>{/if}
    <p><strong class="lab-preview-line">Consumers stop reading the ruling as soon as you submit; the withdrawal is signed afterwards.</strong></p>
    {:else}
    <p>{drugRevisionLine(expectedRevisionId, current, repeatsLive)} The database decides which readings it answers; after you submit, the panel shows what is still open.</p>
    <p><strong class="lab-preview-line">This ruling is read by consumers as soon as you submit it; signing comes after.</strong></p>
    {/if}
    {#if outOfDate}
      <p><strong class="lab-preview-line" role="alert">{STALE_PREVIEW_TEXT}</strong></p>
    {:else if drugBlockShown(current, checking, changed)}
      <NoEffectPreview preview={current?.preview ?? null} {checking} {changed} verdict={request.verdict} ownClassUuid={null} memberCount={null} />
    {/if}
    <div class="decision-preview-actions"><button class="secondary-button" type="button" disabled={saving} onclick={() => (previewing = false)}>{withdrawing ? "Back" : "Keep editing"}</button><button class="primary-button primary-button--compact" type="button" disabled={!canSubmit} onclick={() => void submit()}>{saving ? "Recording…" : withdrawing ? "Record withdrawal" : "Record ruling"}</button></div>
  </article>
{/if}

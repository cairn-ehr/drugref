<script lang="ts">
  /**
   * One class lab-effect ruling form (#294, #321): draft a `holds` or a `does_not_hold` ruling
   * (or take a live one back), preview the exact row with EVERY member it reaches, then record
   * it. A class ruling is read by consumers for every member the moment it is recorded, so the
   * preview lists them all. Preview also asks the service which drugs the write would leave
   * ruled out on all four roles ("no effect"); Record enables only once that answer is for this
   * very request and the reviewer has typed the count `requiredCount` asks for. Every decision
   * (Record enabled, which sentences show, what is typed) lives in tested helpers.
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
    carvedOut,
    classCoMedicationChoices,
    classRevisionLine,
    classRulingRequest,
    classVerdictOf,
    classWithdrawRequest,
    createClassRuling,
  } from "./lib/classLabEffects";
  import {
    STALE_PREVIEW_TEXT,
    countPrompt,
    currentAnswer,
    previewClassRuling,
    previewOutOfDate,
    recordEnabled,
    withDigest,
    withdrawCopy,
    type PreviewAnswer,
  } from "./lib/noEffect";
  import NoEffectPreview from "./NoEffectPreview.svelte";
  import type { ClassLabEffectRecord, CreateClassLabEffectRulingRequest } from "./lib/classLabEffectTypes";
  import type { LabEffectRuling } from "./lib/labEffectTypes";
  // A stale form (the key's live revision or the class's membership moved meanwhile) and an
  // unconfirmed write (request or reply lost: the ruling may already be live for every member)
  // come as the service's `code` and the shell's `unconfirmed` flag on CommandError, not as
  // wording to match (#320).
  // The service also refuses a write whose "no effect" preview went stale (`no_effect_changed`, #321).
  import { errorText, isNoEffectChanged, isRecordedNotReloaded, isStaleForm, isUnconfirmed } from "./lib/commandError";

  /** Copy fixed by the design spec (§5.3), shown verbatim in the preview of a `holds` or a `does_not_hold`. */
  const HOLDS_COPY = "This ruling is read by consumers as soon as you submit it, for every member listed; signing comes after.";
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
    /** The live class ruling being taken back (`holds` or `does_not_hold`), or null when drafting. */
    withdrawing: LabEffectRuling | null;
    /** True while a write is in flight; the screen disables what would replace the draft and holds drug-panel reloads until the reply. */
    saving?: boolean;
    onRecorded: (record: ClassLabEffectRecord, request: CreateClassLabEffectRulingRequest) => void;
    onStale: (message: string) => void;
    /**
     * The write's outcome is unknown (its reply was lost): the screen reloads to show the truth.
     * `recorded`: it is known to be live, but the service could not read the record back (#397).
     */
    onUnconfirmed: (message: string, recorded?: boolean) => void;
    onCancel: () => void;
  } = $props();
  let previewing = $state(false);
  let errorMessage = $state("");
  let typedCount = $state("");
  /** True while the service runs the "no effect" check. */
  let checking = $state(false);
  /** The last check that answered, with the request it was for; null until one answers. */
  let answer = $state<PreviewAnswer<CreateClassLabEffectRulingRequest> | null>(null);
  /** True when the service refused the write because the drugs ruled out changed; the preview was run again. */
  let changed = $state(false);
  /** Counts checks, so a slower earlier answer never replaces a newer one. A plain number: nothing renders it. */
  let checkSeq = 0;

  let choices = $derived(classCoMedicationChoices(record));
  let expectedRevisionId = $derived(
    form.role === null
      ? null
      : liveRevisionFor(record, { direction: form.direction, role: form.role, coMedication: form.coMedication }),
  );
  let request = $derived(
    withdrawing ? classWithdrawRequest(withdrawing, record) : classRulingRequest(form, record, classVerdictOf(form), expectedRevisionId),
  );
  let onsetHint = $derived(withdrawing ? null : onsetProblem(form));
  /** The release the ruling will cite; null when it is a first ruling and no member has a reading, which the service refuses. */
  let reviewedAgainst = $derived(reviewedAgainstText(record.nextReviewedAgainst, expectedRevisionId, NO_READINGS));
  let recordLabel = $derived(withdrawing ? "Record withdrawal" : "Record class ruling");
  /** The answer, only while it is for the request on screen (the record reloads under an open preview). */
  let current = $derived(currentAnswer(answer, request));
  /** An answer is on screen but was for another request: it must not read as this request's preview. */
  let outOfDate = $derived(previewOutOfDate(answer, request));
  /** The typed-count label (what is counted, and the number); null when nothing has to be typed. */
  let prompt = $derived(current ? countPrompt(current.preview, record.memberCount, recordLabel) : null);
  let canSubmit = $derived(
    !saving && !checking && reviewedAgainst !== null && recordEnabled(answer, request, record.memberCount, typedCount),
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

  /** Move a complete draft into the preview step and ask the service; the fields lock until "Keep editing". */
  function preview(event: SubmitEvent): void {
    event.preventDefault();
    changed = false;
    errorMessage = "";
    if (request) void check(request);
  }

  /** Run the "no effect" check for `asked`; the typed count is cleared, since the number may change. */
  async function check(asked: CreateClassLabEffectRulingRequest): Promise<void> {
    const mine = ++checkSeq;
    previewing = true;
    checking = true;
    answer = null;
    typedCount = "";
    try {
      const result = await previewClassRuling(asked);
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

  /** Record the previewed ruling; a stale form or membership, or a lost reply, goes back to the screen to reload. */
  async function submit(): Promise<void> {
    if (!request || !canSubmit || !current) return;
    // `request` is derived from the live record, which may reload while the write is in flight.
    const asked = request;
    const sent = withDigest(asked, current.preview);
    saving = true;
    errorMessage = "";
    try {
      const updated = await createClassRuling(sent);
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
  <p class="wide lab-form-note">{withdrawing ? `Withdrawing revision #${withdrawing.revisionId}` : "Class ruling"} on {record.className} and {record.analyteName}. A class ruling says the effect holds or does not hold for every member; to rule differently for one drug, rule on that drug.</p>
  <fieldset class="wide class-verdict" disabled={locked}>
    <legend>Verdict</legend>
    <label><input type="radio" name="class-verdict" value="holds" bind:group={form.verdict} /> Holds</label>
    <label><input type="radio" name="class-verdict" value="does_not_hold" bind:group={form.verdict} /> Does not hold</label>
  </fieldset>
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
    <button class="secondary-button" type="submit" disabled={!request || (previewing && !outOfDate) || saving}>{withdrawing ? "Preview withdrawal" : "Preview ruling"}</button>
  </div>
</form>

{#if previewing && request}
  {@const key = { direction: request.direction, role: request.role, coMedication: request.coMedication, verdict: classVerdictOf(form) }}
  <article class="decision-preview" aria-live="polite">
    <div><p class="section-label">Immutable class ruling preview</p><strong>{label(request.verdict)}</strong><span>{label(request.role)} · {label(request.direction)} · {coMedicationLabel}</span></div>
    <small><b>Class</b> {record.className} ({record.classSource}{record.conceptType ? ` ${record.conceptType}` : ""})</small>
    <small><b>Analyte</b> {record.analyteName} ({record.analyteCode})</small>
    {#if !withdrawing}
      <small><b>Onset</b> {onsetLabel(request.onsetMinDays, request.onsetMaxDays)}</small>
      {#if request.method}<small><b>Assay method</b> {request.method}</small>{/if}
      <small><b>Reviewed against</b> {reviewedAgainst ?? `nothing: ${NO_READINGS}, so a first class ruling on this direction, role and co-medication cannot be recorded`}{#if reviewedAgainst !== null} {REVIEWED_AGAINST_CAVEAT}{/if}</small>
    {/if}
    <p>{classRevisionLine(withdrawing?.revisionId ?? null, expectedRevisionId, current?.preview ?? null)}</p>
    <p><strong class="lab-preview-line">{withdrawing ? withdrawCopy(withdrawing.verdict) : HOLDS_COPY}</strong></p>
    {#if outOfDate}
      <p><strong class="lab-preview-line" role="alert">{STALE_PREVIEW_TEXT}</strong></p>
    {:else}
      <NoEffectPreview preview={current?.preview ?? null} {checking} {changed} verdict={request.verdict} ownClassUuid={record.classUuid} memberCount={record.memberCount} />
    {/if}
    <small><b>Members</b> {record.memberCount}</small>
    <ul class="class-member-names">
      {#each record.members as member (member.moietyUuid)}<li>{member.displayName}{#if carvedOut(member, key)} — <b>carved out</b> (its own "does not hold" on this key){/if}</li>{/each}
    </ul>
    {#if prompt}
      <div class="decision-grid"><label class="wide"><span>{prompt}</span><input inputmode="numeric" bind:value={typedCount} disabled={saving} /></label></div>
    {/if}
    <div class="decision-preview-actions"><button class="secondary-button" type="button" disabled={saving} onclick={() => (previewing = false)}>Keep editing</button><button class="primary-button primary-button--compact" type="button" disabled={!canSubmit} onclick={() => void submit()}>{saving ? "Recording…" : recordLabel}</button></div>
  </article>
{/if}

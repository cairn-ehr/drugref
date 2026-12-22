<script lang="ts">
  /**
   * The "no effect" block of a ruling preview (#321), shared by the class form and the drug
   * form. A drug reads "no effect" only when all four roles are ruled out, so before any write
   * the service runs a dry run and names every drug the write would leave ruled out on all four
   * roles (a "gain") or no longer ruled out (a "loss"), and every drug already ruled out on all
   * four that the write leaves reading "no effect" by taking away what masked it ("unmasked",
   * #395). This block shows that answer, in this order: where the class stands; the
   * co-medication line; the drugs ruled out, in two groups; the unmasked drugs; the drugs no
   * longer ruled out; which members a class "no" covers.
   *
   * It holds no request logic and decides nothing itself: every sentence comes from
   * `previewCopy` and the other helpers in `lib/noEffect.ts`. The drug lists are never cut
   * short: every drug's name is rendered, and each list scrolls inside a fixed-height box.
   */

  import { wireLabel as label } from "./lib/presentation";
  import type { LabEffectVerdict } from "./lib/labEffectTypes";
  import type { NoEffectPreview } from "./lib/noEffectTypes";
  import {
    CHECKING_TEXT,
    NEVER_READ_MARK,
    NO_EFFECT_CHANGED_TEXT,
    distinctDrugCount,
    gainGroups,
    maskReason,
    previewCopy,
    roleSourceText,
    standingLines,
    type GainedDrug,
  } from "./lib/noEffect";

  let {
    preview,
    checking,
    changed = false,
    verdict,
    ownClassUuid,
    memberCount,
  }: {
    /** The service's answer; null when the service is older and has no preview route. */
    preview: NoEffectPreview | null;
    /** True while the service is checking: only the "Checking…" line shows. */
    checking: boolean;
    /** True when the service refused the last write because the drugs changed; this is the fresh preview. */
    changed?: boolean;
    /** The verdict of the request previewed. */
    verdict: LabEffectVerdict;
    /** The class being ruled on (its own rulings read "this class"); null on the drug form. */
    ownClassUuid: string | null;
    /** The class's member count, for the cover sentence; null on the drug form. */
    memberCount: number | null;
  } = $props();

  let copy = $derived(previewCopy(preview, verdict, memberCount));
  let standing = $derived(preview ? standingLines(preview) : []);
  let groups = $derived(preview ? gainGroups(preview) : { atOnce: [], masked: [], unmasked: [] });
</script>

{#snippet drugList(drugs: GainedDrug[])}
  <ul class="no-effect-list">
    {#each drugs as drug (`${drug.moietyUuid}/${drug.directions.join()}/${drug.stateAfter}`)}
      <li>
        {drug.displayName} · {drug.directions.map(label).join(" and ")} ·
        {#if drug.labelRead}labels read{:else}<span class="no-effect-unread">{NEVER_READ_MARK}</span>{/if}{#if maskReason(drug)} · {maskReason(drug)}{/if}
        <small>{drug.roles.map((role) => roleSourceText(role, ownClassUuid)).join(" · ")}</small>
      </li>
    {/each}
  </ul>
{/snippet}

{#if checking}
  <p role="status">{CHECKING_TEXT}</p>
{:else}
  {#if changed}<p class="form-error" role="alert">{NO_EFFECT_CHANGED_TEXT}</p>{/if}
  {#if copy.unavailable}<p><strong class="lab-preview-line">{copy.unavailable}</strong></p>{/if}
  {#if standing.length}
    <p><strong class="lab-preview-line">Where this class stands after this ruling</strong></p>
    {#each standing as line}<small>{line}</small>{/each}
  {/if}
  {#if copy.coMedication}<p>{copy.coMedication}</p>{/if}
  {#if copy.gains}<p><strong class="lab-preview-line">{copy.gains}</strong></p>{/if}
  {#if groups.atOnce.length}
    <p>Given "no effect" at once ({distinctDrugCount(groups.atOnce)}):</p>
    {@render drugList(groups.atOnce)}
  {/if}
  {#if groups.masked.length}
    <p>Not yet: something still states an effect, or the effect cannot be established ({distinctDrugCount(groups.masked)}):</p>
    {@render drugList(groups.masked)}
  {/if}
  {#if copy.unmasked}<p><strong class="lab-preview-line">{copy.unmasked}</strong></p>{/if}
  {#if groups.unmasked.length}{@render drugList(groups.unmasked)}{/if}
  {#if copy.losses && preview}
    <p><strong class="lab-preview-line">{copy.losses}</strong></p>
    <ul class="no-effect-list">
      {#each preview.losses as loss (`${loss.moietyUuid}/${loss.direction}`)}<li>{loss.displayName} · {label(loss.direction)}</li>{/each}
    </ul>
  {/if}
  {#if copy.cover}<p>{copy.cover}</p>{/if}
{/if}

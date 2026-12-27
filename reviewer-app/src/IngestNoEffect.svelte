<script lang="ts">
  /**
   * The "no effect" answers an ingest created that no reviewer has seen (#396, #406). A drug
   * reads "no effect" for an analyte and a direction when all four roles are ruled out and
   * nothing states an effect. A ruling previews the drugs it would leave that way; an ingest
   * shows nobody anything, so its drugs are listed here and `drugref publish` waits until a
   * reviewer confirms having read them. The service records the signed-in account; this
   * screen sends no name. Every sentence and the typed-count rule live in
   * `lib/ingestNoEffect.ts`.
   *
   * Seeing changes no answer. A reviewer who disagrees opens the drug here and rules on it;
   * a drug that stops reading "no effect" leaves the list.
   */

  import { onMount } from "svelte";
  import LabEffectReview from "./LabEffectReview.svelte";
  import { errorText } from "./lib/commandError";
  import {
    confirmEnabled,
    confirmIngestNoEffect,
    confirmPrompt,
    confirmedText,
    failedText,
    findingRuns,
    listHint,
    listedDrugCount,
    loadIngestNoEffect,
    type IngestNoEffectFinding,
    type IngestNoEffectList,
  } from "./lib/ingestNoEffect";
  import { NEVER_READ_MARK } from "./lib/noEffect";
  import { wireLabel as label, workingRecordDate } from "./lib/presentation";

  let {
    reviewerName,
  }: {
    /** The signed-in reviewer's full name: what the service will record. */
    reviewerName: string;
  } = $props();

  /** The list as last loaded; null until a load succeeds, so "nothing to read" is only said then. */
  let list = $state.raw<IngestNoEffectList | null>(null);
  /** The entry whose drug is open on the right; kept when a ruling takes it off the list. */
  let opened = $state.raw<IngestNoEffectFinding | null>(null);
  let typed = $state("");
  let loading = $state(true);
  let saving = $state(false);
  let loadError = $state("");
  let confirmError = $state("");
  let statusMessage = $state("");
  /** Sequence number that rejects an overlapping, older load. */
  let loads = 0;

  let runs = $derived(list ? findingRuns(list) : []);

  onMount((): void => void refresh());

  /** Load the list again. The typed number goes when the list is another one than before. */
  async function refresh(): Promise<void> {
    const load = ++loads;
    loading = true;
    loadError = "";
    try {
      const loaded = await loadIngestNoEffect();
      if (load !== loads) return;
      if (loaded.digest !== list?.digest) typed = "";
      list = loaded;
    } catch (error) {
      if (load !== loads) return;
      // Never leave an old list up for confirmation when the current one is unknown.
      list = null;
      loadError = errorText(error);
    } finally {
      if (load === loads) loading = false;
    }
  }

  /** Record that the signed-in reviewer has read exactly the list on screen, then reload it. */
  async function confirm(shown: IngestNoEffectList): Promise<void> {
    saving = true;
    confirmError = "";
    statusMessage = "";
    try {
      statusMessage = confirmedText(await confirmIngestNoEffect(shown.digest));
    } catch (error) {
      confirmError = failedText(error);
    }
    typed = "";
    await refresh();
    saving = false;
  }

  /** Open one entry's drug on the right. */
  function open(finding: IngestNoEffectFinding): void {
    opened = finding;
  }

  /** A ruling on the open drug may take it off the list. */
  function ruled(): void {
    confirmError = "";
    statusMessage = "";
    void refresh();
  }
</script>

<section class="pending-layout">
  <div class="pending-list-panel ingest-no-effect-panel">
    <div class="admin-card-head"><div><p class="section-label">Created by an ingest, seen by nobody</p><h2>Ingest "no effect"</h2></div><span class="count-pill">{list ? listedDrugCount(list) : "–"}</span></div>
    {#if loading && !list}<p class="admin-empty">Loading the list…</p>{/if}
    {#if loadError}<div class="record-error" role="alert"><span>{loadError}</span><button type="button" onclick={() => void refresh()}>Try again</button></div>{/if}
    {#if list && list.findings.length}
      <p class="ingest-no-effect-hint">{listHint(list)}</p>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrolling region must be reachable by keyboard) -->
      <div class="ingest-no-effect-list" role="region" aria-label="Drugs an ingest made read no effect" tabindex="0">
        {#each runs as run (run.ingestRunId)}
          <h3 class="ingest-no-effect-run">{run.source} {run.upstreamRelease} · ingest run {run.ingestRunId} · {workingRecordDate(run.foundAt)} · {run.findings.length} {run.findings.length === 1 ? "entry" : "entries"}</h3>
          {#each run.findings as finding (finding.findingId)}
            <button class="ingest-no-effect-row" class:active={opened?.findingId === finding.findingId} type="button" onclick={() => open(finding)}>
              <strong>{finding.displayName}</strong>
              <span>{finding.analyteName} · {label(finding.direction)}</span>
              {#if !finding.labelRead}<span class="ingest-no-effect-unread">{NEVER_READ_MARK}</span>{/if}
            </button>
          {/each}
        {/each}
      </div>
    {:else if list}
      <p class="admin-empty">A reviewer has seen every "no effect" an ingest created.</p>
    {/if}
  </div>

  <article class="pending-detail-panel">
    {#if statusMessage}<p class="form-success" role="status">{statusMessage}</p>{/if}
    {#if confirmError}<p class="record-error" role="alert">{confirmError}</p>{/if}
    {#if list && list.findings.length}
      {@const shown = list}
      <p class="admin-intro departure-intro">Each drug listed now reads "no effect" for that analyte and direction: all four roles are ruled out and nothing states an effect. No ruling's preview showed it, because new source data made it so. No release is published until a reviewer has read this list.</p>
      <p class="admin-intro departure-intro">Confirming changes no answer. If you disagree with an entry, choose it and rule on the drug first.</p>
      <form class="decision-grid" onsubmit={(event) => { event.preventDefault(); if (!saving && confirmEnabled(shown, typed)) void confirm(shown); }}>
        <label class="wide"><span>{confirmPrompt(shown)}</span><input inputmode="numeric" autocomplete="off" disabled={saving} bind:value={typed} /></label>
        <button class="primary-button primary-button--compact decision-preview-button" type="submit" disabled={saving || loading || !confirmEnabled(shown, typed)}>{saving ? "Recording…" : `I have read this list: record ${reviewerName}`}</button>
      </form>
    {:else if list}
      <p class="admin-empty">Nothing to confirm.</p>
    {/if}
    {#if opened}
      <div class="section-heading"><div><p class="section-label">{opened.analyteName} · {label(opened.direction)}</p><h3>{opened.displayName}</h3></div><button class="secondary-button" type="button" onclick={() => (opened = null)}>Close</button></div>
      {#if opened.drugTargetKey}
        {#key opened.drugTargetKey}<LabEffectReview item={{ kind: "lab_effect", targetKey: opened.drugTargetKey }} {reviewerName} onRecorded={ruled} />{/key}
      {:else}
        <p class="admin-intro">No label statement about {opened.analyteName} was ever registered for this drug, so it has no record of its own to open. To rule on it, open <b>Class rulings</b> and choose a class that contains it.</p>
      {/if}
    {/if}
  </article>
</section>

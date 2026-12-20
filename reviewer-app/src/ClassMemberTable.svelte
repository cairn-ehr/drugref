<script lang="ts">
  /**
   * The class record's member table (#294): one row per member drug with its label readings,
   * its own rulings, other classes' rulings, and how it stands against the drafted ruling.
   * The service sends every member (the summary counts them all); this table shows the first
   * page and offers the rest, so an umbrella class of thousands stays responsive.
   */

  import { wireLabel as label } from "./lib/presentation";
  import { stanceText, type ClassDraft } from "./lib/classLabEffects";
  import { coMedicationKey, type CoMedicationChoice } from "./lib/labEffects";
  import type { ClassMemberEvidence, MemberState } from "./lib/classLabEffectTypes";
  import type { CoMedication } from "./lib/labEffectTypes";
  import { classRulingVerdict } from "./lib/labEffectOutcome";

  /** Rows shown before "Show all". */
  const MEMBER_PAGE_SIZE = 100;

  /** The two absence states read as absence, never as contradiction (spec §5.2). */
  const STATE_LABELS: Readonly<Record<MemberState, string>> = {
    has_readings: "Has label readings",
    labels_read_nothing_found: "Labels read, nothing found",
    no_label_read: "No label read",
  };

  let {
    members,
    draft,
    choices,
    onOpenDrug,
  }: {
    /** Every member, members with readings first, then by name (the service's order). */
    members: ClassMemberEvidence[];
    /** The ruling being drafted, or null while no role is chosen (no stance column then). */
    draft: ClassDraft | null;
    /** Co-medication labels, to name the conditions readings and rulings carry. */
    choices: CoMedicationChoice[];
    /** Open the member's drug panel (only offered when its question is registered). */
    onOpenDrug: (member: ClassMemberEvidence) => void;
  } = $props();
  let showAll = $state(false);

  let visible = $derived(showAll ? members : members.slice(0, MEMBER_PAGE_SIZE));

  /** Name a co-medication condition from the form's choices (the UUID when no choice names it). */
  function coMedicationText(coMedication: CoMedication): string {
    if (coMedication.kind === "none") return "drug alone";
    return (
      choices.find((choice): boolean => coMedicationKey(choice.value) === coMedicationKey(coMedication))?.label ??
      `with ${coMedication.uuid} (${coMedication.kind})`
    );
  }
</script>

<div class="class-member-table">
  <table>
    <thead><tr><th scope="col">Member</th><th scope="col">Labels</th><th scope="col">Own rulings</th><th scope="col">Other class rulings</th>{#if draft}<th scope="col">Against the draft</th>{/if}</tr></thead>
    <tbody>
      {#each visible as member (member.moietyUuid)}
        <tr>
          <th scope="row">{member.displayName}{#if member.drugTargetKey}<br /><button class="secondary-button" type="button" aria-label={`Open drug panel for ${member.displayName}`} onclick={() => onOpenDrug(member)}>Open drug panel</button>{/if}</th>
          <td>
            {#if member.state === "has_readings"}
              {#each member.readings as reading, position (position)}<div>{label(reading.direction)} · {label(reading.roleRead)} · {coMedicationText(reading.coMedication)} · {reading.labelCount} {reading.labelCount === 1 ? "label" : "labels"} ({label(reading.strongestSection)})</div>{/each}
            {:else}<span class="class-member-absent">{STATE_LABELS[member.state]}</span>{/if}
          </td>
          <td>{#each member.ownRulings as ruling, position (position)}<div>{label(ruling.verdict)} · {label(ruling.role)} · {label(ruling.direction)} · {coMedicationText(ruling.coMedication)}</div>{:else}—{/each}</td>
          <td>{#each member.otherClassRulings as ruling (ruling.revisionId)}<div>{label(classRulingVerdict(ruling))} · {ruling.className} ({ruling.classSource}) · {label(ruling.role)} · {label(ruling.direction)}{ruling.carvedOut ? " · carved out" : ""}</div>{:else}—{/each}</td>
          {#if draft}<td>{stanceText(member, draft)}</td>{/if}
        </tr>
      {/each}
    </tbody>
  </table>
</div>
{#if members.length > MEMBER_PAGE_SIZE && !showAll}
  <button class="secondary-button lab-rule-button" type="button" onclick={() => (showAll = true)}>Show all {members.length} members</button>
{/if}

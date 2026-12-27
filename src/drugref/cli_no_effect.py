# src/drugref/cli_no_effect.py
"""`drugref audit no-effect` (db/105, #396): the post-ingest list of every "no effect"
an ingest created that no reviewer has seen.

IT ONLY LISTS (#406, owner ruling 2026-12-27). A reviewer confirms the list in the
reviewer app, under their login; this command used to record whatever name was typed.

NO QUERY LIVES HERE: `ingest_no_effect` reads; this module words the result. Exit codes
follow `drugref audit departures`: 0 nothing to see, 3 something (`EXIT_INCOMPLETE`).
"""
import itertools

from drugref import ingest_no_effect, migration_guard
from drugref.cli_departures import EXIT_INCOMPLETE

_GUARD = dict(
    relations=(ingest_no_effect.UNSEEN_VIEW,), migration="105",
    consequence="drugref cannot tell whether an ingest made a drug read \"no effect\"")

# Where a reviewer confirms the list: the reviewer app's own name for its screen
# (reviewer-app/src/App.svelte; tests/test_cli_audit_no_effect.py compares the two).
APP_SCREEN = "Ingest \"no effect\""


def format_unseen(found: list[ingest_no_effect.Finding]) -> list[str]:
    """The list as printed: a count, the findings grouped by the run that made them
    (oldest run first, drugs by name inside it), then what to do about it."""
    lines = [f"\"no effect\" answers an ingest created that no reviewer has seen: "
             f"{len(found)}"]
    if not found:
        return lines
    by_run = sorted(found, key=lambda f: (f.ingest_run_id, f.display_name,
                                          f.analyte_code, f.direction))
    for run_id, group in itertools.groupby(by_run, key=lambda f: f.ingest_run_id):
        group = list(group)
        first = group[0]
        lines.append(f"  ingest run {run_id} ({first.source}/{first.writer}, release "
                     f"{first.upstream_release}):")
        lines += [f"    {f.display_name} ({f.moiety_uuid}): {f.analyte_code} "
                  f"{f.direction}" for f in group]
    return lines + [
        "Each drug above now reads \"no effect\" for that analyte and direction: all "
        "four roles are ruled out and nothing states an effect. No ruling's preview "
        "showed it; the ingest made it so. `drugref publish` refuses until a reviewer "
        "has seen this list.",
        f"A reviewer confirms the list in the reviewer app, signed in: {APP_SCREEN}. "
        "Confirming changes no answer. A reviewer who disagrees with one records a "
        "ruling on that drug."]


def handle_audit_no_effect(conn, _args) -> int:
    """List the unseen findings; exit 3 if there are any."""
    with migration_guard.guarded(conn, **_GUARD):
        found = ingest_no_effect.unseen(conn)
    print("\n".join(format_unseen(found)))
    return EXIT_INCOMPLETE if found else 0


def noted_after_ingest(command: str, conn, code: int) -> int:
    """`cli.main`'s hook: after any `drugref ingest ...`, say so in one line when a
    "no effect" an ingest created is unseen. Returns `code` unchanged: the ingest
    itself did not fail. Silent for other commands, when there is nothing to see,
    and on a database without db/105 (an ingest must not start failing there).

    Read after the handler because every orchestrator commits its own final
    transaction, and db/105's trigger writes the findings at that commit.
    """
    if command != "ingest":
        return code
    if conn.execute("SELECT to_regclass(%s)",
                    (ingest_no_effect.UNSEEN_VIEW,)).fetchone()[0] is None:
        return code
    found = ingest_no_effect.unseen(conn)
    if found:
        print(f"** {len(found)} (drug, analyte, direction) read \"no effect\" since an "
              "ingest and no reviewer has seen them: run `drugref audit no-effect` "
              "(`drugref publish` refuses until a reviewer has) **")
    return code

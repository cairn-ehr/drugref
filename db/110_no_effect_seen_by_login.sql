-- db/110 -- a reviewer confirms the ingest-made "no effect" list under their login (#406).
--
-- OWNER RULING, 2026-12-27: the list `drugref audit no-effect` prints gets a screen in the
-- reviewer app, and "seen" is recorded under the login of the reviewer who confirms it.
--
-- THE GAP. Until now the only writer was `drugref audit no-effect --seen-by NAME`: whoever
-- ran the command typed the name, so the record could not show that the named reviewer had
-- looked. The review service is now the only writer, and it stores the account the session
-- belongs to beside the name. The command only lists.
--
-- WHY A COLUMN AND NOT ONLY THE NAME. A display name can be changed and two reviewers can
-- share one; the account is what the login proves. And a typed name from before this
-- migration must stay tellable from a login: it has no account.
--
-- WHY NULL IS ALLOWED. Rows written before this migration have no account, the table is
-- insert-only, and a release replay (db/105, #405) restores such rows as they were.
--
-- NOT SIGNED. The ruling chose the login without a signature; `seen` changes no answer.
ALTER TABLE drugref.ingest_no_effect_seen
    ADD COLUMN IF NOT EXISTS reviewer_uuid uuid
        REFERENCES drugref.reviewer_account (reviewer_uuid);

COMMENT ON COLUMN drugref.ingest_no_effect_seen.reviewer_uuid IS
    'The account that was logged in when the finding was confirmed in the reviewer app '
    '(#406). NULL: recorded before db/110 with `drugref audit no-effect --seen-by`, where '
    'whoever ran the command typed the name, so seen_by proves nothing about who looked.';

COMMENT ON TABLE drugref.ingest_no_effect_seen IS
    'A reviewer has seen one ingest_no_effect_finding (#396). Insert-only, one row per '
    'finding. Written by the review service when a logged-in reviewer confirms the list '
    '(#406): seen_by is their name then, reviewer_uuid their account. Not signed. Seeing '
    'is not ruling: the drug goes on reading "no effect"; a reviewer who disagrees writes '
    'a ruling.';

COMMENT ON VIEW drugref.ingest_no_effect_unseen IS
    'Every ingest_no_effect_finding no reviewer has seen and whose (drug, analyte, '
    'direction) still reads "no effect" (#396), with the drug''s name and the run that '
    'made it. `drugref publish` refuses while this has a row. `drugref audit no-effect` '
    'lists it; a reviewer confirms it in the reviewer app (#406).';

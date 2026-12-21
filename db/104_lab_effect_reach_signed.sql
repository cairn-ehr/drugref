-- db/104 -- a class lab-effect ruling's signature covers its member list (#394).
--
-- THE DEFECT. A signature on a lab-effect ruling covered the ruling row only
-- (`curated_lab_effect/v1`: the columns of curated_lab_effect). It did not cover the
-- member snapshot a class ruling writes to curated_lab_effect_reach (db/090). Since
-- db/103 that snapshot DECIDES AN ANSWER: a class `does_not_hold` rules a role out
-- only for the members in its snapshot, and four roles ruled out is drugref's only
-- "no effect". So the list that decides which drugs are told "no effect" was under no
-- signature: a person or a fault with write access could give a snapshot another
-- member list, and every signature and every release still verified.
--
-- OWNER RULING, 2026-12-22 (issue 394, option 2): every class ruling's signature
-- covers a digest of its member list, for `holds` and `does_not_hold` alike. One rule
-- for the whole table; a drug ruling has no member list and signs "none" (NULL).
--
-- THE FIX. One more signed field, `reach_members_sha256`, under a new payload
-- context `curated_lab_effect/v2` (= v1's fields, then `reach_members_sha256`, then
-- the two attestation fields; signing_contexts.CURATED_LAB_EFFECT_V2 and, for the
-- reviewer service, reviewer_domain::CURATED_LAB_EFFECT_V2_FIELDS). NOT named
-- `reach_digest`: the reviewer service already uses that name for the class form's
-- write guard, an MD5 over the CURRENT members, which is a different thing.
--
-- WHY A VIEW AND NOT A COLUMN. A stored digest column would be a SECOND copy of the
-- list: altering the snapshot would leave the column, and so the signature, intact
-- unless every verifier also remembered to compare the two. The view computes the
-- digest from the snapshot each time it is read, so whoever rebuilds a signed payload
-- reads the list as it is NOW. db/088 set the precedent: a signing target may be a
-- view over the rows it describes.
--
-- WHAT STAYS TRUE.
--   * v1 signatures stay valid. A signature is always rebuilt under the context stored
--     beside it (signatures.payload_fields), and every v1 field is a column of this
--     view. A ruling signed only under v1 stays `signed`; its snapshot stays unproven
--     until a reviewer signs it again.
--   * A release published under v1 is compared under v1
--     (release_verification.verify_release recomputes an entry under the entry's own
--     context). A release published from now on records v2 entries, so an altered
--     snapshot fails `drugref verify --release` even for a ruling nobody signed.
--   * The natural key is unchanged (signing_contexts.CURATED_LAB_EFFECT_V2_KEY).

-- ============================================================================
-- 1. curated_lab_effect_payload -- the ruling row plus the digest of its snapshot
-- ============================================================================
-- THE DIGEST, stated so that a third party can check it without drugref's code:
--   SHA-256, as lowercase hex, of the member UUIDs in their canonical lowercase text
--   form, sorted ascending and joined by a single comma (no spaces, no trailing
--   newline). A snapshot with no members digests the empty string. By hand:
--       printf '%s' '<uuid1>,<uuid2>' | sha256sum
--   Sorted HERE, not trusted from the stored order: the digest states a SET of drugs.
--   (uuid order and the order of its lowercase text are the same order.)
--
-- NULL means "this ruling has no snapshot": every drug ruling, and a class ruling
-- whose snapshot row is missing (db/103 then covers nobody). Deliberately NOT the
-- empty-list digest, so "no snapshot" and "a snapshot of no members" sign different
-- bytes, and deleting a snapshot row fails the signature made over it.
--
-- `c.*` IS EXPANDED WHEN THE VIEW IS CREATED: a column added to curated_lab_effect
-- later does NOT appear here, and tests/test_lab_effect_reach_signed.py fails until
-- someone decides whether to sign it (a v3) or leave it out with a stated reason.
CREATE OR REPLACE VIEW drugref.curated_lab_effect_payload AS
SELECT c.*,
       CASE WHEN r.curated_lab_effect_id IS NOT NULL THEN
            (SELECT encode(sha256(convert_to(
                        coalesce(string_agg(m::text, ',' ORDER BY m), ''),
                        'UTF8')), 'hex')
             FROM   unnest(r.members) AS m)
       END AS reach_members_sha256
FROM   drugref.curated_lab_effect c
LEFT   JOIN drugref.curated_lab_effect_reach r USING (curated_lab_effect_id);

COMMENT ON VIEW drugref.curated_lab_effect_payload IS
    'The signing target of kind curated_lab_effect (db/104, #394): every ruling row '
    'plus reach_members_sha256, the SHA-256 (hex) of its member snapshot''s UUIDs '
    'sorted and comma-joined; NULL when the ruling has no snapshot (every drug '
    'ruling). Computed from curated_lab_effect_reach on every read, so an altered '
    'snapshot changes what a signature or a release entry is checked against.';

-- ============================================================================
-- 2. The kind signs the view, under v2
-- ============================================================================
-- An UPDATE, not an INSERT: db/030 names this column as "the one an operator is MEANT
-- to update (pointing a kind at a /v2 is exactly the migration the read-back machinery
-- exists to support)". The target changes with it, because v2's extra field is a
-- column of the view only; every v1 field is still found there.
UPDATE drugref.signature_target_kind
SET    target_table    = 'curated_lab_effect_payload',
       payload_context = 'curated_lab_effect/v2'
WHERE  target_kind = 'curated_lab_effect';

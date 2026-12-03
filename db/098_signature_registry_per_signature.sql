-- db/098 -- the registry's "unobjected" rule, per signature (#299).
--
-- curated_signature_status (db/030, db/048) answers per TARGET: is any signature
-- unobjected? The reviewer service verifies the Ed25519 mathematics Postgres cannot,
-- and an acknowledgement is truly signed only when ONE signature both verifies AND is
-- unobjected. Checked separately, a forged row by a trusted key would hide an ack whose
-- only verifying signature is by a compromised key. So the service needs the rule per
-- signature, and it must be the SAME rule: this view holds it, and
-- curated_signature_status is rebuilt on top of it (same columns, same answers), so the
-- rule lives in one place. (db/088's remark that the GUI list "does not yet" verify
-- is superseded here; db/088 is applied and so stays as written.)

-- One row per recorded signature, with its registered key (NULL when the fingerprint
-- was never registered) and whether the registry objects to it. The predicate is
-- db/048's FILTER predicate (db/030's rule), unchanged.
CREATE OR REPLACE VIEW drugref.assertion_signature_registry AS
SELECT s.signature_id,
       s.target_kind,
       s.target_id,
       s.payload_context,
       s.key_fingerprint,
       s.algorithm,
       s.signature,
       s.signed_at,
       k.public_key,
       (k.key_fingerprint IS NOT NULL
        AND NOT t.invalidates_all_signatures
        AND NOT (t.is_revocation AND s.signed_at >= k.status_from)
        AND NOT EXISTS (
            SELECT 1
            FROM   drugref.signing_key blanket_key
            JOIN   drugref.signing_key_status_kind blanket_status
              ON   blanket_status.status = blanket_key.status
            WHERE  blanket_key.key_fingerprint = s.key_fingerprint
              AND  blanket_status.invalidates_all_signatures
        )) AS unobjected
FROM   drugref.assertion_signature s
LEFT   JOIN drugref.signing_key k
  ON   k.key_fingerprint = s.key_fingerprint
 AND   k.superseded_by IS NULL
LEFT   JOIN drugref.signing_key_status_kind t ON t.status = k.status;

COMMENT ON VIEW drugref.assertion_signature_registry IS
    'One row per recorded signature with its live registered public key (NULL if '
    'never registered) and whether the registry objects to it (db/098). Registry '
    'policy, not cryptography: a caller that verifies the mathematics treats a target '
    'as signed only when one unobjected signature verifies.';

-- Unchanged output; the per-signature rule now comes from the view above.
CREATE OR REPLACE VIEW drugref.curated_signature_status AS
WITH per_target AS (
    SELECT target_kind,
           target_id,
           count(*) AS signature_count,
           count(*) FILTER (WHERE public_key IS NULL) AS unknown_key_count,
           count(*) FILTER (WHERE unobjected) AS unobjected_count
    FROM   drugref.assertion_signature_registry
    GROUP  BY target_kind, target_id
)
SELECT target_kind,
       target_id,
       signature_count,
       unobjected_count,
       CASE
           -- One independently unobjected signature is sufficient for registry policy.
           WHEN unobjected_count > 0 THEN 'signed'
           -- Among fully objected sets, an unregistered key is the stronger warning.
           WHEN unknown_key_count > 0 THEN 'signed_by_unknown_key'
           ELSE 'signed_by_revoked_key'
       END AS signature_status
FROM   per_target;

-- db/102 -- an acknowledgement's derived release covers EVERY class of the ruling (#292 item 2).
--
-- WHY. The GUI does not ask the reviewer for a release: db/087's
-- `departure_reviewed_against` derives it from the runs holding the ruling's
-- classes' current memberships, or, for a class with no member, its source's latest
-- finished run. A class with neither dropped out of the list silently. At the class
-- grain the acknowledgement then recorded only the OTHER class's release, and read
-- as a complete record of the data the decision was made against (#258).
--
-- Owner's ruling (2026-12-17): refuse. The notice stays up until that source has a
-- finished run, or a curator states the release by hand
-- (`drugref curate acknowledge-departure --reviewed-against`), which derives nothing.
--
-- WHAT CHANGES. The function raises LG004 itself, naming each class it has no run
-- for, instead of leaving it out. It is plpgsql now because SQL cannot raise.
-- `acknowledge_departure` (db/101) is not touched: it calls this function and lets
-- the error through. Its own LG004, for a NULL result, stays as a backstop.
--
-- Unchanged: which runs are named, and the 'SOURCE release / SOURCE release' form.

CREATE OR REPLACE FUNCTION drugref.departure_reviewed_against(
    release_grain text, release_ruling_id bigint)
RETURNS text AS $$
DECLARE
    releases text;
    uncovered text;
BEGIN
    WITH classes AS (
        SELECT object_class_uuid AS class_uuid FROM drugref.curated_interaction
        WHERE  release_grain = 'moiety_rule'
        AND    curated_interaction_id = release_ruling_id
        UNION
        SELECT unnest(ARRAY[subject_class_uuid, object_class_uuid])
        FROM   drugref.curated_class_interaction
        WHERE  release_grain = 'class_rule'
        AND    curated_class_interaction_id = release_ruling_id),
    class_runs AS (
        SELECT m.class_uuid, m.ingest_run
        FROM   drugref.class_membership m JOIN classes USING (class_uuid)
        UNION
        SELECT c.class_uuid,
               (SELECT max(r.ingest_run_id) FROM drugref.ingest_run r
                WHERE  r.source = c.source AND r.finished_at IS NOT NULL)
        FROM   drugref.substance_class c JOIN classes USING (class_uuid)
        WHERE  NOT EXISTS (SELECT 1 FROM drugref.class_membership m
                           WHERE m.class_uuid = c.class_uuid))
    SELECT string_agg(DISTINCT r.source || ' ' || r.upstream_release, ' / '),
           string_agg(DISTINCT format('%s (%s)', c.class_name, c.source), ', ')
               FILTER (WHERE r.ingest_run_id IS NULL)
    INTO   releases, uncovered
    FROM   class_runs cr
    JOIN   drugref.substance_class c USING (class_uuid)
    LEFT JOIN drugref.ingest_run r ON r.ingest_run_id = cr.ingest_run;

    IF uncovered IS NOT NULL THEN
        RAISE EXCEPTION USING ERRCODE = 'LG004', MESSAGE = format(
            'no finished ingest run to record this acknowledgement against for: %s. '
            'Ingest that source, or state the release by hand with drugref curate '
            'acknowledge-departure --reviewed-against', uncovered);
    END IF;
    RETURN releases;
END;
$$ LANGUAGE plpgsql STABLE;

COMMENT ON FUNCTION drugref.departure_reviewed_against(text, bigint) IS
    'The ''SOURCE release'' list a GUI departure acknowledgement is recorded against: '
    'the runs holding the ruling''s classes'' current memberships, or a memberless '
    'class''s source''s latest finished run. Raises LG004 naming every class that has '
    'neither, so the list always covers the whole ruling (db/087, #283; db/102, #292).';

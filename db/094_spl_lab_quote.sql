-- db/094 -- drug effects on laboratory values: quote windows (#294).
--
-- THE ONLY PROSE the lab-effect ingest stores, admitted under the same determination
-- as db/051's (issue 154, owner 2026-08-24: bundle a QUOTED WINDOW only) and spent by
-- the same rule (spl_quote.quotes_for): +/-60 characters around the FIRST occurrence
-- of each distinct READING (term, direction, role, co-medication), in document order,
-- merged, to 25% of the wording's characters. Which spans feed the rule, and why the
-- reading and not the term, is spl_lab_quote's docstring.
--
-- ITS OWN TABLE AND ITS OWN TRIGGER (design spec 6.4; owner-scoped 2026-11-28): db/051's
-- spl_wording_quote_budget names spl_wording, so it cannot see this table's
-- denominator. Copied, not generalised: the two budgets share no rows, and a shared
-- function would make a change to one a change to both.
--
-- ONE RULE MORE THAN db/051's: NO QUOTE FOR A WORDING ANY LABEL CARRIES IN ITS
-- drug_interactions SECTION. Wordings are de-duplicated across sections, and the DDI
-- ingest already quotes interactions sections up to 25%; two quote tables on one
-- wording could together publish 50% of it. The rule is checked against this run's
-- own spl_lab_label_section rows, so it needs nothing from the DDI ingest.

-- ============================================================================
-- 1. spl_lab_wording_quote
-- ============================================================================
CREATE TABLE IF NOT EXISTS drugref.spl_lab_wording_quote (
    ingest_run bigint   NOT NULL REFERENCES drugref.ingest_run(ingest_run_id),
    source     text     NOT NULL CONSTRAINT spl_lab_wording_quote_source
                                 CHECK (source = 'SPL_LAB'),
    text_key   text     NOT NULL,
    -- Document order, which is also the order the budget was spent in.
    ordinal    smallint NOT NULL,
    char_start integer  NOT NULL,
    char_end   integer  NOT NULL,
    quote_text text     NOT NULL,
    PRIMARY KEY (ingest_run, source, text_key, ordinal),
    FOREIGN KEY (ingest_run, source, text_key)
        REFERENCES drugref.spl_lab_wording (ingest_run, source, text_key),
    CONSTRAINT spl_lab_wording_quote_span
        CHECK (char_start >= 0 AND char_end > char_start),
    -- The stored text is exactly as long as its offsets claim (db/051's reason: a
    -- writer cutting the RAW text while offsetting the NORMALISED one lands here).
    CONSTRAINT spl_lab_wording_quote_length
        CHECK (length(quote_text) = char_end - char_start)
);

COMMENT ON TABLE drugref.spl_lab_wording_quote IS
    'THE ONLY PROSE the lab-effect ingest stores (#294): +/-60 characters around the '
    'FIRST occurrence of each distinct reading (term, direction, role, co-medication; '
    'not_an_effect readings excluded), '
    'in DOCUMENT order, to a hard budget of 25% of the wording''s characters, under the '
    'owner''s issue-154 determination. NEVER for a wording any label carries in its '
    'drug_interactions section (the DDI ingest quotes those). Both rules are enforced by '
    'a deferred constraint trigger, not by convention.';

-- ============================================================================
-- 2. The budget, as a DEFERRED CONSTRAINT TRIGGER (db/051 section 5's, plus (d))
-- ============================================================================
-- Deferred, because the writer COPYs windows and the label sections in one
-- transaction and the rules are properties of the final state. It checks:
--   (a) the summed window length does not exceed ceil(0.25 * char_count);
--   (b) no two windows of one wording overlap, so (a)'s sum IS the distinct
--       characters stored;
--   (c) no window ends past the wording;
--   (d) no label of the run carries the wording in its drug_interactions section.
CREATE OR REPLACE FUNCTION drugref.spl_lab_wording_quote_budget()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    wording_length integer;
    allowed        integer;
    spent          integer;
    -- Not `overlaps`: a reserved word (db/051's comment).
    overlap_pairs  integer;
    over_end       integer;
BEGIN
    SELECT w.char_count INTO wording_length
      FROM drugref.spl_lab_wording w
     WHERE w.ingest_run = NEW.ingest_run
       AND w.source     = NEW.source
       AND w.text_key   = NEW.text_key;

    -- The foreign key guarantees it; checked anyway, because a NULL here would make
    -- every comparison below NULL and pass the whole budget silently.
    IF wording_length IS NULL THEN
        RAISE EXCEPTION
            'spl_lab_wording_quote: no spl_lab_wording row for text_key % in run %',
            NEW.text_key, NEW.ingest_run;
    END IF;

    IF EXISTS (SELECT 1 FROM drugref.spl_lab_label_section ls
                WHERE ls.ingest_run = NEW.ingest_run
                  AND ls.source     = NEW.source
                  AND ls.text_key   = NEW.text_key
                  AND ls.section    = 'drug_interactions') THEN
        RAISE EXCEPTION
            'spl_lab_wording_quote: text_key % is carried in a drug_interactions '
            'section, which the DDI ingest already quotes up to 25%%; two quote tables '
            'on one wording could publish 50%% of it', NEW.text_key;
    END IF;

    -- ceil, not floor: spl_quote.quote_budget's identical expression (a test reads
    -- this source and compares).
    allowed := ceil(0.25 * wording_length);

    SELECT coalesce(sum(q.char_end - q.char_start), 0),
           count(*) FILTER (WHERE q.char_end > wording_length)
      INTO spent, over_end
      FROM drugref.spl_lab_wording_quote q
     WHERE q.ingest_run = NEW.ingest_run
       AND q.source     = NEW.source
       AND q.text_key   = NEW.text_key;

    IF over_end > 0 THEN
        RAISE EXCEPTION
            'spl_lab_wording_quote: % window(s) for text_key % end past the '
            'wording''s % characters', over_end, NEW.text_key, wording_length;
    END IF;

    SELECT count(*) INTO overlap_pairs
      FROM drugref.spl_lab_wording_quote a
      JOIN drugref.spl_lab_wording_quote b
        ON  b.ingest_run = a.ingest_run
       AND  b.source     = a.source
       AND  b.text_key   = a.text_key
       AND  b.ordinal    > a.ordinal
       AND  b.char_start < a.char_end
       AND  a.char_start < b.char_end
     WHERE a.ingest_run = NEW.ingest_run
       AND a.source     = NEW.source
       AND a.text_key   = NEW.text_key;

    IF overlap_pairs > 0 THEN
        RAISE EXCEPTION
            'spl_lab_wording_quote: % overlapping window pair(s) for text_key %; '
            'merge windows before storage', overlap_pairs, NEW.text_key;
    END IF;

    IF spent > allowed THEN
        RAISE EXCEPTION
            'spl_lab_wording_quote: % characters stored for text_key %, over the '
            'budget of % (25%% of %)', spent, NEW.text_key, allowed, wording_length;
    END IF;

    RETURN NULL;
END;
$$;

COMMENT ON FUNCTION drugref.spl_lab_wording_quote_budget() IS
    'Enforces the issue-154 quoted-window determination on spl_lab_wording_quote: per '
    'wording, summed windows <= ceil(0.25 * char_count), no overlap, none past the end, '
    'and no quote at all for a wording carried in a drug_interactions section. DEFERRED.';

DROP TRIGGER IF EXISTS spl_lab_wording_quote_within_budget
    ON drugref.spl_lab_wording_quote;
CREATE CONSTRAINT TRIGGER spl_lab_wording_quote_within_budget
    AFTER INSERT OR UPDATE ON drugref.spl_lab_wording_quote
    DEFERRABLE INITIALLY DEFERRED
    FOR EACH ROW EXECUTE FUNCTION drugref.spl_lab_wording_quote_budget();

-- ============================================================================
-- 3. lab_effect_label_evidence gains the window containing each span
-- ============================================================================
-- db/092's definition verbatim, plus two columns APPENDED (CREATE OR REPLACE VIEW may
-- only add columns at the end): the window containing the occurrence's span, and
-- where it starts, so a reader can find the span inside it (char_start - quote_start).
-- Windows of one wording never overlap (the trigger's rule b), so at most one
-- contains a span. NULL = no window covers it: a later occurrence of an
-- already-quoted term, a span the budget skipped, or a drug_interactions wording.
CREATE OR REPLACE VIEW drugref.lab_effect_label_evidence AS
SELECT s.moiety_uuid      AS subject_moiety,
       s.set_id,
       s.version,
       ls.section,
       sec.section_rank,
       o.text_key,
       o.char_start,
       o.char_end,
       o.term_id,
       t.analyte_code,
       o.direction_read   AS direction,
       t.via_pathway,
       o.role_read,
       o.role_rule,
       CASE WHEN o.co_medication_moiety_uuid IS NOT NULL THEN 'moiety'
            WHEN o.co_medication_class_uuid  IS NOT NULL THEN 'class'
            ELSE 'none' END AS co_medication_kind,
       COALESCE(o.co_medication_moiety_uuid, o.co_medication_class_uuid,
                '00000000-0000-0000-0000-000000000000'::uuid) AS co_medication_uuid,
       o.ingest_run,
       q.quote_text,
       q.char_start       AS quote_start
FROM   drugref.spl_lab_label_subject s
JOIN   drugref.spl_lab_label_section ls
       ON ls.ingest_run = s.ingest_run AND ls.source = s.source
      AND ls.set_id = s.set_id AND ls.version = s.version
JOIN   drugref.lab_effect_section sec ON sec.section = ls.section
JOIN   drugref.spl_lab_effect_occurrence o
       ON o.ingest_run = ls.ingest_run AND o.source = ls.source
      AND o.text_key = ls.text_key
JOIN   drugref.lab_effect_term t ON t.term_id = o.term_id
LEFT JOIN drugref.spl_lab_wording_quote q
       ON q.ingest_run = o.ingest_run AND q.source = o.source
      AND q.text_key = o.text_key
      AND q.char_start <= o.char_start AND q.char_end >= o.char_end
WHERE  s.moiety_uuid IS NOT NULL;

COMMENT ON VIEW drugref.lab_effect_label_evidence IS
    'EVIDENCE GRAIN -- one row per (subject drug, label occurrence of a lab-effect term); '
    'count(*) is NOT a statement count, read lab_effect_label_statement. What a '
    'clinician''s "why" link reads: set_id, version, section, the term, the rule that '
    'fired, and quote_text, the stored window containing the span (NULL when none does; '
    'the span starts char_start - quote_start characters into it). Includes '
    'not_an_effect readings. MACHINE-READ, NOT CONFIRMED (#294).';

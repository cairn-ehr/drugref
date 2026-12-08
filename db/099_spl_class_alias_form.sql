-- db/099 -- a class mention may match through a hand-kept ALIAS (#304).
--
-- Labels write "NSAIDs", "ACE inhibitors", "ARBs", "SSRIs"; the class keys derived
-- from stored names ('stored', 'number', 'label_order') never produce them.
-- `spl_class_vocab.CLASS_ALIASES` maps each such spelling to the phrase it spells
-- out, and the alias reaches every class that phrase matches whole. Its rows say
-- so with match_form 'alias', the fourth value of spl_match.MATCH_FORMS (pinned by
-- tests/test_spl_class_schema.py). A reviewer weighs an alias match as a spelling
-- drugref chose, not one the source published.
-- Idempotent: the constraint is dropped if present, then re-added.

ALTER TABLE drugref.spl_class_occurrence
    DROP CONSTRAINT IF EXISTS spl_class_occurrence_match_form;
ALTER TABLE drugref.spl_class_occurrence
    ADD CONSTRAINT spl_class_occurrence_match_form
        CHECK (match_form IN ('stored', 'number', 'label_order', 'alias'));

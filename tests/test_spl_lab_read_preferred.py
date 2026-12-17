"""The lab-effect CO-MEDICATION reader: a class stored on several axes (#356).

Pure. A label's "ACE inhibitors" folds onto three stored classes (MeSH, MED-RT
EPC, MED-RT MoA), so the span is ambiguous and the reader read no co-medication
from it: "hyperkalemia in patients receiving ACE inhibitors" had no partner.

Owner's ruling (2026-12-17), for ACE inhibitors, MAOIs and PPIs only: the phrase
reaches the MeSH class (`spl_lab_comed.PREFERRED_CLASSES`). Its member list
holds the non-US drugs (moclobemide, cilazapril, zofenopril); the MoA lists are
wrong for this purpose (MAOI [MoA] holds the amphetamines).

Every sentence is constructed.
"""
from drugref.ingest import spl_lab_comed
from drugref.ingest import spl_lab_read as r
from drugref.ingest import spl_match
from tests.test_spl_lab_read import DIRECTIONS

WARFARIN = "u-warfarin"
ACE_MESH, ACE_EPC, ACE_MOA = "c-ace-mesh", "c-ace-epc", "c-ace-moa"
VOCAB = spl_match.build_vocabulary([spl_match.Entry(
    kind=spl_match.KIND_MOIETY, key="warfarin", display="warfarin",
    moiety_uuid=WARFARIN)])
CLASS_VOCAB = spl_match.build_vocabulary([
    spl_match.Entry(kind=spl_match.KIND_CLASS, key=key, display=display,
                    class_uuid=uuid)
    for key, display, uuid in (
        ("ACE inhibitors", "Angiotensin-Converting Enzyme Inhibitors", ACE_MESH),
        ("ACE inhibitors", "ACE Inhibitor [EPC]", ACE_EPC),
        ("ACE inhibitors", "ACE Inhibitors [MoA]", ACE_MOA),
        # shared by two classes, neither preferred
        ("anticoagulants", "Anticoagulants", "c-a1"),
        ("anticoagulants", "Anticoagulant [EPC]", "c-a2"))])
PREFERRED = frozenset({ACE_MESH})
SENTENCE = "Hyperkalemia may occur in patients receiving ACE inhibitors."


def _read(text, **kw):
    return r.read_wording(text, directions=DIRECTIONS, vocab=VOCAB,
                          class_vocab=CLASS_VOCAB, **kw)[-1]


def test_a_class_shared_by_three_axes_is_read_as_its_preferred_class():
    assert _read(SENTENCE, preferred_classes=PREFERRED
                 ).co_medication_class_uuid == ACE_MESH


def test_without_a_preference_a_shared_class_is_still_skipped():
    """The matcher's rule stands: ambiguity is unresolved, never "pick the
    first". Only a class named in `preferred_classes` settles it."""
    assert _read(SENTENCE).co_medication_class_uuid is None
    reading = _read("Bleeding may occur in patients receiving anticoagulants or "
                    "warfarin.", preferred_classes=PREFERRED)
    assert reading.co_medication_moiety_uuid == WARFARIN


def test_two_preferred_classes_on_one_span_settle_nothing():
    reading = _read(SENTENCE, preferred_classes=frozenset({ACE_MESH, ACE_EPC}))
    assert reading.co_medication_class_uuid is None


def test_a_shared_class_is_the_labels_own_when_any_of_its_classes_is():
    """The label's drug may sit in the EPC class and not in the MeSH one
    (moexiprilat does). The phrase still names the label's own class, so it is
    skipped and counted, under the name of the class that would have been read."""
    reading = _read(SENTENCE, preferred_classes=PREFERRED,
                    own_classes=frozenset({ACE_EPC}))
    assert reading.co_medication_class_uuid is None
    assert reading.own_class_skipped == "Angiotensin-Converting Enzyme Inhibitors"
    other = _read("Hyperkalemia may occur when used with other ACE inhibitors.",
                  preferred_classes=PREFERRED, own_classes=frozenset({ACE_EPC}))
    assert other.co_medication_class_uuid == ACE_MESH


def test_the_preferred_classes_are_found_by_source_and_name():
    """`preferred_classes` picks the listed (source, name) rows out of
    `substance_class` and names the ones it did not find, so a renamed class is
    reported instead of silently going back to "ambiguous"."""
    rows = [("c-1", "MeSH", "Angiotensin-Converting Enzyme Inhibitors"),
            ("c-2", "MED-RT", "Angiotensin-converting Enzyme Inhibitors [MoA]"),
            ("c-3", "MeSH", "Proton Pump Inhibitors"),
            ("c-4", "MeSH", "Anticoagulants")]
    found, missing = spl_lab_comed.preferred_classes(rows)
    assert found == frozenset({"c-1", "c-3"})
    assert missing == [("MeSH", "Monoamine Oxidase Inhibitors")]

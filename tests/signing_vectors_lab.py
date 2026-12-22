# tests/signing_vectors_lab.py
"""The lab-effect cases of tests/fixtures/signing_vectors.json.

Moved out of tests/make_signing_vectors.py (which calls `lab_effect_cases`) when the
`curated_lab_effect/v2` cases of issue 394 would have taken that file past the size
cap. The v1 cases are the lines that stood there, unchanged; the fixture's bytes for
them did not move.
"""


import hashlib

# The member snapshot the three CLASS v2 cases sign (issue 394): two drugs, listed
# here UNSORTED so the sort in `reach_digest()` is exercised.
SNAPSHOT_MEMBERS = ("c4e81f27-6a39-5d02-8b75-1f9e3a6d0c48",
                    "2a7c5e90-4d13-5f68-9b21-7e0c8d3f5a16")


def reach_digest(members) -> str:
    """What db/104's view computes for a class ruling's member snapshot: SHA-256 (hex)
    of the member UUIDs, sorted and comma-joined; an empty snapshot digests ''."""
    return hashlib.sha256(",".join(sorted(members)).encode()).hexdigest()


def _v2(fields: list, digest: str | None) -> list:
    """A v1 case's fields in v2 order: `reach_members_sha256` goes before the two
    attestation fields. `digest` is None for a drug ruling (it has no snapshot)."""
    return fields[:-2] + [["reach_members_sha256", digest]] + fields[-2:]


def lab_effect_cases(fp: str) -> list[dict]:
    """Every `curated_lab_effect` case, v1 first; `fp` is the test key's fingerprint."""
    lab_effect_fields = [
        # THE LAB-EFFECT case (db/090, #294). A MOIETY subject with a co-medication
        # MOIETY (amiodarone raises the INR with warfarin present), so of the four
        # subject/co-medication FK columns two are set; the generated co_medication_kind
        # and co_medication_uuid are signed like any field. The onset integers render
        # as strings ("3", "14"), as every signed value does; method is NULL.
        ["subject_class_uuid", None],
        ["subject_moiety_uuid", "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25"],
        ["analyte_code", "inr"],
        ["direction", "high"],
        ["role", "causes"],
        ["co_medication_moiety_uuid", "e2c47a90-5b18-5d3f-8a61-9d0b3f6e7c14"],
        ["co_medication_class_uuid", None],
        ["subject_kind", "moiety"],
        ["subject_uuid", "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25"],
        ["co_medication_kind", "moiety"],
        ["co_medication_uuid", "e2c47a90-5b18-5d3f-8a61-9d0b3f6e7c14"],
        ["verdict", "holds"],
        ["onset_min_days", "3"],
        ["onset_max_days", "14"],
        ["method", None],
        ["question_uuid", None],
        ["source", "DRUGREF"],
        ["reviewed_by", "a lab-effect curator"],
        ["reviewed_against", "amiodarone label, drug interactions, 2026-08"],
        ["reviewed_at", "2026-11-27T09:30:00.000000Z"],
        ["signer_key_fingerprint", fp],
        ["signed_at", "2026-11-27T09:31:12.500000Z"],
    ]
    lab_effect_no_comed_fields = [
        # The NULL-HEAVY lab-effect case (#294): no co-medication, no onset, no method,
        # no question. The generated key columns then read co_medication_kind "none" and
        # the NIL UUID (not NULL), and the two onset integers are NULL ("N"), so a
        # reimplementation sees every NULL/nil rendering of a lab-effect row at once.
        ["subject_class_uuid", None],
        ["subject_moiety_uuid", "8d1f6a43-7c20-5b9e-a4d5-0e3b7c92f168"],
        ["analyte_code", "potassium"],
        ["direction", "high"],
        ["role", "more_dangerous"],
        ["co_medication_moiety_uuid", None],
        ["co_medication_class_uuid", None],
        ["subject_kind", "moiety"],
        ["subject_uuid", "8d1f6a43-7c20-5b9e-a4d5-0e3b7c92f168"],
        ["co_medication_kind", "none"],
        ["co_medication_uuid", "00000000-0000-0000-0000-000000000000"],
        ["verdict", "holds"],
        ["onset_min_days", None],
        ["onset_max_days", None],
        ["method", None],
        ["question_uuid", None],
        ["source", "DRUGREF"],
        ["reviewed_by", "a lab-effect curator"],
        ["reviewed_against", "spironolactone label, warnings, 2026-09"],
        ["reviewed_at", "2026-11-28T14:05:09.250000Z"],
        ["signer_key_fingerprint", fp],
        ["signed_at", "2026-11-28T14:06:00.000000Z"],
    ]
    lab_effect_class_fields = [
        ["subject_class_uuid", "5c0a7e13-9b42-5d86-a1f7-3e8d2b4c6091"],
        ["subject_moiety_uuid", None],
        ["analyte_code", "potassium"],
        ["direction", "high"],
        ["role", "causes"],
        ["co_medication_moiety_uuid", None],
        ["co_medication_class_uuid", "7e2b9d40-1a63-5c58-b0f4-8d5a3c7e1296"],
        ["subject_kind", "class"],
        ["subject_uuid", "5c0a7e13-9b42-5d86-a1f7-3e8d2b4c6091"],
        ["co_medication_kind", "class"],
        ["co_medication_uuid", "7e2b9d40-1a63-5c58-b0f4-8d5a3c7e1296"],
        ["verdict", "holds"],
        ["onset_min_days", None],
        ["onset_max_days", None],
        ["method", None],
        ["question_uuid", None],
        ["source", "DRUGREF"],
        ["reviewed_by", "a lab-effect curator"],
        ["reviewed_against", "class member labels, warnings, 2026-11"],
        ["reviewed_at", "2026-11-29T08:15:00.000000Z"],
        ["signer_key_fingerprint", fp],
        ["signed_at", "2026-11-29T08:16:30.000000Z"],
    ]
    lab_effect_class_withdrawn_fields = [
        ["subject_class_uuid", "5c0a7e13-9b42-5d86-a1f7-3e8d2b4c6091"],
        ["subject_moiety_uuid", None],
        ["analyte_code", "potassium"],
        ["direction", "high"],
        ["role", "causes"],
        ["co_medication_moiety_uuid", None],
        ["co_medication_class_uuid", None],
        ["subject_kind", "class"],
        ["subject_uuid", "5c0a7e13-9b42-5d86-a1f7-3e8d2b4c6091"],
        ["co_medication_kind", "none"],
        ["co_medication_uuid", "00000000-0000-0000-0000-000000000000"],
        ["verdict", "withdrawn"],
        ["onset_min_days", None],
        ["onset_max_days", None],
        ["method", None],
        ["question_uuid", None],
        ["source", "DRUGREF"],
        ["reviewed_by", "a lab-effect curator"],
        ["reviewed_against", "ruling taken back, 2026-11"],
        ["reviewed_at", "2026-11-30T10:20:00.000000Z"],
        ["signer_key_fingerprint", fp],
        ["signed_at", "2026-11-30T10:21:15.500000Z"],
    ]
    # A CLASS "does not hold" (issue 321): the verdict that, on all four roles, gives the
    # members in the ruling's reach snapshot "no effect". The snapshot itself is not
    # signed this round (design 2026-12-19 section 7, call 6); the row is signed like any
    # class ruling, and the Rust service must reproduce these bytes. Built from the
    # withdrawal's fields (same class, no co-medication) with these values replaced, so
    # the field order stays the frozen one; the published case lists every field.
    class_no_values = {
        "role": "monitoring",
        "verdict": "does_not_hold",
        "reviewed_against": "class member labels, warnings, 2026-12",
        "reviewed_at": "2026-12-19T09:30:00.000000Z",
        "signed_at": "2026-12-19T09:31:45.750000Z",
    }
    lab_effect_class_no_fields = [
        [name, class_no_values.get(name, value)]
        for name, value in lab_effect_class_withdrawn_fields
    ]
    return [
        {
            "name": "a MOIETY lab-effect ruling with a co-medication and an onset",
            "context": "curated_lab_effect/v1",
            "fields": lab_effect_fields,
        },
        {
            "name": "a MOIETY lab-effect ruling with no co-medication, onset, method or question",
            "context": "curated_lab_effect/v1",
            "fields": lab_effect_no_comed_fields,
        },
        {
            "name": "a CLASS lab-effect holds ruling with a class co-medication and no question",
            "context": "curated_lab_effect/v1",
            "fields": lab_effect_class_fields,
        },
        {
            "name": "a CLASS lab-effect withdrawal",
            "context": "curated_lab_effect/v1",
            "fields": lab_effect_class_withdrawn_fields,
        },
        {
            "name": "a CLASS lab-effect does_not_hold ruling",
            "context": "curated_lab_effect/v1",
            "fields": lab_effect_class_no_fields,
        },
        # ---- curated_lab_effect/v2 (db/104, issue 394): the same rows with
        # `reach_members_sha256`, so a reimplementation can compare the two versions
        # field by field. A drug ruling signs NULL; "holds" and "does not hold" sign
        # the digest of SNAPSHOT_MEMBERS; the withdrawal signs an EMPTY snapshot's
        # digest, which is not NULL.
        {
            "name": "v2: a MOIETY lab-effect ruling signs no member list",
            "context": "curated_lab_effect/v2",
            "fields": _v2(lab_effect_no_comed_fields, None),
        },
        {
            "name": "v2: a CLASS lab-effect holds ruling signs its two members",
            "context": "curated_lab_effect/v2",
            "fields": _v2(lab_effect_class_fields, reach_digest(SNAPSHOT_MEMBERS)),
        },
        {
            "name": "v2: a CLASS lab-effect does_not_hold ruling signs its two members",
            "context": "curated_lab_effect/v2",
            "fields": _v2(lab_effect_class_no_fields, reach_digest(SNAPSHOT_MEMBERS)),
        },
        {
            "name": "v2: a CLASS lab-effect withdrawal signs an empty member list",
            "context": "curated_lab_effect/v2",
            "fields": _v2(lab_effect_class_withdrawn_fields, reach_digest(())),
        },
    ]

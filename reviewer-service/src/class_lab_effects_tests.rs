//! Live (`#[ignore]`) tests for `class_lab_effects`: each seeds its own fresh class.

use crate::class_lab_effect_members::reaching_class_rulings;
use crate::class_lab_effect_write::create_class;
use crate::class_lab_effect_write_tests::holds;
use crate::class_lab_effects::{digest_of, load_class, members_of, search};
use crate::lab_effects::label_release_of;
use crate::live_class_seed::{
    insert_class, insert_label, insert_membership, insert_moiety, insert_ruling, insert_ruling_as,
    seed_class, supersede_ruling, ClassSeed,
};
use axum::http::StatusCode;
use reviewer_domain::{
    ClassLabEffectRecord, ClassMemberEvidence, LabEffectDirection, LabEffectRole, LabEffectVerdict,
    MemberState,
};
use sqlx::{postgres::PgPoolOptions, PgPool};
use uuid::Uuid;

/// Connect to the migrated live test database (the class write tests share it).
pub(crate) async fn pool() -> PgPool {
    let url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .expect("class lab-effect test database")
}

/// The membership digest of a class, as its record shows it (the write tests share it).
pub(crate) async fn digest(pool: &PgPool, class_uuid: Uuid) -> String {
    let mut connection = pool.acquire().await.expect("connection");
    let members = members_of(&mut connection, class_uuid)
        .await
        .expect("members");
    digest_of(&mut connection, &members).await.expect("digest")
}

/// The seeded class's potassium record.
async fn record(pool: &PgPool, seed: &ClassSeed) -> ClassLabEffectRecord {
    load_class(pool, seed.class_uuid, Some(seed.analyte_code))
        .await
        .expect("class record")
}

/// The record's row for one member.
fn member(record: &ClassLabEffectRecord, moiety_uuid: Uuid) -> &ClassMemberEvidence {
    record
        .members
        .iter()
        .find(|m| m.moiety_uuid == moiety_uuid)
        .expect("member row")
}

/// Search finds the class with its member count (subclass members included) and skips
/// a namesake class with no member.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_search_lists_classes_with_members_and_counts() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let found = search(&pool, &format!("  {}  ", seed.class_name.to_uppercase()))
        .await
        .expect("search");
    assert!(!found.truncated);
    let class = found
        .classes
        .iter()
        .find(|c| c.class_uuid == seed.class_uuid)
        .expect("seeded class listed");
    assert_eq!(class.member_count, 4);
    assert_eq!(class.source, "MED-RT");
    assert_eq!(class.concept_type.as_deref(), Some("EPC"));
    let sub = found
        .classes
        .iter()
        .find(|c| c.class_uuid == seed.subclass_uuid)
        .expect("subclass listed");
    assert_eq!(sub.member_count, 2);
    assert!(found
        .classes
        .iter()
        .all(|c| c.class_uuid != seed.empty_class_uuid));
    // Most members first.
    assert_eq!(found.classes[0].class_uuid, seed.class_uuid);
    let short = search(&pool, " a ").await.expect_err("too short");
    assert_eq!(short.status(), StatusCode::BAD_REQUEST);
}

/// A class that lost every member stays findable while a ruling of its own still stands,
/// so the ruling can be taken back before members return and it applies again (#322).
/// Once withdrawn, nothing stands and the class is skipped like any memberless one.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_search_lists_a_memberless_class_with_a_standing_ruling() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let class = (Some(seed.empty_class_uuid), None);
    let ruling = insert_ruling(&pool, class, "potassium", "holds").await;
    let found = search(&pool, &seed.class_name).await.expect("search");
    let listed = found
        .classes
        .iter()
        .find(|c| c.class_uuid == seed.empty_class_uuid)
        .expect("memberless class with a ruling listed");
    assert_eq!(listed.member_count, 0);
    // It opens on the ruling's analyte, not on the picker's first (creatinine).
    let opened = load_class(&pool, seed.empty_class_uuid, None).await;
    assert_eq!(opened.expect("record").analyte_code, "potassium");
    supersede_ruling(&pool, class, "potassium", ruling, "withdrawn").await;
    let found = search(&pool, &seed.class_name).await.expect("search");
    assert!(found
        .classes
        .iter()
        .all(|c| c.class_uuid != seed.empty_class_uuid));
}

/// `%`, `_` and `\` are literal text, not LIKE wildcards.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_search_escapes_wildcards() {
    let pool = pool().await;
    seed_class(&pool).await;
    let error = search(&pool, "%").await.expect_err("one character");
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
    for q in ["%%", "__", "%_", "\\%"] {
        let found = search(&pool, q).await.expect("search");
        assert!(
            found.classes.iter().all(|c| c.class_name.contains(q)),
            "{q} matched a name without it"
        );
    }
}

/// Each member's state, readings and question link, each member listed once.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_member_states() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let record = record(&pool, &seed).await;
    assert_eq!(
        record.target_key,
        format!("LABCLASS:{}:potassium", seed.class_uuid)
    );
    assert_eq!(record.class_name, seed.class_name);
    assert_eq!(record.analyte_name, "Potassium");
    assert_eq!(record.member_count, 4);
    assert_eq!(record.members.len(), 4);
    assert!(record.rulings.is_empty());
    // Only the reading's run is cited: the `not_an_effect` label's run is no reading.
    assert_eq!(
        record.next_reviewed_against.as_deref(),
        Some(seed.release.as_str())
    );
    assert!(!record
        .next_reviewed_against
        .iter()
        .any(|r| r.contains(&seed.not_an_effect_release)));
    // The write path's citation (over its once-read member array) agrees with the record.
    let mut connection = pool.acquire().await.expect("connection");
    let members = members_of(&mut connection, seed.class_uuid)
        .await
        .expect("members");
    let release = label_release_of(&mut connection, &members, seed.analyte_code).await;
    assert_eq!(release.expect("release"), record.next_reviewed_against);
    // Members with readings first.
    assert_eq!(record.members[0].moiety_uuid, seed.reading_member);
    let reading = member(&record, seed.reading_member);
    assert_eq!(reading.state, MemberState::HasReadings);
    assert_eq!(reading.readings.len(), 1);
    assert_eq!(reading.readings[0].direction, LabEffectDirection::High);
    assert_eq!(reading.readings[0].role_read, "causes");
    assert_eq!(reading.readings[0].label_count, 1);
    assert_eq!(reading.readings[0].strongest_section, "warnings");
    assert_eq!(
        reading.drug_target_key,
        Some(format!("LABEFFECT:{}:potassium", seed.reading_member))
    );
    for (moiety, state) in [
        (seed.silent_member, MemberState::LabelsReadNothingFound),
        (seed.both_paths_member, MemberState::LabelsReadNothingFound),
        (seed.unread_member, MemberState::NoLabelRead),
    ] {
        let row = member(&record, moiety);
        assert_eq!(row.state, state, "{moiety}");
        assert!(row.readings.is_empty());
        assert_eq!(row.drug_target_key, None);
    }
    // All seven analytes are offered; the silent member's sodium reading counts there.
    assert_eq!(record.analytes.len(), 7);
    let count = |code: &str| {
        record
            .analytes
            .iter()
            .find(|a| a.analyte_code == code)
            .expect("analyte")
            .members_with_readings
    };
    assert_eq!(
        (count("potassium"), count("sodium"), count("inr")),
        (1, 1, 0)
    );
}

/// The record's digest is the members' digest, and a new member changes it.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_digest_matches_membership() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let before = record(&pool, &seed).await;
    assert_eq!(before.reach_digest, digest(&pool, seed.class_uuid).await);
    let fifth = insert_moiety(&pool, seed.run_id, &format!("{}-e-fifth", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, fifth, seed.class_uuid).await;
    let after = record(&pool, &seed).await;
    assert_eq!(after.member_count, 5);
    assert_ne!(after.reach_digest, before.reach_digest);
    assert_eq!(after.reach_digest, digest(&pool, seed.class_uuid).await);
}

/// Another class's live `holds` reaching a member is listed on that member; the record's
/// own class ruling is in `rulings`, never in `other_class_rulings`; a superseded (here
/// withdrawn) class ruling is gone; the member's own `does_not_hold` on the same key
/// carves it out.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_lists_other_class_rulings() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let analyte = seed.analyte_code;
    let other = insert_class(&pool, seed.run_id, &format!("{}-other", seed.class_name)).await;
    let gone = insert_class(&pool, seed.run_id, &format!("{}-gone", seed.class_name)).await;
    for class in [other, gone] {
        insert_membership(&pool, seed.run_id, seed.reading_member, class).await;
    }
    let other_ruling = insert_ruling(&pool, (Some(other), None), analyte, "holds").await;
    let own_ruling = insert_ruling(&pool, (Some(seed.class_uuid), None), analyte, "holds").await;
    let gone_ruling = insert_ruling(&pool, (Some(gone), None), analyte, "holds").await;
    supersede_ruling(&pool, (Some(gone), None), analyte, gone_ruling, "withdrawn").await;
    let record = record(&pool, &seed).await;
    assert_eq!(record.rulings.len(), 1);
    assert_eq!(record.rulings[0].revision_id, own_ruling);
    let reading = member(&record, seed.reading_member);
    assert_eq!(reading.other_class_rulings.len(), 1, "only the live holds");
    let ruling = &reading.other_class_rulings[0];
    assert_eq!(
        (ruling.revision_id, ruling.class_uuid),
        (other_ruling, other)
    );
    assert!(!ruling.carved_out);
    assert!(member(&record, seed.silent_member)
        .other_class_rulings
        .is_empty());
    // The drug-side helper sees both live classes (own and other), not the withdrawn one.
    let mut connection = pool.acquire().await.expect("connection");
    let reaching = reaching_class_rulings(&mut connection, seed.reading_member, analyte)
        .await
        .expect("reaching");
    assert_eq!(reaching.len(), 2);

    // The member's own does_not_hold on the same direction, role and co-medication.
    insert_ruling(
        &pool,
        (None, Some(seed.reading_member)),
        analyte,
        "does_not_hold",
    )
    .await;
    let record = self::record(&pool, &seed).await;
    let reading = member(&record, seed.reading_member);
    assert!(reading.other_class_rulings[0].carved_out);
    assert_eq!(reading.own_rulings.len(), 1);
}

/// A ruling on a class or analyte that does not exist is a 404, as the record read is,
/// not "reaches no drug" or "no evidence" (#322).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_ruling_on_an_unknown_target_is_not_found() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let unknown_class = holds(&pool, Uuid::new_v4()).await;
    let mut unknown_analyte = holds(&pool, seed.class_uuid).await;
    unknown_analyte.analyte_code = "unobtainium".into();
    for input in [unknown_class, unknown_analyte] {
        let error = create_class(&pool, &input, "tester")
            .await
            .expect_err("unknown target");
        assert_eq!(error.status(), StatusCode::NOT_FOUND);
    }
}

/// An analyte the vocabulary does not know is a 404, as is an unknown class.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_unknown_analyte_is_not_found() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    for (class_uuid, analyte) in [
        (seed.class_uuid, Some("unobtainium")),
        (Uuid::new_v4(), Some("potassium")),
        (Uuid::new_v4(), None),
    ] {
        let error = load_class(&pool, class_uuid, analyte)
            .await
            .expect_err("unknown");
        assert_eq!(error.status(), StatusCode::NOT_FOUND);
    }
    // A known class that reaches no one still has a record, with or without an analyte.
    for analyte in [Some("potassium"), None] {
        let record = load_class(&pool, seed.empty_class_uuid, analyte)
            .await
            .expect("empty class");
        assert_eq!((record.member_count, record.members.len()), (0, 0));
    }
}

/// Asked for no analyte, the record opens on the one most members have a reading on, and
/// everything in it (key, readings, question links) is about that analyte (#322).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_opens_on_the_analyte_with_most_member_readings() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let opened = async || {
        load_class(&pool, seed.class_uuid, None)
            .await
            .expect("class record")
    };
    // One member each on potassium and sodium: the tie goes to the picker's first.
    let tied = opened().await;
    assert_eq!(tied.analyte_code, "potassium");
    assert_eq!(
        member(&tied, seed.reading_member).drug_target_key,
        Some(format!("LABEFFECT:{}:potassium", seed.reading_member))
    );

    // A second member whose label names sodium tips it.
    let fifth = insert_moiety(&pool, seed.run_id, &format!("{}-e-fifth", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, fifth, seed.class_uuid).await;
    let mut connection = pool.acquire().await.expect("connection");
    let sodium_low = ("hyponatremia", "low", "causes");
    insert_label(&mut connection, seed.run_id, fifth, sodium_low).await;
    let record = opened().await;
    assert_eq!(
        record.target_key,
        format!("LABCLASS:{}:sodium", seed.class_uuid)
    );
    let with_readings: Vec<_> = record
        .members
        .iter()
        .filter(|m| m.state == MemberState::HasReadings)
        .map(|m| m.moiety_uuid)
        .collect();
    assert_eq!(with_readings, [seed.silent_member, fifth]);
}

/// #311: the drug panel's record lists the live class `holds` rulings that reach the drug
/// on its analyte (naming the class and its source), and marks one carved out once the
/// drug's own `does_not_hold` sits on the same direction, role and co-medication.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_drug_record_lists_reaching_class_rulings() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let key = format!("LABEFFECT:{}:{}", seed.reading_member, seed.analyte_code);
    let before = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert!(before.class_rulings.is_empty());

    let ruling = insert_ruling(
        &pool,
        (Some(seed.class_uuid), None),
        seed.analyte_code,
        "holds",
    )
    .await;
    let record = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert_eq!(record.class_rulings.len(), 1);
    let class = &record.class_rulings[0];
    assert_eq!(
        (
            class.revision_id,
            class.class_uuid,
            class.class_name.as_str()
        ),
        (ruling, seed.class_uuid, seed.class_name.as_str())
    );
    assert_eq!(class.class_source, "MED-RT");
    assert_eq!(class.direction, LabEffectDirection::High);
    assert!(!class.carved_out);

    insert_ruling(
        &pool,
        (None, Some(seed.reading_member)),
        seed.analyte_code,
        "does_not_hold",
    )
    .await;
    let record = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert!(
        record.class_rulings[0].carved_out,
        "own does_not_hold carves it out"
    );
}

/// The service's own copy of db/092 rule 3's carve-out: only the drug's LIVE
/// `does_not_hold` on the SAME direction, role and co-medication carves it out of a class
/// ruling. One on another role does not, and neither does one that was since superseded;
/// the class record lists the drug's live rulings only (the preview's "carved out" mark
/// is computed from them).
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_carve_out_needs_a_live_does_not_hold_on_the_same_key() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let analyte = seed.analyte_code;
    let drug = (None, Some(seed.reading_member));
    let key = format!("LABEFFECT:{}:{analyte}", seed.reading_member);
    insert_ruling(&pool, (Some(seed.class_uuid), None), analyte, "holds").await;

    insert_ruling_as(&pool, drug, analyte, "monitoring", "does_not_hold").await;
    let record = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert!(!record.class_rulings[0].carved_out, "another role");

    let own = insert_ruling(&pool, drug, analyte, "does_not_hold").await;
    let record = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert!(record.class_rulings[0].carved_out, "the same key");

    let held = supersede_ruling(&pool, drug, analyte, own, "holds").await;
    let record = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert!(!record.class_rulings[0].carved_out, "superseded");
    let class_record = self::record(&pool, &seed).await;
    let own_rulings: Vec<_> = member(&class_record, seed.reading_member)
        .own_rulings
        .iter()
        .map(|r| (r.role, r.verdict))
        .collect();
    assert_eq!(
        own_rulings,
        [
            (LabEffectRole::Causes, LabEffectVerdict::Holds),
            (LabEffectRole::Monitoring, LabEffectVerdict::DoesNotHold),
        ]
    );

    // db/096: a withdrawn own ruling states nothing, so the class screen does not list
    // it among the member's own rulings (and it carves nothing out).
    supersede_ruling(&pool, drug, analyte, held, "withdrawn").await;
    let record = crate::lab_effects::load(&pool, &key).await.expect("record");
    assert!(!record.class_rulings[0].carved_out, "withdrawn");
    let class_record = self::record(&pool, &seed).await;
    let own_rulings: Vec<_> = member(&class_record, seed.reading_member)
        .own_rulings
        .iter()
        .map(|r| (r.role, r.verdict))
        .collect();
    assert_eq!(
        own_rulings,
        [(LabEffectRole::Monitoring, LabEffectVerdict::DoesNotHold)]
    );
}

/// The one digest spelling, pinned: md5 of the sorted UUIDs joined by `,` (Python
/// `hashlib.md5(",".join(uuids).encode())`), md5 of "" for no member; and `members_of`
/// lists the seeded class's four members sorted, the two-path member once.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_digest_of_known_members() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let mut connection = pool.acquire().await.expect("connection");
    let known: Vec<Uuid> = [
        "00000000-0000-0000-0000-00000000000a",
        "3b9e5c71-2d84-5a06-9f13-6c7a1e8d4b25",
    ]
    .iter()
    .map(|u| u.parse().expect("uuid"))
    .collect();
    let digest_of_known = digest_of(&mut connection, &known).await.expect("digest");
    assert_eq!(digest_of_known, "fc3afe3d8b077d9cfc5017c3221bf669");
    // The digest sorts for itself, so the caller's order never matters.
    let reversed: Vec<Uuid> = known.iter().rev().copied().collect();
    let digest_of_reversed = digest_of(&mut connection, &reversed).await.expect("digest");
    assert_eq!(digest_of_reversed, digest_of_known);
    let empty = digest_of(&mut connection, &[]).await.expect("digest");
    assert_eq!(empty, "d41d8cd98f00b204e9800998ecf8427e");
    let members = members_of(&mut connection, seed.class_uuid)
        .await
        .expect("members");
    let mut seeded = vec![
        seed.reading_member,
        seed.silent_member,
        seed.unread_member,
        seed.both_paths_member,
    ];
    seeded.sort();
    assert_eq!(members, seeded);
}

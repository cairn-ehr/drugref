//! Live (`#[ignore]`) tests of what the records say about a class "does not hold" under
//! the snapshot cover rule of `db/103` (issue 321): the class record lists the members a
//! live class "no" does not cover (they joined after it was written), and a drug's list of
//! class rulings, on the drug record and on its row in another class's record, includes a
//! class "no" only where it covers the drug. They need a database migrated to `db/103`
//! and seed their own fresh classes.

use reviewer_domain::{
    ClassLabEffectRecord, CreateClassLabEffectRulingRequest, LabEffectRuling, LabEffectVerdict,
    ReachingClassRuling, UncoveredMember, UncoveredMembers,
};
use sqlx::PgPool;
use uuid::Uuid;

use super::load_class;
use crate::class_lab_effect_write::create_class;
use crate::class_lab_effect_write_tests::holds;
use crate::class_lab_effects_tests::{member, pool};
use crate::live_class_seed::{
    insert_class, insert_label, insert_membership, insert_moiety, insert_ruling_as, seed_class,
    supersede_ruling,
};

/// A `does_not_hold` / `causes` / `high` potassium ruling on the class, with its current
/// reach digest, on a new key (`holds` with the verdict changed).
async fn no(pool: &PgPool, class_uuid: Uuid) -> CreateClassLabEffectRulingRequest {
    let mut input = holds(pool, class_uuid).await;
    input.verdict = LabEffectVerdict::DoesNotHold;
    input
}

/// Write `input` (one role only, so no member gains "no effect" and no digest is needed)
/// and return the revision id of the live ruling it leaves on its role.
async fn write(pool: &PgPool, input: &CreateClassLabEffectRulingRequest) -> i64 {
    let record = create_class(pool, input, "tester")
        .await
        .expect("class ruling");
    let on_role = |r: &&LabEffectRuling| r.role == input.role && r.superseded_by.is_none();
    record
        .rulings
        .iter()
        .find(on_role)
        .expect("live")
        .revision_id
}

/// The class's potassium record.
async fn potassium(pool: &PgPool, class_uuid: Uuid) -> ClassLabEffectRecord {
    load_class(pool, class_uuid, Some("potassium"))
        .await
        .expect("class record")
}

/// The record's joiner lists. Optional on the wire only for an older service; this one
/// always sends them.
fn uncovered(record: &ClassLabEffectRecord) -> Vec<UncoveredMembers> {
    record
        .uncovered
        .clone()
        .expect("this service always sends the joiners")
}

/// Each listed class ruling as (class, revision, verdict), in the order given.
fn listed(rulings: &[ReachingClassRuling]) -> Vec<(Uuid, i64, Option<LabEffectVerdict>)> {
    rulings
        .iter()
        .map(|r| (r.class_uuid, r.revision_id, r.verdict))
        .collect()
}

/// No class "no": an empty list (not `None`). A class "no" over today's members: still
/// empty. A drug that joins afterwards is listed under that ruling, by name; a `holds` on
/// the class lists nobody. Extending the "no" (the identical ruling again, which
/// snapshots today's members) covers the joiner, and the list is empty again.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_the_class_record_lists_the_joiners_a_class_no_does_not_cover() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let class = seed.class_uuid;
    assert_eq!(uncovered(&potassium(&pool, class).await), []);
    let ruling = write(&pool, &no(&pool, class).await).await;
    assert_eq!(uncovered(&potassium(&pool, class).await), []);

    insert_ruling_as(
        &pool,
        (Some(class), None),
        "potassium",
        "monitoring",
        "holds",
    )
    .await;
    let name = format!("{}-e-joiner", seed.class_name);
    let joiner = insert_moiety(&pool, seed.run_id, &name).await;
    insert_membership(&pool, seed.run_id, joiner, class).await;
    let expected = UncoveredMembers {
        revision_id: ruling,
        members: vec![UncoveredMember {
            moiety_uuid: joiner,
            display_name: name,
        }],
    };
    assert_eq!(uncovered(&potassium(&pool, class).await), [expected]);

    let mut extend = no(&pool, class).await; // today's reach digest
    extend.expected_revision_id = Some(ruling);
    let extended = write(&pool, &extend).await;
    assert_ne!(extended, ruling);
    assert_eq!(uncovered(&potassium(&pool, class).await), []);
}

/// Another class's live "no" that covers the drug is listed, with its verdict, on the
/// drug's row in a class record and on the drug record; a `holds` carries `Some(Holds)`.
/// A class "no" written before the drug joined that class is listed on neither: it does
/// not cover the drug, and that class's record lists the drug as its joiner instead.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_another_class_no_is_listed_only_where_it_covers_the_drug() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let drug = seed.reading_member;

    // "covers": the drug is a member when the "no" is written, so its snapshot holds it.
    let covers = insert_class(&pool, seed.run_id, &format!("{}-covers", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, drug, covers).await;
    let covering = write(&pool, &no(&pool, covers).await).await;
    let held = insert_ruling_as(
        &pool,
        (Some(covers), None),
        "potassium",
        "monitoring",
        "holds",
    )
    .await;

    // "joined": its "no" is written over another member, whose label gives the evidence a
    // first class ruling needs; the drug joins the class only afterwards.
    let joined = insert_class(&pool, seed.run_id, &format!("{}-joined", seed.class_name)).await;
    let earlier = insert_moiety(&pool, seed.run_id, &format!("{}-earlier", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, earlier, joined).await;
    let mut connection = pool.acquire().await.expect("connection");
    let reading = ("hyperkalemia", "high", "causes");
    insert_label(&mut connection, seed.run_id, earlier, reading).await;
    drop(connection);
    let predates = write(&pool, &no(&pool, joined).await).await;
    insert_membership(&pool, seed.run_id, drug, joined).await;

    use LabEffectVerdict::{DoesNotHold, Holds};
    let expected = [
        (covers, covering, Some(DoesNotHold)),
        (covers, held, Some(Holds)),
    ];
    let record = potassium(&pool, seed.class_uuid).await;
    let row = member(&record, drug);
    assert_eq!(listed(&row.other_class_rulings), expected);
    assert!(!row.other_class_rulings[0].carved_out);

    let key = format!("LABEFFECT:{drug}:potassium");
    let drug_record = crate::lab_effects::load(&pool, &key).await.expect("record");
    let class_rulings = drug_record.class_rulings.expect("this service sends them");
    assert_eq!(listed(&class_rulings), expected);

    let joiners = uncovered(&potassium(&pool, joined).await);
    assert_eq!(joiners.len(), 1);
    assert_eq!(joiners[0].revision_id, predates);
    let joiner_ids: Vec<_> = joiners[0].members.iter().map(|m| m.moiety_uuid).collect();
    assert_eq!(joiner_ids, [drug]);
}

/// A live class "no" with no reach snapshot (the Python writer's row before `db/103`, or a
/// lost snapshot) covers nobody, fail closed: the class record lists every member under
/// it, and no drug record lists it. Withdrawn, it states nothing: neither record names it.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_no_without_a_snapshot_covers_nobody_and_a_withdrawn_one_says_nothing() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let class = (Some(seed.class_uuid), None);
    let key = format!("LABEFFECT:{}:potassium", seed.reading_member);
    let class_rulings_of_the_drug = || async {
        let record = crate::lab_effects::load(&pool, &key).await.expect("record");
        listed(&record.class_rulings.expect("this service sends them"))
    };

    // Inserted the way the seed does: a ruling row and no reach row.
    let bare = insert_ruling_as(&pool, class, "potassium", "causes", "does_not_hold").await;
    let record = potassium(&pool, seed.class_uuid).await;
    let joiners = uncovered(&record);
    assert_eq!(joiners.len(), 1);
    assert_eq!(joiners[0].revision_id, bare);
    let mut not_covered: Vec<Uuid> = joiners[0].members.iter().map(|m| m.moiety_uuid).collect();
    let mut members: Vec<Uuid> = record.members.iter().map(|m| m.moiety_uuid).collect();
    not_covered.sort();
    members.sort();
    assert_eq!(not_covered, members);
    assert_eq!(class_rulings_of_the_drug().await, []);

    supersede_ruling(&pool, class, "potassium", bare, "withdrawn").await;
    assert_eq!(uncovered(&potassium(&pool, seed.class_uuid).await), []);
    assert_eq!(class_rulings_of_the_drug().await, []);
}

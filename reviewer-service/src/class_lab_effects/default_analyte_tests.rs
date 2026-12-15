//! Live (`#[ignore]`) tests of the analyte a class record opens on when the request names
//! none (#322). A class with no member at all is covered beside the class search, in
//! `class_lab_effects_tests.rs`.

use reviewer_domain::MemberState;

use super::load_class;
use crate::class_lab_effects_tests::{member, pool};
use crate::live_class_seed::{
    insert_label, insert_membership, insert_moiety, insert_ruling, seed_class, supersede_ruling,
};

/// Asked for no analyte, the record opens on the one with readings from the most members,
/// and everything in it (key, readings, question links) is about that analyte. Neither the
/// class's own ruling on another analyte nor a label repeating a term changes the pick.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_opens_on_the_analyte_with_most_member_readings() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let class = (Some(seed.class_uuid), None);
    insert_ruling(&pool, class, "creatinine", "holds").await;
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

    // A second member whose label names sodium tips it, although the potassium member's
    // label now names potassium twice: members are counted, not mentions.
    let fifth = insert_moiety(&pool, seed.run_id, &format!("{}-e-fifth", seed.class_name)).await;
    insert_membership(&pool, seed.run_id, fifth, seed.class_uuid).await;
    let mut connection = pool.acquire().await.expect("connection");
    let sodium_low = ("hyponatremia", "low", "causes");
    insert_label(&mut connection, seed.run_id, fifth, sodium_low).await;
    let repeated = sqlx::query(
        "INSERT INTO drugref.spl_lab_effect_occurrence \
         (ingest_run, source, text_key, char_start, char_end, term_id, direction_read, \
          role_read, role_rule, scope, scope_start, scope_end) \
         SELECT ingest_run, source, text_key, 20, 30, term_id, direction_read, \
                role_read, role_rule, scope, scope_start, scope_end \
         FROM drugref.spl_lab_effect_occurrence WHERE ingest_run = $1 AND text_key = $2",
    )
    .bind(seed.run_id)
    .bind(format!("live-class-text-{}", seed.reading_member))
    .execute(&mut *connection)
    .await
    .expect("repeated term");
    assert_eq!(repeated.rows_affected(), 1);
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

/// A class that still has members but no reading on any analyte (a re-ingest can remove
/// them) opens on its standing ruling, as a memberless one does: the picker's first analyte
/// would say no class ruling exists. Once withdrawn, the picker's first is used.
#[tokio::test]
#[ignore = "requires a migrated Drugref PostgreSQL database"]
async fn live_class_record_without_readings_opens_on_its_standing_ruling() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    // The subclass's two members: one never read, one read as `not_an_effect` only.
    let class = (Some(seed.subclass_uuid), None);
    let ruling = insert_ruling(&pool, class, "potassium", "holds").await;
    let opened = async || {
        let record = load_class(&pool, seed.subclass_uuid, None)
            .await
            .expect("class record");
        (record.member_count, record.analyte_code)
    };
    assert_eq!(opened().await, (2, "potassium".into()));
    supersede_ruling(&pool, class, "potassium", ruling, "withdrawn").await;
    assert_eq!(opened().await, (2, "creatinine".into()));
}

//! Live (`#[ignore]`) test of issue 395 through the CLASS write, end to end: the unit
//! tests in `no_effect_unmask_tests.rs` call `change` directly with one drug, so this one
//! pins that `preview_class` / `create_class` read every current member before the write
//! (a class "holds" follows current members, so any of them can be unmasked) and guard a
//! write in which one member is unmasked and another gains, under one combined digest.
//!
//! A child of `class_no_effect_tests.rs`, so it uses that file's private helpers (`no`,
//! `record`, `live_on`, `gained`) without widening them; that file is near its 500-line
//! cap. Needs a database migrated to `db/103`; seeds its own fresh class.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use reviewer_domain::{ApiErrorCode, LabEffectDirection};

use super::{gained, live_on, no, record};
use crate::{
    class_lab_effect_write::{create_class, preview_class},
    class_lab_effect_write_tests::holds,
    class_lab_effects::load_class,
    class_lab_effects_tests::pool,
    live_class_seed::{insert_ruling_as, seed_class},
    no_effect::{digest_of_pairs, Pair},
};

use reviewer_domain::LabEffectRole::Causes;

const HIGH: LabEffectDirection = LabEffectDirection::High;

/// A class "holds" on causes, direction `unspecified`, masks member A, whose own rulings
/// rule out all four roles on `high` (it must be `unspecified`: on `high` itself A's own
/// "does not hold" on causes would outrank it and nothing would be masked). Revising it
/// to "does not hold" (same key) unmasks A on `high` and completes member B's fourth
/// role there (B rules out the other three itself). The preview lists A as unmasked and
/// B as a gain under one digest; the write is refused without that digest and succeeds
/// with it.
#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/103"]
async fn live_a_class_revision_that_unmasks_one_member_and_gains_another() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let (a, b) = (seed.silent_member, seed.both_paths_member);
    let mut mask = holds(&pool, seed.class_uuid).await;
    mask.direction = LabEffectDirection::Unspecified;
    record(&pool, mask).await;
    for role in ["causes", "more_dangerous", "monitoring", "interferes"] {
        insert_ruling_as(&pool, (None, Some(a)), "potassium", role, "does_not_hold").await;
    }
    for role in ["more_dangerous", "monitoring", "interferes"] {
        insert_ruling_as(&pool, (None, Some(b)), "potassium", role, "does_not_hold").await;
    }
    let current = load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("record");
    let mut revise = no(&pool, seed.class_uuid, Causes).await;
    revise.direction = LabEffectDirection::Unspecified;
    revise.expected_revision_id = Some(live_on(&current, Causes));

    let shown = preview_class(&pool, &revise, "tester")
        .await
        .expect("preview");
    let unmasked: BTreeSet<Pair> = shown
        .unmasked
        .as_ref()
        .expect("this service lists them")
        .iter()
        .map(|g| (g.moiety_uuid, g.direction))
        .collect();
    assert_eq!(unmasked, [(a, HIGH)].into(), "A was masked, not gained");
    assert_eq!(
        gained(&shown),
        [(b, HIGH)].into(),
        "B completes its fourth role"
    );
    let mut connection = pool.acquire().await.expect("connection");
    let digest = digest_of_pairs(&mut connection, &[(b, HIGH)].into(), &[(a, HIGH)].into())
        .await
        .expect("digest");
    assert_eq!(shown.digest, digest);

    let refused = create_class(&pool, &revise, "tester")
        .await
        .expect_err("an unmasking write without its digest");
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    assert_eq!(refused.code(), Some(ApiErrorCode::NoEffectChanged));
    revise.expected_no_effect_digest = Some(shown.digest);
    create_class(&pool, &revise, "tester")
        .await
        .expect("the previewed digest lets it through");
}

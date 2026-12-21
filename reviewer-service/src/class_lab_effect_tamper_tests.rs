//! Live (`#[ignore]`) test of issue 394 through the service, not only through Python's
//! `verify_target`: a class ruling signed under `curated_lab_effect/v2` whose member
//! snapshot is then altered must stop reading `signed` in the class record and come back
//! as pending. It pins that the service's verification joins `db/104`'s view (which
//! digests the CURRENT snapshot) rather than the bare ruling table.
//!
//! A child of `class_lab_effect_signing_tests.rs`, so it uses that file's private helpers
//! (`holds`, `live`, `pending_item`, `sign`) without widening them; that file is near its
//! 500-line cap.

use reviewer_domain::{PendingSignatureReason, SignatureStatus};

use super::{holds, live, pending_item, sign};
use crate::class_lab_effect_write::create_class;
use crate::class_lab_effects::load_class;
use crate::class_lab_effects_tests::pool;
use crate::live_class_seed::seed_class;

#[tokio::test]
#[ignore = "requires a Drugref PostgreSQL database migrated to db/104"]
async fn live_an_altered_snapshot_unsigns_a_v2_class_ruling() {
    let pool = pool().await;
    let seed = seed_class(&pool).await;
    let record = create_class(&pool, &holds(&pool, seed.class_uuid).await, "Signer")
        .await
        .expect("holds");
    let revision_id = live(&record).revision_id;
    let item = pending_item(&pool, revision_id).await.expect("pending");
    let signed = sign(&pool, &item.target_key, revision_id).await;
    assert_eq!(live(&signed).signature_status, SignatureStatus::Signed);

    // The alteration a fault or an insider could make: the reach table is insert-only by
    // trigger (db/090), so switch that trigger off for this one transaction only.
    let mut tx = pool.begin().await.expect("transaction");
    sqlx::query(
        "ALTER TABLE drugref.curated_lab_effect_reach \
         DISABLE TRIGGER curated_lab_effect_reach_insert_only",
    )
    .execute(&mut *tx)
    .await
    .expect("disable the insert-only trigger");
    sqlx::query(
        "UPDATE drugref.curated_lab_effect_reach SET members = members[1:1] \
         WHERE curated_lab_effect_id = $1",
    )
    .bind(revision_id)
    .execute(&mut *tx)
    .await
    .expect("drop members from the snapshot");
    sqlx::query(
        "ALTER TABLE drugref.curated_lab_effect_reach \
         ENABLE TRIGGER curated_lab_effect_reach_insert_only",
    )
    .execute(&mut *tx)
    .await
    .expect("enable the insert-only trigger");
    tx.commit().await.expect("commit the alteration");

    let loaded = load_class(&pool, seed.class_uuid, Some("potassium"))
        .await
        .expect("class record");
    assert_eq!(
        live(&loaded).signature_status,
        SignatureStatus::BadSignature
    );
    let again = pending_item(&pool, revision_id)
        .await
        .expect("pending again");
    assert_eq!(again.pending_reason, PendingSignatureReason::BadSignature);
}

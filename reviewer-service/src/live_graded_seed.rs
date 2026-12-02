//! Test-only seeds shared by the live tests.
//!
//! - `live_pool`: the connection every live test uses.
//! - `seed_gui_moiety_ruling` (#281, #283): one GUI moiety-grain ruling, recorded
//!   through the real decision write path, that grades the pairs (subject, partner)
//!   and (subject, stayer).
//! - `seed_class_ruling` (#293): one class x class ruling, written by plain INSERT.

use reviewer_domain::{
    CreateReviewDecisionRequest, EvidenceGrade, ReviewDecision, ReviewKind, Severity,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::decisions::create;

/// What `seed_gui_moiety_ruling` wrote.
pub(crate) struct SeededRuling {
    /// The ruling's subject drug.
    pub subject: Uuid,
    /// A member of the object class (a test makes this one leave).
    pub partner: Uuid,
    /// A second member of the object class that stays.
    pub stayer: Uuid,
    /// The object class.
    pub object_class: Uuid,
    /// The unfinished MED-RT run holding every seeded row.
    pub release: String,
}

/// Connect to `DRUGREF_REVIEW_TEST_DATABASE_URL` (a migrated database).
pub(crate) async fn live_pool() -> PgPool {
    let database_url = std::env::var("DRUGREF_REVIEW_TEST_DATABASE_URL")
        .expect("DRUGREF_REVIEW_TEST_DATABASE_URL must name a migrated database");
    sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("live test database")
}

/// Seed one candidate S -> class C (members P and T) and rule it `applies` /
/// `major` through `decisions::create`. Its COMMIT fires db/083's refresh, so both
/// pairs are observed when this returns. All names are unique per call.
pub(crate) async fn seed_gui_moiety_ruling(pool: &PgPool) -> SeededRuling {
    let (subject, partner, stayer, object_class, question) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let release = format!("graded-pair-test-{question}");
    let target_key = format!("MOIETY:{subject}/CLASS:{object_class}/CI_AXIS:CI_MoA");
    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer) \
         VALUES ('MED-RT', $1, 'deadbeef', 'medrt_run') RETURNING ingest_run_id",
    )
    .bind(&release)
    .fetch_one(pool)
    .await
    .expect("test ingest run");
    for (uuid, name) in [
        (subject, "Subject"),
        (partner, "Partner"),
        (stayer, "Stayer"),
    ] {
        sqlx::query(
            "INSERT INTO drugref.substance_moiety (moiety_uuid, display_name, first_seen_ingest) \
             VALUES ($1, $2, $3)",
        )
        .bind(uuid)
        .bind(name)
        .bind(run_id)
        .execute(pool)
        .await
        .expect("test moiety");
    }
    sqlx::query(
        "INSERT INTO drugref.substance_class \
         (class_uuid, source, source_code, class_name, concept_type, first_seen_ingest) \
         VALUES ($1, 'MED-RT', $2, 'Test class', 'MoA', $3)",
    )
    .bind(object_class)
    .bind(format!("N{}", object_class.simple()))
    .bind(run_id)
    .execute(pool)
    .await
    .expect("test class");
    // Membership of the object class is what makes each pair gradable.
    for member in [partner, stayer] {
        sqlx::query(
            "INSERT INTO drugref.class_membership (moiety_uuid, class_uuid, relationship, ingest_run) \
             VALUES ($1, $2, 'has_MoA', $3)",
        )
        .bind(member)
        .bind(object_class)
        .bind(run_id)
        .execute(pool)
        .await
        .expect("test membership");
    }
    sqlx::query(
        "INSERT INTO drugref.class_contraindication \
         (subject_moiety_uuid, object_class_uuid, relationship, source, ingest_run) \
         VALUES ($1, $2, 'CI_MoA', 'MED-RT', $3)",
    )
    .bind(subject)
    .bind(object_class)
    .bind(run_id)
    .execute(pool)
    .await
    .expect("test candidate");
    sqlx::query(
        "INSERT INTO drugref.open_question (question_uuid, gap_kind, gap_key, question_text, \
         first_derived_ingest, last_derived_ingest) \
         VALUES ($1, 'uncurated_interaction_rule', $2, 'Test decision?', $3, $3)",
    )
    .bind(question)
    .bind(&target_key)
    .bind(run_id)
    .execute(pool)
    .await
    .expect("test question");
    create(
        pool,
        &CreateReviewDecisionRequest {
            kind: ReviewKind::InteractionRule,
            target_key,
            decision: ReviewDecision::Applies,
            severity: Some(Severity::Major),
            mechanism: Some("Test mechanism".into()),
            management: Some("Avoid combination".into()),
            evidence_grade: Some(EvidenceGrade::Probable),
            expected_revision_id: None,
        },
        "Test Reviewer",
    )
    .await
    .expect("GUI ruling");
    SeededRuling {
        subject,
        partner,
        stayer,
        object_class,
        release,
    }
}

/// What `seed_class_ruling` wrote: a class x class ruling grading four pairs.
pub(crate) struct SeededClassRuling {
    /// The ruling's subject class, named `subject_class_name`.
    pub subject_class: Uuid,
    /// The subject class's display name (unique per call).
    pub subject_class_name: String,
}

/// Seed a class S (two members) contraindicated with a class O (two members) and
/// grade the rule `applies` / `major`, so all four (subject, partner) pairs are
/// observed when this returns.
///
/// The service has no write path for class x class interaction rulings (the Python
/// CLI writes them), so the ruling is a plain INSERT. Its COMMIT fires the same db/084 refresh a
/// CLI ruling fires. `members` are S's two members, then O's two, each with its
/// display name: the caller picks the UUIDs so it can control how they sort.
pub(crate) async fn seed_class_ruling(
    pool: &PgPool,
    members: [(Uuid, &str); 4],
) -> SeededClassRuling {
    let (subject_class, object_class) = (Uuid::new_v4(), Uuid::new_v4());
    let subject_class_name = format!("Subject class {}", subject_class.simple());
    let mut tx = pool.begin().await.expect("seed transaction");
    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer) \
         VALUES ('MED-RT', $1, 'deadbeef', 'medrt_run') RETURNING ingest_run_id",
    )
    .bind(format!("class-departure-test-{subject_class}"))
    .fetch_one(&mut *tx)
    .await
    .expect("test ingest run");
    for (class, name) in [
        (subject_class, subject_class_name.as_str()),
        (object_class, "Object class"),
    ] {
        sqlx::query(
            "INSERT INTO drugref.substance_class \
             (class_uuid, source, source_code, class_name, concept_type, first_seen_ingest) \
             VALUES ($1, 'MED-RT', $2, $3, 'MoA', $4)",
        )
        .bind(class)
        .bind(format!("N{}", class.simple()))
        .bind(name)
        .bind(run_id)
        .execute(&mut *tx)
        .await
        .expect("test class");
    }
    // Members 0 and 1 belong to the subject class, 2 and 3 to the object class.
    for (index, (member, name)) in members.into_iter().enumerate() {
        sqlx::query(
            "WITH moiety AS ( \
                 INSERT INTO drugref.substance_moiety (moiety_uuid, display_name, first_seen_ingest) \
                 VALUES ($1, $2, $4)) \
             INSERT INTO drugref.class_membership (moiety_uuid, class_uuid, relationship, ingest_run) \
             VALUES ($1, $3, 'has_MoA', $4)",
        )
        .bind(member)
        .bind(name)
        .bind(if index < 2 { subject_class } else { object_class })
        .bind(run_id)
        .execute(&mut *tx)
        .await
        .expect("test member");
    }
    // The candidate rule, then drugref's grade on it.
    sqlx::query(
        "WITH candidate AS ( \
             INSERT INTO drugref.class_pair_contraindication \
             (subject_class_uuid, object_class_uuid, relationship, source, ingest_run) \
             VALUES ($1, $2, 'CI_MoA', 'ONCHIGH', $3)) \
         INSERT INTO drugref.curated_class_interaction \
         (subject_class_uuid, object_class_uuid, relationship, applies, severity, \
          evidence_grade, source, reviewed_by, reviewed_against) \
         VALUES ($1, $2, 'CI_MoA', true, 'major', 'established', 'DRUGREF', \
                 'Test Reviewer', 'Test paper')",
    )
    .bind(subject_class)
    .bind(object_class)
    .bind(run_id)
    .execute(&mut *tx)
    .await
    .expect("test class ruling");
    tx.commit().await.expect("commit class seed");
    SeededClassRuling {
        subject_class,
        subject_class_name,
    }
}

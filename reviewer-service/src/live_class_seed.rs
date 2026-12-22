//! Rows the class lab-effect live (`#[ignore]`) tests seed for themselves (#294).
//! Every name and UUID is fresh per call, so the seed reruns safely on one database.

use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use uuid::Uuid;

/// What `seed_class` created, for the tests to look up and assert against.
pub(crate) struct ClassSeed {
    pub run_id: i64,
    /// The `upstream_release` of the seeded run (what `next_reviewed_against` should read).
    pub release: String,
    /// The release of a second run holding only the `not_an_effect` occurrence, which is
    /// no reading and so must never be cited.
    pub not_an_effect_release: String,
    /// The class every member reaches; its name is unique per call.
    pub class_uuid: Uuid,
    pub class_name: String,
    /// A subclass of `class_uuid` (so its members reach the class through the DAG).
    pub subclass_uuid: Uuid,
    /// A class named like `class_name` but with no member (search must skip it).
    pub empty_class_uuid: Uuid,
    pub analyte_code: &'static str,
    /// Direct member with a `causes`/high hyperkalemia reading and a registered question.
    pub reading_member: Uuid,
    /// Direct member whose label was read but names only sodium (no potassium reading).
    pub silent_member: Uuid,
    /// Subclass-only member with no label read.
    pub unread_member: Uuid,
    /// Direct AND subclass member whose label (in its own run, `not_an_effect_release`)
    /// holds only a `not_an_effect` potassium occurrence, which is no reading.
    pub both_paths_member: Uuid,
}

/// Insert one drug and return its UUID.
pub(crate) async fn insert_moiety(db: impl PgExecutor<'_>, run_id: i64, name: &str) -> Uuid {
    let moiety_uuid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO drugref.substance_moiety (moiety_uuid, display_name, first_seen_ingest) \
         VALUES ($1, $2, $3)",
    )
    .bind(moiety_uuid)
    .bind(name)
    .bind(run_id)
    .execute(db)
    .await
    .expect("class seed moiety");
    moiety_uuid
}

/// Insert one MED-RT EPC class (the name doubles as its source code) and return its UUID.
pub(crate) async fn insert_class(db: impl PgExecutor<'_>, run_id: i64, name: &str) -> Uuid {
    let class_uuid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO drugref.substance_class \
         (class_uuid, source, source_code, class_name, concept_type, first_seen_ingest) \
         VALUES ($1, 'MED-RT', $2, $2, 'EPC', $3)",
    )
    .bind(class_uuid)
    .bind(name)
    .bind(run_id)
    .execute(db)
    .await
    .expect("class seed class");
    class_uuid
}

/// Tag a drug as a direct `has_EPC` member of a class.
pub(crate) async fn insert_membership(
    db: impl PgExecutor<'_>,
    run_id: i64,
    moiety_uuid: Uuid,
    class_uuid: Uuid,
) {
    sqlx::query(
        "INSERT INTO drugref.class_membership (moiety_uuid, class_uuid, relationship, ingest_run) \
         VALUES ($1, $2, 'has_EPC', $3)",
    )
    .bind(moiety_uuid)
    .bind(class_uuid)
    .bind(run_id)
    .execute(db)
    .await
    .expect("class seed membership");
}

/// Give a drug one read label whose `warnings` section holds one occurrence of `term`
/// (read as `role`, `direction`), in a wording of its own.
pub(crate) async fn insert_label(
    tx: &mut sqlx::PgConnection,
    run_id: i64,
    moiety_uuid: Uuid,
    (term, direction, role): (&str, &str, &str),
) {
    let set_id = format!("live-class-set-{moiety_uuid}");
    let text_key = format!("live-class-text-{moiety_uuid}");
    for sql in [
        "INSERT INTO drugref.spl_lab_label (ingest_run, source, set_id, version) \
         VALUES ($1, 'SPL_LAB', $2, '1')",
        "INSERT INTO drugref.spl_lab_label_subject \
         (ingest_run, source, set_id, version, moiety_uuid, resolution) \
         SELECT $1, 'SPL_LAB', $2, '1', $3, 'openfda_unii'",
        "INSERT INTO drugref.spl_lab_wording (ingest_run, source, text_key, char_count) \
         SELECT $1, 'SPL_LAB', $4, 1000",
        "INSERT INTO drugref.spl_lab_label_section \
         (ingest_run, source, set_id, version, section, text_key) \
         SELECT $1, 'SPL_LAB', $2, '1', 'warnings', $4",
    ] {
        sqlx::query(sql)
            .bind(run_id)
            .bind(&set_id)
            .bind(moiety_uuid)
            .bind(&text_key)
            .execute(&mut *tx)
            .await
            .expect("class seed label rows");
    }
    sqlx::query(
        "INSERT INTO drugref.spl_lab_effect_occurrence \
         (ingest_run, source, text_key, char_start, char_end, term_id, direction_read, \
          role_read, role_rule, scope, scope_start, scope_end) \
         VALUES ($1, 'SPL_LAB', $2, 0, 10, $3, $4, $5, 'test.rule', 'sentence', 0, 50)",
    )
    .bind(run_id)
    .bind(&text_key)
    .bind(term)
    .bind(direction)
    .bind(role)
    .execute(&mut *tx)
    .await
    .expect("class seed reading");
}

/// Insert one SPL_LAB ingest run and return its id.
async fn insert_run(tx: &mut sqlx::PgConnection, release: &str) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer) \
         VALUES ('SPL_LAB', $1, 'deadbeef', 'spl_lab_run') RETURNING ingest_run_id",
    )
    .bind(release)
    .fetch_one(tx)
    .await
    .expect("class seed run")
}

/// Seed two SPL_LAB runs (the second holds only a `not_an_effect` label), a class with
/// a subclass (and a member-less namesake), and the four members `ClassSeed` describes.
/// The reading member's (drug, potassium) question is registered, as the worklist would
/// have done.
pub(crate) async fn seed_class(pool: &PgPool) -> ClassSeed {
    let tag = Uuid::new_v4().simple().to_string();
    let release = format!("live-class-test-{tag}");
    let class_name = format!("live-class-test-{tag}");
    let not_an_effect_release = format!("{release}-not-an-effect");
    let mut tx = pool.begin().await.expect("class seed transaction");
    let run_id = insert_run(&mut tx, &release).await;
    let not_an_effect_run = insert_run(&mut tx, &not_an_effect_release).await;
    let class_uuid = insert_class(&mut *tx, run_id, &class_name).await;
    let subclass_uuid = insert_class(&mut *tx, run_id, &format!("{class_name}-sub")).await;
    let empty_class_uuid = insert_class(&mut *tx, run_id, &format!("{class_name}-empty")).await;
    sqlx::query(
        "INSERT INTO drugref.class_parent (child_class_uuid, parent_class_uuid, ingest_run) \
         VALUES ($1, $2, $3)",
    )
    .bind(subclass_uuid)
    .bind(class_uuid)
    .bind(run_id)
    .execute(&mut *tx)
    .await
    .expect("class seed parent");

    let reading_member = insert_moiety(&mut *tx, run_id, &format!("{class_name}-a-reading")).await;
    let silent_member = insert_moiety(&mut *tx, run_id, &format!("{class_name}-b-silent")).await;
    let unread_member = insert_moiety(&mut *tx, run_id, &format!("{class_name}-c-unread")).await;
    let both_paths_member = insert_moiety(&mut *tx, run_id, &format!("{class_name}-d-both")).await;
    for (moiety, class) in [
        (reading_member, class_uuid),
        (silent_member, class_uuid),
        (both_paths_member, class_uuid),
        (unread_member, subclass_uuid),
        (both_paths_member, subclass_uuid),
    ] {
        insert_membership(&mut *tx, run_id, moiety, class).await;
    }
    insert_label(
        &mut tx,
        run_id,
        reading_member,
        ("hyperkalemia", "high", "causes"),
    )
    .await;
    insert_label(
        &mut tx,
        run_id,
        silent_member,
        ("hyponatremia", "low", "causes"),
    )
    .await;
    let not_an_effect = ("hyperkalemia", "high", "not_an_effect");
    insert_label(&mut tx, not_an_effect_run, both_paths_member, not_an_effect).await;
    sqlx::query(
        "INSERT INTO drugref.open_question \
         (question_uuid, gap_kind, gap_key, question_text, first_derived_ingest, \
          last_derived_ingest) VALUES ($1, 'unconfirmed_label_lab_effect', $2, \
          'Class lab-effect test question?', $3, $3)",
    )
    .bind(Uuid::new_v4())
    .bind(format!("LABEFFECT:{reading_member}:potassium"))
    .bind(run_id)
    .execute(&mut *tx)
    .await
    .expect("class seed question");
    tx.commit().await.expect("commit class seed");
    ClassSeed {
        run_id,
        release,
        not_an_effect_release,
        class_uuid,
        class_name,
        subclass_uuid,
        empty_class_uuid,
        analyte_code: "potassium",
        reading_member,
        silent_member,
        unread_member,
        both_paths_member,
    }
}

/// Write a live `high`/`causes`/no-co-medication ruling on a class OR a drug (pass one
/// subject) the way the Python writer does (no reach snapshot: nothing here reads one),
/// and return its revision id.
pub(crate) async fn insert_ruling(
    db: impl PgExecutor<'_>,
    subject: (Option<Uuid>, Option<Uuid>),
    analyte_code: &str,
    verdict: &str,
) -> i64 {
    insert_ruling_as(db, subject, analyte_code, "causes", verdict).await
}

/// `insert_ruling` with the role chosen (a `(class, drug)` subject pair, one of them set).
pub(crate) async fn insert_ruling_as(
    db: impl PgExecutor<'_>,
    (class_uuid, moiety_uuid): (Option<Uuid>, Option<Uuid>),
    analyte_code: &str,
    role: &str,
    verdict: &str,
) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO drugref.curated_lab_effect \
         (subject_class_uuid, subject_moiety_uuid, analyte_code, direction, role, verdict, \
          source, reviewed_by, reviewed_against) \
         VALUES ($1, $2, $3, 'high', $4, $5, 'DRUGREF', 'tester', 'test-release') \
         RETURNING curated_lab_effect_id",
    )
    .bind(class_uuid)
    .bind(moiety_uuid)
    .bind(analyte_code)
    .bind(role)
    .bind(verdict)
    .fetch_one(db)
    .await
    .expect("lab-effect ruling")
}

/// Take `db/100`'s table-wide single-live lock on `curated_lab_effect` in `transaction`,
/// as the deferred trigger does at a lab-effect commit; it is held until that transaction
/// ends, so a test can make a write wait. The ONE spelling of the lock key in the tests
/// (the trigger builds it as `'drugref.single_live.' || TG_TABLE_NAME`).
pub(crate) async fn hold_single_live_lock(transaction: &mut Transaction<'_, Postgres>) {
    sqlx::query(
        "SELECT pg_advisory_xact_lock( \
             hashtextextended('drugref.single_live.curated_lab_effect', 0))",
    )
    .execute(&mut **transaction)
    .await
    .expect("table-wide single-live lock");
}

/// Supersede a `causes` ruling of a class or a drug (the `insert_ruling` subject pair)
/// with a new `verdict` on the same key (insert, then point the old row at it, in one
/// transaction) and return the new revision id.
pub(crate) async fn supersede_ruling(
    pool: &PgPool,
    subject: (Option<Uuid>, Option<Uuid>),
    analyte_code: &str,
    old_id: i64,
    verdict: &str,
) -> i64 {
    let mut tx = pool.begin().await.expect("supersede transaction");
    let new_id = insert_ruling(&mut *tx, subject, analyte_code, verdict).await;
    sqlx::query(
        "UPDATE drugref.curated_lab_effect SET superseded_by = $1 WHERE curated_lab_effect_id = $2",
    )
    .bind(new_id)
    .bind(old_id)
    .execute(&mut *tx)
    .await
    .expect("supersede");
    tx.commit().await.expect("commit supersede");
    new_id
}

//! Rows the lab-effect queue's live (`#[ignore]`) tests seed for themselves (#282/#294).
//! Every name and UUID is fresh per call, so the seed reruns safely on one database.

use sqlx::PgPool;
use uuid::Uuid;

/// What `seed_lab_effect_pair` created, for the tests to look up and assert against.
pub(crate) struct LabSeed {
    pub run_id: i64,
    /// The wording all three readings sit in (for `seed_extra_occurrences`).
    pub text_key: String,
    /// The `upstream_release` of the seeded run (what `reviewed_against` should read).
    pub release: String,
    /// The stored quote window covering the `causes` reading (chars 0..20 of the wording).
    pub quote_text: String,
    /// Where the `causes` span starts inside `quote_text`.
    pub quote_offset: i32,
    pub moiety_uuid: Uuid,
    pub co_medication_uuid: Uuid,
    pub question_uuid: Uuid,
    pub target_key: String,
    /// Unique display name of the drug; a queue `search` on it finds only this pair.
    pub drug_name: String,
}

/// Seed one SPL_LAB run, one drug with one label, and three machine readings of the
/// `hyperkalemia` term (all `direction_read = 'high'`, so analyte `potassium`): a `causes`
/// reading, a `not_read` reading, and a `more_dangerous` reading naming a second
/// (co-medication) drug. Also registers the open worklist question for the pair.
pub(crate) async fn seed_lab_effect_pair(pool: &PgPool) -> LabSeed {
    let tag = Uuid::new_v4().simple().to_string();
    let moiety_uuid = Uuid::new_v4();
    let co_medication_uuid = Uuid::new_v4();
    let question_uuid = Uuid::new_v4();
    let release = format!("live-lab-test-{tag}");
    let drug_name = format!("live-lab-test-{tag}");
    let set_id = format!("live-lab-test-set-{tag}");
    let text_key = format!("live-lab-test-text-{tag}");
    let target_key = format!("LABEFFECT:{moiety_uuid}:potassium");
    let mut tx = pool.begin().await.expect("lab seed transaction");

    let run_id: i64 = sqlx::query_scalar(
        "INSERT INTO drugref.ingest_run (source, upstream_release, source_checksum, writer) \
         VALUES ('SPL_LAB', $1, 'deadbeef', 'spl_lab_run') RETURNING ingest_run_id",
    )
    .bind(&release)
    .fetch_one(&mut *tx)
    .await
    .expect("lab ingest run");
    for (uuid, name) in [
        (moiety_uuid, drug_name.clone()),
        (co_medication_uuid, format!("{drug_name}-comed")),
    ] {
        sqlx::query(
            "INSERT INTO drugref.substance_moiety (moiety_uuid, display_name, first_seen_ingest) \
             VALUES ($1, $2, $3)",
        )
        .bind(uuid)
        .bind(name)
        .bind(run_id)
        .execute(&mut *tx)
        .await
        .expect("lab moiety");
    }
    for sql in [
        "INSERT INTO drugref.spl_lab_label (ingest_run, source, set_id, version) \
         VALUES ($1, 'SPL_LAB', $2, '1')",
        "INSERT INTO drugref.spl_lab_label_subject \
         (ingest_run, source, set_id, version, moiety_uuid, resolution) \
         SELECT $1, 'SPL_LAB', $2, '1', $3, 'openfda_unii'",
        "INSERT INTO drugref.spl_lab_wording (ingest_run, source, text_key, char_count) \
         SELECT $1, 'SPL_LAB', $4, 100000",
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
            .expect("lab label rows");
    }
    // (char_start, role_read, co-medication): three readings in one wording.
    for (start, role, co_medication) in [
        (0_i32, "causes", None),
        (100, "not_read", None),
        (200, "more_dangerous", Some(co_medication_uuid)),
    ] {
        sqlx::query(
            "INSERT INTO drugref.spl_lab_effect_occurrence \
             (ingest_run, source, text_key, char_start, char_end, term_id, direction_read, \
              role_read, role_rule, co_medication_moiety_uuid, scope, scope_start, scope_end) \
             VALUES ($1, 'SPL_LAB', $2, $3, $3 + 10, 'hyperkalemia', 'high', $4, \
                     CASE WHEN $4 = 'not_read' THEN NULL ELSE 'test.rule' END, $5, \
                     'sentence', $3, $3 + 50)",
        )
        .bind(run_id)
        .bind(&text_key)
        .bind(start)
        .bind(role)
        .bind(co_medication)
        .execute(&mut *tx)
        .await
        .expect("lab reading");
    }
    // A stored quote window over the `causes` span only: chars 0..20, span at offset 0.
    let quote_text = "0123456789abcdefghij".to_string();
    sqlx::query(
        "INSERT INTO drugref.spl_lab_wording_quote \
         (ingest_run, source, text_key, ordinal, char_start, char_end, quote_text) \
         VALUES ($1, 'SPL_LAB', $2, 0, 0, 20, $3)",
    )
    .bind(run_id)
    .bind(&text_key)
    .bind(&quote_text)
    .execute(&mut *tx)
    .await
    .expect("lab quote");
    sqlx::query(
        "INSERT INTO drugref.open_question \
         (question_uuid, gap_kind, gap_key, question_text, first_derived_ingest, \
          last_derived_ingest) VALUES ($1, 'unconfirmed_label_lab_effect', $2, \
          'Lab-effect test question?', $3, $3)",
    )
    .bind(question_uuid)
    .bind(&target_key)
    .bind(run_id)
    .execute(&mut *tx)
    .await
    .expect("lab question");
    tx.commit().await.expect("commit lab seed");
    LabSeed {
        run_id,
        text_key,
        release,
        quote_text,
        quote_offset: 0,
        moiety_uuid,
        co_medication_uuid,
        question_uuid,
        target_key,
        drug_name,
    }
}

/// Add `n` more `causes` occurrences to the seeded wording (all in the one label), so a
/// test can exceed the evidence bound. Starts at 1000, clear of the three seeded ones.
pub(crate) async fn seed_extra_occurrences(pool: &PgPool, seed: &LabSeed, n: i32) {
    sqlx::query(
        "INSERT INTO drugref.spl_lab_effect_occurrence \
         (ingest_run, source, text_key, char_start, char_end, term_id, direction_read, \
          role_read, role_rule, scope, scope_start, scope_end) \
         SELECT $1, 'SPL_LAB', $2, 1000 + i * 100, 1010 + i * 100, 'hyperkalemia', 'high', \
                'causes', 'test.rule', 'sentence', 1000 + i * 100, 1050 + i * 100 \
         FROM generate_series(0, $3 - 1) AS i",
    )
    .bind(seed.run_id)
    .bind(&seed.text_key)
    .bind(n)
    .execute(pool)
    .await
    .expect("extra lab occurrences");
}

//! Class-subject lab-effect review: class search and the class record read (#294).
//!
//! A class ruling reaches every drug in `drugref.lab_effect_class_member` (db/090). The
//! record shows each member's own label readings, its own rulings and other classes'
//! rulings, so the reviewer sees what the class ruling would say about every drug.
//! Member states are derived straight from the label tables, NEVER from
//! `lab_effect_coverage`: that view took 4.8 s for one 84-member class (spec §3).
//!
//! The per-member reads live in `class_lab_effect_members`; this module holds the class
//! search, the record assembly, the reach digest, the release citation and the routes.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    Json,
};
use reviewer_domain::{
    AnalyteChoice, ClassLabEffectRecord, ClassLabEffectRecordQuery, ClassLabEffectTarget,
    ClassSearchQuery, ClassSearchResponse, ClassSearchResult,
};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    authenticate_headers,
    class_lab_effect_members::{
        build_members, member_rows, other_class_rulings_by_member, own_rulings_by_member,
        readings_by_member,
    },
    lab_effects::ruling_history,
    AppError, AppState,
};

/// Most classes one search returns; `truncated` says when more matched.
pub const CLASS_SEARCH_LIMIT: i64 = 50;

/// Shortest search text, in characters after trimming (one letter matches most names).
const MIN_SEARCH_CHARS: usize = 2;

/// Turn literal search text into an `ILIKE` "contains" pattern. PostgreSQL's default
/// LIKE escape character is the backslash, so `\`, `%` and `_` are escaped with it and
/// match only themselves.
fn contains_pattern(text: &str) -> String {
    let mut pattern = String::from("%");
    for c in text.chars() {
        if matches!(c, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

/// Classes that reach at least one drug and whose name contains `q` (case-insensitive),
/// most members first. `q` is trimmed and must keep at least two characters.
pub(crate) async fn search(pool: &PgPool, q: &str) -> Result<ClassSearchResponse, AppError> {
    let q = q.trim();
    if q.chars().count() < MIN_SEARCH_CHARS {
        return Err(AppError::bad_request(
            "class search text must be at least 2 characters",
        ));
    }
    // One row more than the limit tells us whether the list was cut.
    let rows: Vec<(Uuid, String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT sc.class_uuid, sc.class_name, sc.source, sc.concept_type, \
                count(*) AS member_count \
         FROM drugref.substance_class sc \
         JOIN drugref.lab_effect_class_member m ON m.class_uuid = sc.class_uuid \
         WHERE sc.class_name ILIKE $1 \
         GROUP BY sc.class_uuid \
         ORDER BY member_count DESC, sc.class_name, sc.class_uuid \
         LIMIT $2",
    )
    .bind(contains_pattern(q))
    .bind(CLASS_SEARCH_LIMIT + 1)
    .fetch_all(pool)
    .await?;
    let truncated = rows.len() as i64 > CLASS_SEARCH_LIMIT;
    let classes = rows
        .into_iter()
        .take(CLASS_SEARCH_LIMIT as usize)
        .map(
            |(class_uuid, class_name, source, concept_type, member_count)| ClassSearchResult {
                class_uuid,
                class_name,
                source,
                concept_type,
                member_count,
            },
        )
        .collect();
    Ok(ClassSearchResponse { classes, truncated })
}

/// A digest of the class's sorted member UUIDs. A `holds` write echoes it back, so a
/// membership change between read and write is caught (spec §5.3).
pub(crate) async fn reach_digest(
    connection: &mut PgConnection,
    class_uuid: Uuid,
) -> Result<String, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT md5(coalesce(string_agg(moiety_uuid::text, ',' ORDER BY moiety_uuid), '')) \
         FROM drugref.lab_effect_class_member WHERE class_uuid = $1",
    )
    .bind(class_uuid)
    .fetch_one(connection)
    .await?)
}

/// The upstream releases of the label runs behind the members' readings on the
/// analyte, joined for a class ruling's `reviewed_against`; `None` when no member has a
/// reading. The drug `label_release`, aggregated over the class's members.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the class ruling write (#294) cites it next")
)]
pub(crate) async fn class_label_release(
    connection: &mut PgConnection,
    target: &ClassLabEffectTarget,
) -> Result<Option<String>, AppError> {
    let members: Vec<Uuid> = sqlx::query_scalar(
        "SELECT moiety_uuid FROM drugref.lab_effect_class_member WHERE class_uuid = $1",
    )
    .bind(target.class_uuid)
    .fetch_all(&mut *connection)
    .await?;
    release_of(connection, &members, &target.analyte_code).await
}

/// `class_label_release` over an already-read member list. The members go in as a
/// bound array: joining the class view here instead took 2.1 s for a 3,626-member
/// class, the array 0.25 s (`drugref_quote294`, 2026-12-01).
async fn release_of(
    connection: &mut PgConnection,
    members: &[Uuid],
    analyte_code: &str,
) -> Result<Option<String>, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT string_agg(DISTINCT r.upstream_release, ' / ' ORDER BY r.upstream_release) \
         FROM (SELECT DISTINCT ingest_run FROM drugref.lab_effect_label_evidence \
               WHERE subject_moiety = ANY($1) AND analyte_code = $2 \
                 AND role_read <> 'not_an_effect') e \
         JOIN drugref.ingest_run r ON r.ingest_run_id = e.ingest_run",
    )
    .bind(members)
    .bind(analyte_code)
    .fetch_one(connection)
    .await?)
}

/// Read the class record in one read-only snapshot, so the member list and the reach
/// digest cannot straddle a re-ingest of class membership.
pub(crate) async fn load_class(
    pool: &PgPool,
    target: &ClassLabEffectTarget,
) -> Result<ClassLabEffectRecord, AppError> {
    let mut snapshot = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
        .execute(&mut *snapshot)
        .await?;
    let record = load_class_in(&mut snapshot, target).await?;
    snapshot.commit().await?;
    Ok(record)
}

/// Read the class record on a caller-owned connection or transaction (so the write
/// path and signing can read their own uncommitted rows). 404 for an unknown class or
/// analyte; a class with no member is a record with no member rows.
pub(crate) async fn load_class_in(
    conn: &mut PgConnection,
    target: &ClassLabEffectTarget,
) -> Result<ClassLabEffectRecord, AppError> {
    let analyte = target.analyte_code.as_str();
    let (class_name, class_source, concept_type): (String, String, Option<String>) =
        sqlx::query_as(
            "SELECT class_name, source, concept_type FROM drugref.substance_class \
             WHERE class_uuid = $1",
        )
        .bind(target.class_uuid)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found("unknown class"))?;

    let rows = member_rows(&mut *conn, target.class_uuid, analyte).await?;
    let uuids: Vec<Uuid> = rows.iter().map(|m| m.moiety_uuid).collect();

    // All seven analytes, each with how many members have a reading on it; also the
    // analyte's existence check (an unknown code is not in this list). DISTINCT first,
    // then count: `count(DISTINCT ...)` sorted 442k evidence rows to disk (about 2x slower).
    let analytes: Vec<AnalyteChoice> = sqlx::query_as::<_, (String, String, i64)>(
        "SELECT la.analyte_code, la.display_name, count(e.subject_moiety) \
         FROM drugref.lab_analyte la \
         LEFT JOIN (SELECT DISTINCT analyte_code, subject_moiety \
                    FROM drugref.lab_effect_label_evidence \
                    WHERE subject_moiety = ANY($1) AND role_read <> 'not_an_effect') e \
                ON e.analyte_code = la.analyte_code \
         GROUP BY la.analyte_code, la.display_name ORDER BY la.analyte_code",
    )
    .bind(&uuids)
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(
        |(analyte_code, analyte_name, members_with_readings)| AnalyteChoice {
            analyte_code,
            analyte_name,
            members_with_readings,
        },
    )
    .collect();
    let analyte_name = analytes
        .iter()
        .find(|a| a.analyte_code == analyte)
        .map(|a| a.analyte_name.clone())
        .ok_or_else(|| AppError::not_found("unknown analyte"))?;

    let members = build_members(
        rows,
        readings_by_member(&mut *conn, &uuids, analyte).await?,
        own_rulings_by_member(&mut *conn, &uuids, analyte).await?,
        other_class_rulings_by_member(&mut *conn, &uuids, analyte, target.class_uuid).await?,
        analyte,
    );

    Ok(ClassLabEffectRecord {
        target_key: target.target_key(),
        class_uuid: target.class_uuid,
        class_name,
        class_source,
        concept_type,
        analyte_code: target.analyte_code.clone(),
        analyte_name,
        analytes,
        member_count: members.len() as i64,
        members,
        reach_digest: reach_digest(&mut *conn, target.class_uuid).await?,
        next_reviewed_against: release_of(&mut *conn, &uuids, analyte).await?,
        rulings: ruling_history(&mut *conn, "class", target.class_uuid, analyte).await?,
    })
}

/// `GET /v1/lab-effect-classes?q=`: classes a reviewer can rule on.
pub(crate) async fn search_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ClassSearchQuery>,
) -> Result<Json<ClassSearchResponse>, AppError> {
    authenticate_headers(&state, &headers).await?;
    Ok(Json(search(&state.pool, &query.q).await?))
}

/// `GET /v1/lab-effect-class-record?classUuid=&analyteCode=`: one class and analyte.
pub(crate) async fn record_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ClassLabEffectRecordQuery>,
) -> Result<Json<ClassLabEffectRecord>, AppError> {
    authenticate_headers(&state, &headers).await?;
    let target = ClassLabEffectTarget {
        class_uuid: query.class_uuid,
        analyte_code: query.analyte_code.trim().to_string(),
    };
    Ok(Json(load_class(&state.pool, &target).await?))
}

#[cfg(test)]
mod tests {
    use super::contains_pattern;

    /// LIKE wildcards and the escape character are matched literally.
    #[test]
    fn search_text_is_escaped_for_ilike() {
        assert_eq!(contains_pattern("ace"), "%ace%");
        assert_eq!(contains_pattern("50%_a\\b"), "%50\\%\\_a\\\\b%");
    }
}

//! Class-subject lab-effect review: class search and the class record read (#294).
//!
//! A class `holds` reaches every drug in `drugref.lab_effect_class_member` (db/090); a
//! class `does_not_hold` covers only the members in its snapshot that are still members
//! (`db/103`). The record shows each member's own label readings, its own rulings and
//! other classes' rulings, so the reviewer sees what the class ruling would say about
//! every drug, and under each live class "no" the members that joined after it
//! (`uncovered`, issue 321).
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
        readings_by_member, uncovered_by_ruling,
    },
    lab_effect_rows::RulingSubject,
    lab_effects::{label_release_of, ruling_history},
    signing::verification::read_snapshot,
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

/// Classes whose name contains `q` (case-insensitive) and that reach at least one drug,
/// most members first. A class that reaches none is listed too while a ruling of its own
/// stands: the ruling applies again if members return, so it must stay withdrawable
/// (#322). `q` is trimmed and must keep at least two characters.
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
                count(m.moiety_uuid) AS member_count \
         FROM drugref.substance_class sc \
         LEFT JOIN drugref.lab_effect_class_member m ON m.class_uuid = sc.class_uuid \
         WHERE sc.class_name ILIKE $1 \
         GROUP BY sc.class_uuid \
         HAVING count(m.moiety_uuid) > 0 \
             OR EXISTS (SELECT 1 FROM drugref.curated_lab_effect r \
                        WHERE r.subject_class_uuid = sc.class_uuid \
                          AND r.superseded_by IS NULL AND r.verdict <> 'withdrawn') \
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

/// The class's members, sorted, in ONE statement: the array Python's `snapshot_reach`
/// would store (empty when the class reaches no one).
pub(crate) async fn members_of(
    connection: &mut PgConnection,
    class_uuid: Uuid,
) -> Result<Vec<Uuid>, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT coalesce(array_agg(moiety_uuid ORDER BY moiety_uuid), '{}') \
         FROM drugref.lab_effect_class_member WHERE class_uuid = $1",
    )
    .bind(class_uuid)
    .fetch_one(connection)
    .await?)
}

/// A digest of a class's member UUIDs: the md5 of the UUIDs, sorted, joined by `,` (for
/// no member, the md5 of the empty string, `d41d8cd9...`). The record shows it and a
/// `holds` write echoes it back, so a membership change between read and write is caught
/// (spec §5.3). The ONE digest spelling: the record and the write both call it. The
/// sort is done here, in SQL, so the caller's order never matters.
pub(crate) async fn digest_of(
    connection: &mut PgConnection,
    members: &[Uuid],
) -> Result<String, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT md5(array_to_string(ARRAY(SELECT unnest($1::uuid[]) ORDER BY 1), ','))",
    )
    .bind(members)
    .fetch_one(connection)
    .await?)
}

/// Read the class record in one read-only snapshot, so the members and what is read
/// about them (readings, rulings, the release cited) cannot straddle a re-ingest.
pub(crate) async fn load_class(
    pool: &PgPool,
    class_uuid: Uuid,
    analyte: Option<&str>,
) -> Result<ClassLabEffectRecord, AppError> {
    let mut snapshot = read_snapshot(pool).await?;
    let record = load_class_in(&mut snapshot, class_uuid, analyte).await?;
    snapshot.commit().await?;
    Ok(record)
}

/// The analyte a class opens on when the reviewer named none: the one with readings from
/// the most members. A tie, and no reading at all, take the first in picker order.
fn default_analyte(analytes: &[AnalyteChoice]) -> Option<&AnalyteChoice> {
    // `min_by_key` keeps the FIRST of equals (`max_by_key` would keep the last).
    analytes
        .iter()
        .min_by_key(|a| std::cmp::Reverse(a.members_with_readings))
}

/// An analyte the class's own live ruling is on, if any (`withdrawn` states nothing). A
/// class with no reading left (or no member) opens on it: no evidence points at another
/// analyte, and the ruling would otherwise go unseen when it may need taking back (#322).
async fn standing_ruling_analyte(
    conn: &mut PgConnection,
    class_uuid: Uuid,
) -> Result<Option<String>, AppError> {
    Ok(sqlx::query_scalar(
        "SELECT analyte_code FROM drugref.curated_lab_effect \
         WHERE subject_class_uuid = $1 AND superseded_by IS NULL AND verdict <> 'withdrawn' \
         ORDER BY analyte_code LIMIT 1",
    )
    .bind(class_uuid)
    .fetch_optional(conn)
    .await?)
}

/// Read the class record on a caller-owned connection or transaction (so the write
/// path and signing can read their own uncommitted rows). 404 for an unknown class or
/// analyte; a class with no member is a record with no member rows. With no `analyte`
/// the record is about the `standing_ruling_analyte` if no member has a reading on any
/// analyte, else (or if no ruling stands) about the `default_analyte`.
///
/// Membership is read ONCE (`members_of`); the member list, every per-member read and
/// the reach digest all come from that one array. The write and signing call this in
/// their own READ COMMITTED transactions, where a second membership read could see an
/// ingest that committed in between and pair the old member list with the new digest
/// (the next `holds` would then pass the digest check for members nobody previewed).
pub(crate) async fn load_class_in(
    conn: &mut PgConnection,
    class_uuid: Uuid,
    analyte: Option<&str>,
) -> Result<ClassLabEffectRecord, AppError> {
    let (class_name, class_source, concept_type): (String, String, Option<String>) =
        sqlx::query_as(
            "SELECT class_name, source, concept_type FROM drugref.substance_class \
             WHERE class_uuid = $1",
        )
        .bind(class_uuid)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::not_found("unknown class"))?;

    let uuids = members_of(&mut *conn, class_uuid).await?;

    // Every analyte in `lab_analyte`, each with how many members have a reading on it;
    // also the analyte's existence check (an unknown code is not in this list). DISTINCT
    // first, then count: `count(DISTINCT ...)` sorted 442k evidence rows to disk (about
    // 2x slower).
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
    let requested = match analyte {
        None if analytes.iter().all(|a| a.members_with_readings == 0) => {
            standing_ruling_analyte(&mut *conn, class_uuid).await?
        }
        named => named.map(String::from),
    };
    let chosen = match requested {
        Some(code) => analytes.iter().find(|a| a.analyte_code == code),
        None => default_analyte(&analytes),
    }
    .ok_or_else(|| AppError::not_found("unknown analyte"))?;
    let analyte_name = chosen.analyte_name.clone();
    let target = ClassLabEffectTarget {
        class_uuid,
        analyte_code: chosen.analyte_code.clone(),
    };
    let analyte = target.analyte_code.as_str();

    let members = build_members(
        member_rows(&mut *conn, &uuids, analyte).await?,
        readings_by_member(&mut *conn, &uuids, analyte).await?,
        own_rulings_by_member(&mut *conn, &uuids, analyte).await?,
        other_class_rulings_by_member(&mut *conn, &uuids, analyte, class_uuid).await?,
        analyte,
    );

    let reach_digest = digest_of(&mut *conn, &uuids).await?;
    Ok(ClassLabEffectRecord {
        target_key: target.target_key(),
        class_uuid,
        class_name,
        class_source,
        concept_type,
        analyte_code: target.analyte_code.clone(),
        analyte_name,
        analytes,
        member_count: members.len() as i64,
        members,
        reach_digest,
        next_reviewed_against: label_release_of(&mut *conn, &uuids, analyte).await?,
        rulings: ruling_history(&mut *conn, RulingSubject::Class(class_uuid), analyte).await?,
        uncovered: Some(uncovered_by_ruling(&mut *conn, class_uuid, analyte, &uuids).await?),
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

/// `GET /v1/lab-effect-class-record?classUuid=&analyteCode=`: one class and analyte
/// (no `analyteCode`: the service picks one, see `load_class_in`).
pub(crate) async fn record_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ClassLabEffectRecordQuery>,
) -> Result<Json<ClassLabEffectRecord>, AppError> {
    authenticate_headers(&state, &headers).await?;
    let analyte = query.analyte_code.as_deref().map(str::trim);
    Ok(Json(
        load_class(&state.pool, query.class_uuid, analyte).await?,
    ))
}

#[cfg(test)]
mod default_analyte_tests;

#[cfg(test)]
mod no_cover_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// LIKE wildcards and the escape character are matched literally.
    #[test]
    fn search_text_is_escaped_for_ilike() {
        assert_eq!(contains_pattern("ace"), "%ace%");
        assert_eq!(contains_pattern("50%_a\\b"), "%50\\%\\_a\\\\b%");
    }

    /// Picker entries with these member counts, in the picker's order.
    fn choices(counts: &[(&str, i64)]) -> Vec<AnalyteChoice> {
        counts
            .iter()
            .map(|&(code, members_with_readings)| AnalyteChoice {
                analyte_code: code.into(),
                analyte_name: code.to_uppercase(),
                members_with_readings,
            })
            .collect()
    }

    /// Most members wins; a tie, and no reading at all, take the first in picker order.
    #[test]
    fn the_default_analyte_has_the_most_member_readings() {
        let pick = |counts: &[(&str, i64)]| {
            default_analyte(&choices(counts)).map(|a| a.analyte_code.clone())
        };
        let most = pick(&[("creatinine", 2), ("inr", 9), ("sodium", 4)]);
        assert_eq!(most.as_deref(), Some("inr"));
        let tied = pick(&[("creatinine", 0), ("potassium", 3), ("sodium", 3)]);
        assert_eq!(tied.as_deref(), Some("potassium"));
        let none = pick(&[("creatinine", 0), ("sodium", 0)]);
        assert_eq!(none.as_deref(), Some("creatinine"));
        assert_eq!(pick(&[]), None);
    }

    /// The endpoint accepts a request that names no analyte.
    #[test]
    fn the_record_query_may_omit_the_analyte() {
        let uri = "/v1/lab-effect-class-record?classUuid=00000000-0000-0000-0000-000000000000";
        let query = Query::<ClassLabEffectRecordQuery>::try_from_uri(&uri.parse().expect("uri"))
            .expect("a query without analyteCode");
        assert_eq!(query.analyte_code, None);
    }
}

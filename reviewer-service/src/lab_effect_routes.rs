//! Lab-effect routes kept out of `lib.rs` (which sits at its size cap): the drug and class
//! ruling previews (issue 321) and the three class routes (#294). `router()` merges them with one
//! `.merge(lab_effect_routes::routes())`; `router_auth_tests.rs` counts the routes here
//! together with `router()`'s, so each must also be listed in its request list.

use axum::{
    extract::State,
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use reviewer_domain::{CreateLabEffectRulingRequest, NoEffectPreview};

use crate::{
    authenticate_headers, class_lab_effect_write, class_lab_effects, lab_effect_write, AppError,
    AppState,
};

/// The lab-effect routes `router()` merges in.
pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/v1/lab-effect-rulings/preview",
            post(preview_lab_effect_ruling),
        )
        .route(
            "/v1/lab-effect-classes",
            get(class_lab_effects::search_handler),
        )
        .route(
            "/v1/lab-effect-class-record",
            get(class_lab_effects::record_handler),
        )
        .route(
            "/v1/lab-effect-class-rulings",
            post(class_lab_effect_write::create_handler),
        )
        .route(
            "/v1/lab-effect-class-rulings/preview",
            post(class_lab_effect_write::preview_handler),
        )
}

/// Dry-run one drug ruling write and return which drugs it would give "no effect" (200
/// with a `NoEffectPreview`). Writes nothing. Same authentication and validation as the
/// write route `POST /v1/lab-effect-rulings` it previews, so the preview refuses exactly
/// what the write refuses; the request's `expectedNoEffectDigest` is ignored here.
async fn preview_lab_effect_ruling(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<CreateLabEffectRulingRequest>,
) -> Result<Json<NoEffectPreview>, AppError> {
    let authenticated = authenticate_headers(&state, &headers).await?;
    let input = input
        .validate()
        .map_err(|error| AppError::bad_request(error.0))?;
    Ok(Json(
        lab_effect_write::preview(&state.pool, &input, &authenticated.reviewer.full_name).await?,
    ))
}

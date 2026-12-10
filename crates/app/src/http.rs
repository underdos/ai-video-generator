//! The `serve` role's HTTP surface: health endpoint, Production files,
//! Character References (served and uploaded), Recording Gate takes, live
//! Production updates, and the Leptos UI, all behind the access guard.

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, FromRef, Multipart, Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use db::PgPool;
use leptos::config::LeptosOptions;
use leptos::prelude::provide_context;
use leptos_axum::{LeptosRoutes, generate_route_list};
use serde_json::{Value, json};
use studio::{
    CharacterError, MAX_REFERENCE_UPLOAD_BYTES, NicheAssetError, NicheAssetUpload, Studio,
};
use tower_http::services::ServeFile;
use tower_http::trace::TraceLayer;
use web::niche_assets::{AssetUploadReply, DESCRIPTION_FIELD, FILE_FIELD};
use web::recording_gate::TakeOutcome;
use web::recording_gate::convert::take_outcome;
use web::recurring_characters::{CHARACTER_REFERENCE_ROUTE, UPLOAD_FIELD, UploadOutcome};

use crate::access;
use crate::live::{self, Live};
use crate::scene_assets;

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    leptos: LeptosOptions,
    studio: Studio,
    live: Live,
}

impl FromRef<AppState> for LeptosOptions {
    fn from_ref(state: &AppState) -> Self {
        state.leptos.clone()
    }
}

impl FromRef<AppState> for Live {
    fn from_ref(state: &AppState) -> Self {
        state.live.clone()
    }
}

impl FromRef<AppState> for Studio {
    fn from_ref(state: &AppState) -> Self {
        state.studio.clone()
    }
}

pub fn router(pool: PgPool, studio: Studio, live: Live, leptos: LeptosOptions) -> Router {
    let routes = generate_route_list(web::App);
    let state = AppState {
        studio,
        live,
        pool,
        leptos: leptos.clone(),
    };
    // Server functions reach Studio through the Leptos context.
    let studio = state.studio.clone();
    let provide_studio = move || provide_context(studio.clone());
    Router::new()
        .route("/health", get(health))
        .route(web::productions::MEDIA_ROUTE, get(production_file))
        .route(
            CHARACTER_REFERENCE_ROUTE,
            get(character_reference)
                .post(upload_character_reference)
                // Room for the image and the multipart framing around it.
                .layer(DefaultBodyLimit::max(
                    MAX_REFERENCE_UPLOAD_BYTES + 64 * 1024,
                )),
        )
        .route(
            web::recording_gate::TAKE_ROUTE,
            post(upload_take)
                // Room for the take and the multipart framing around it.
                .layer(DefaultBodyLimit::max(studio::MAX_TAKE_BYTES + 64 * 1024)),
        )
        .route(
            web::niche_assets::ASSET_UPLOAD_ROUTE,
            post(upload_niche_asset)
                // Room for the file and the multipart framing around it.
                .layer(DefaultBodyLimit::max(
                    studio::MAX_NICHE_ASSET_BYTES + 64 * 1024,
                )),
        )
        .route(web::niche_style::VOICE_PREVIEW_ROUTE, get(voice_preview))
        .route(web::live::LIVE_PATH, get(live::events))
        .merge(scene_assets::routes())
        .leptos_routes_with_context(&state, routes, provide_studio, move || {
            web::shell(leptos.clone())
        })
        .fallback(leptos_axum::file_and_error_handler::<AppState, _>(
            web::shell,
        ))
        .layer(middleware::from_fn_with_state(
            state.clone(),
            access::require_operator,
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// `GET /health`: 200 when the app and its database are healthy, else 503.
async fn health(State(state): State<AppState>) -> (StatusCode, Json<Value>) {
    let database = match db::status(&state.pool).await {
        db::Status::Available { pending_migrations } => {
            json!({ "status": "ok", "pending_migrations": pending_migrations })
        }
        db::Status::Unavailable => json!({ "status": "unavailable" }),
    };
    let healthy = database["status"] == "ok";
    let body = json!({
        "status": if healthy { "ok" } else { "degraded" },
        "version": env!("CARGO_PKG_VERSION"),
        "database": database,
    });
    let code = if healthy {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (code, Json(body))
}

/// `GET /media/produksi/{id}/{*key}`: a file the Production `id` recorded
/// (a still, a Scene's audio, the Final Video), with range requests so
/// audio and video can seek. 404 for any key the Production did not record.
async fn production_file(
    State(studio): State<Studio>,
    Path((id, key)): Path<(i64, String)>,
    request: Request,
) -> Response {
    let path = studio.production_asset(id.into(), &key).await;
    serve_file(path, request, "a Production file").await
}

/// `GET /media/characters/{id}/reference`: the Recurring Character's
/// current Character Reference. 404 when it has none.
async fn character_reference(
    State(studio): State<Studio>,
    Path(id): Path<i64>,
    request: Request,
) -> Response {
    let path = studio.character_reference_file(id.into()).await;
    serve_file(path, request, "a Character Reference").await
}

/// `GET /media/voices/{voice}/preview`: a sample of a voice whose provider
/// has none of its own (Azure Speech), made on first request. 404 for
/// other voices or when the provider cannot make one now.
async fn voice_preview(
    State(studio): State<Studio>,
    Path(voice): Path<String>,
    request: Request,
) -> Response {
    let path = studio.voice_preview(&voice).await;
    serve_file(path, request, "a voice preview").await
}

/// Serves the file Studio found at `path` (with range requests); 404 when
/// there is none. `what` names it in the log.
async fn serve_file(
    path: Result<Option<std::path::PathBuf>, studio::Error>,
    request: Request,
    what: &str,
) -> Response {
    match path {
        Ok(Some(path)) => match ServeFile::new(path).try_call(request).await {
            Ok(response) => response.map(Body::new),
            Err(error) => {
                tracing::error!(%error, "could not read {what}");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            }
        },
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(%error, "could not look up {what}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// `POST /media/characters/{id}/reference` (multipart, field `file`): an
/// uploaded Character Reference. Redirects back to the Niche's
/// *Characters* tab, saying how the upload went.
async fn upload_character_reference(
    State(studio): State<Studio>,
    Path(id): Path<i64>,
    mut form: Multipart,
) -> Response {
    let niche = match studio.recurring_character(id.into()).await {
        Ok(Some(character)) => character.niche.get(),
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(error) => {
            tracing::error!(%error, "could not look up a Recurring Character");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let outcome = match uploaded_file(&mut form).await {
        Ok(Some(bytes)) => match studio.upload_character_reference(id.into(), &bytes).await {
            Ok(()) => UploadOutcome::Uploaded,
            Err(CharacterError::UnsupportedImage) => UploadOutcome::Unsupported,
            Err(CharacterError::TooLarge) => UploadOutcome::TooLarge,
            Err(CharacterError::Generating) => UploadOutcome::Generating,
            Err(error) => {
                tracing::error!(%error, "could not store a Character Reference");
                UploadOutcome::Failed
            }
        },
        Ok(None) => UploadOutcome::Unsupported,
        Err(outcome) => outcome,
    };
    Redirect::to(&outcome.redirect(niche, id)).into_response()
}

/// `POST /media/niches/{id}/assets` (multipart, fields `file` and
/// `description`): an asset for the Niche's library. Answers with a JSON
/// `AssetUploadReply`, whose message is for the Operator.
async fn upload_niche_asset(
    State(studio): State<Studio>,
    Path(id): Path<i64>,
    mut form: Multipart,
) -> Json<AssetUploadReply> {
    let refuse = |error: NicheAssetError| {
        Json(AssetUploadReply {
            ok: false,
            message: error.message(),
        })
    };
    let mut file: Option<(String, Vec<u8>)> = None;
    let mut description = String::new();
    loop {
        let field = match form.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return refuse(NicheAssetError::TooLarge);
            }
            Err(error) => {
                tracing::warn!(%error, "could not read an asset upload");
                return refuse(NicheAssetError::Studio(studio::Error::Internal(
                    error.to_string(),
                )));
            }
        };
        let name = field.name().map(str::to_owned);
        let file_name = field.file_name().map(str::to_owned);
        let bytes = match field.bytes().await {
            Ok(bytes) => bytes,
            Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return refuse(NicheAssetError::TooLarge);
            }
            Err(error) => {
                tracing::warn!(%error, "could not read an asset upload");
                return refuse(NicheAssetError::Studio(studio::Error::Internal(
                    error.to_string(),
                )));
            }
        };
        match name.as_deref() {
            Some(FILE_FIELD) => file = Some((file_name.unwrap_or_default(), bytes.to_vec())),
            Some(DESCRIPTION_FIELD) => description = String::from_utf8_lossy(&bytes).into_owned(),
            _ => {}
        }
    }
    let Some((file_name, bytes)) = file else {
        return refuse(NicheAssetError::Unsupported);
    };
    let upload = NicheAssetUpload {
        file_name,
        description,
        bytes,
    };
    match studio.upload_niche_asset(id.into(), upload).await {
        Ok(asset) => Json(AssetUploadReply {
            ok: true,
            message: format!("{} diunggah.", asset.name),
        }),
        Err(error) => {
            if matches!(error, NicheAssetError::Studio(_)) {
                tracing::error!(%error, "could not store a Niche asset");
            }
            refuse(error)
        }
    }
}

/// `POST /media/rekaman/{production}/{line}` (multipart, field `file`): a
/// take for a Recorded Line, recorded in the browser or uploaded as a
/// file. Answers with a JSON `TakeOutcome`.
async fn upload_take(
    State(studio): State<Studio>,
    Path((production, line)): Path<(i64, i64)>,
    mut form: Multipart,
) -> Json<TakeOutcome> {
    let outcome = match uploaded_take(&mut form).await {
        Ok(Some(bytes)) => take_outcome(
            studio
                .record_take(production.into(), line.into(), &bytes)
                .await,
        ),
        Ok(None) => TakeOutcome::Unsupported,
        Err(outcome) => outcome,
    };
    Json(outcome)
}

/// The bytes of the form's take field, if it has one.
async fn uploaded_take(form: &mut Multipart) -> Result<Option<Vec<u8>>, TakeOutcome> {
    uploaded_file(form).await.map_err(|outcome| match outcome {
        UploadOutcome::TooLarge => TakeOutcome::TooLarge,
        _ => TakeOutcome::Failed,
    })
}

/// The bytes of the form's `file` field, if it has one.
async fn uploaded_file(form: &mut Multipart) -> Result<Option<Vec<u8>>, UploadOutcome> {
    loop {
        match form.next_field().await {
            Ok(Some(field)) if field.name() == Some(UPLOAD_FIELD) => {
                return match field.bytes().await {
                    Ok(bytes) => Ok(Some(bytes.to_vec())),
                    Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                        Err(UploadOutcome::TooLarge)
                    }
                    Err(error) => {
                        tracing::warn!(%error, "could not read an uploaded file");
                        Err(UploadOutcome::Failed)
                    }
                };
            }
            Ok(Some(_)) => {}
            Ok(None) => return Ok(None),
            Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return Err(UploadOutcome::TooLarge);
            }
            Err(error) => {
                tracing::warn!(%error, "could not read an upload form");
                return Err(UploadOutcome::Failed);
            }
        }
    }
}

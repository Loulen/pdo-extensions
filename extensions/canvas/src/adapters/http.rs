//! The HTTP API of `canvas`, served under `/ext/canvas/`: the versioned
//! contract `/ext/canvas/v1/…`, the UI bundle, and `/ext/canvas`, which says
//! which versions of the API are served. Reference: `docs/api-v1.md`.
//!
//! Errors: `{"error": <slug>, "message"}` with `invalid` (400), `not_found`
//! (404), `conflict` (409), `internal` (500); a refusal of the Host is the
//! core's, 403 `{"error": "operation_refused", "message", "reason",
//! "sentence"}`: a person reads `sentence`, never `reason`.

use std::sync::Arc;

use pdo_extension_kit::axum::body::Bytes;
use pdo_extension_kit::axum::extract::rejection::{JsonRejection, QueryRejection};
use pdo_extension_kit::axum::extract::{DefaultBodyLimit, Path, Query, State};
use pdo_extension_kit::axum::http::{header, HeaderMap, StatusCode};
use pdo_extension_kit::axum::response::{IntoResponse, Response};
use pdo_extension_kit::axum::routing::{get, post, put};
use pdo_extension_kit::axum::{Extension, Json, Router};
use pdo_extension_kit::serde_json::{json, Value};
use pdo_extension_kit::Actor;
use serde::Deserialize;

use crate::application::{App, CanvasError, ExportFormat, ListFilter, NewNode, NodeChange};
use crate::domain::image::{Rect, SVG_MAX};
use crate::domain::scene::FILE_MAX;
use crate::domain::send::SEND_MAX;
use crate::domain::{CopyChoice, NodeConfig, NodeKind};

use super::{live, ui};

/// The versions of the API this router serves.
pub const VERSIONS: &[&str] = &["v1"];

/// The largest scene a save takes (its JSON), in bytes.
const SCENE_MAX: usize = 64 * 1024 * 1024;

/// The router of `canvas`, to nest under `/ext/canvas` (the core does).
pub fn router(app: Arc<App>) -> Router {
    Router::new()
        .route("/", get(home))
        .route(ui::FILES_PATH, get(ui::file))
        .route(ui::ICON_PATH, get(ui::icon))
        .route("/v1/canvases", get(list).post(create))
        .route("/v1/canvases/{id}", get(read).patch(rename).delete(purge))
        .route("/v1/canvases/{id}/project", put(attach))
        .route("/v1/canvases/{id}/trash", post(trash))
        .route("/v1/canvases/{id}/restore", post(restore))
        .route("/v1/trash", get(list_trash))
        .route("/v1/rights", get(rights))
        .route("/v1/events", get(live::events))
        .route("/v1/canvases/{id}/live", get(live::connect))
        .route(
            "/v1/canvases/{id}/scene",
            get(scene)
                .post(save_scene)
                .layer(DefaultBodyLimit::max(SCENE_MAX)),
        )
        .route(
            "/v1/canvases/{id}/files/{file}",
            get(file)
                .put(put_file)
                .layer(DefaultBodyLimit::max(FILE_MAX + 1024)),
        )
        .route(
            "/v1/canvases/{id}/render",
            get(render)
                .put(put_render)
                // The SVG travels as a JSON string: escaped, it may grow.
                .layer(DefaultBodyLimit::max(2 * SVG_MAX + 1024 * 1024)),
        )
        .route("/v1/canvases/{id}/nodes", get(nodes).post(create_node))
        .route("/v1/nodes/{id}", get(node).patch(change_node))
        .route("/v1/nodes/{id}/start", post(start_node))
        .route("/v1/nodes/{id}/terminate", post(terminate_node))
        .route("/v1/nodes/{id}/relaunch", post(relaunch_node))
        .route("/v1/nodes/{id}/resume", post(resume_node))
        .route("/v1/nodes/{id}/copy", post(copy_node))
        .route("/v1/caller/node", get(caller_node))
        .route(COUNTER_PATH, get(counter))
        .route("/v1/send-targets", get(send_targets))
        .route(
            "/v1/nodes/{id}/send",
            post(send).layer(DefaultBodyLimit::max(SEND_MAX + 1024)),
        )
        .route("/v1/nodes/{id}/images/{file}", get(sent_image))
        .route("/v1/canvases/{id}/view", get(view))
        .route("/v1/canvases/{id}/export", get(export))
        .with_state(app)
}

/// Where the core reads the counter of the « Canvas » icon, under
/// `/ext/canvas`.
pub const COUNTER_PATH: &str = "/v1/counter";

/// The Actor of a request, as the core identified it; the local operator
/// when nothing is said (a router called outside the core).
pub(super) type Caller = Option<Extension<Actor>>;

pub(super) fn actor(caller: Caller) -> Actor {
    caller.map_or(Actor::LocalOperator, |Extension(actor)| actor)
}

/// An error, as the API answers it.
pub struct ApiError(CanvasError);

impl From<CanvasError> for ApiError {
    fn from(error: CanvasError) -> Self {
        Self(error)
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self(CanvasError::Invalid(rejection.body_text()))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, slug) = match &self.0 {
            CanvasError::Denied(denied) => return denied.clone().into_response(),
            CanvasError::Invalid(_) => (StatusCode::BAD_REQUEST, "invalid"),
            CanvasError::NotFound(_) => (StatusCode::NOT_FOUND, "not_found"),
            CanvasError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            CanvasError::Unavailable(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
            CanvasError::Storage(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        (
            status,
            Json(json!({ "error": slug, "message": self.0.to_string() })),
        )
            .into_response()
    }
}

type Answer = Result<Response, ApiError>;

fn ok(value: impl serde::Serialize) -> Answer {
    Ok(Json(value).into_response())
}

async fn home() -> Json<Value> {
    Json(json!({ "extension": crate::ID, "api": VERSIONS }))
}

#[derive(Deserialize, Default)]
struct ListQuery {
    /// `<id>`, or `none` for the Canvases of no Projet.
    project: Option<String>,
}

fn project_filter(project: Option<String>) -> Option<Option<String>> {
    project.map(|p| {
        if p == "none" || p.is_empty() {
            None
        } else {
            Some(p)
        }
    })
}

async fn list(
    State(app): State<Arc<App>>,
    caller: Caller,
    Query(query): Query<ListQuery>,
) -> Answer {
    let filter = ListFilter {
        trash: false,
        project: project_filter(query.project),
    };
    ok(app.list(&actor(caller), &filter)?)
}

async fn list_trash(
    State(app): State<Arc<App>>,
    caller: Caller,
    Query(query): Query<ListQuery>,
) -> Answer {
    let filter = ListFilter {
        trash: true,
        project: project_filter(query.project),
    };
    ok(app.list(&actor(caller), &filter)?)
}

#[derive(Deserialize)]
struct NewCanvas {
    name: String,
    #[serde(default)]
    project_id: Option<String>,
}

async fn create(
    State(app): State<Arc<App>>,
    caller: Caller,
    body: Result<Json<NewCanvas>, JsonRejection>,
) -> Answer {
    let Json(body) = body?;
    let canvas = app.create(&actor(caller), &body.name, body.project_id.as_deref())?;
    Ok((StatusCode::CREATED, Json(canvas)).into_response())
}

async fn read(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    ok(app.get(&actor(caller), &id)?)
}

#[derive(Deserialize)]
struct Rename {
    name: String,
}

async fn rename(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Result<Json<Rename>, JsonRejection>,
) -> Answer {
    let Json(body) = body?;
    ok(app.rename(&actor(caller), &id, &body.name)?)
}

#[derive(Deserialize)]
struct Attach {
    /// `null`: no Projet.
    project_id: Option<String>,
}

async fn attach(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Result<Json<Attach>, JsonRejection>,
) -> Answer {
    let Json(body) = body?;
    ok(app.attach(&actor(caller), &id, body.project_id.as_deref())?)
}

async fn trash(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    ok(app.trash(&actor(caller), &id).await?)
}

async fn restore(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    ok(app.restore(&actor(caller), &id)?)
}

async fn purge(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    app.purge(&actor(caller), &id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize, Default)]
struct RightsQuery {
    /// The Projet a creation would be in; absent: none.
    project: Option<String>,
}

async fn rights(
    State(app): State<Arc<App>>,
    caller: Caller,
    Query(query): Query<RightsQuery>,
) -> Answer {
    let refusal = app.create_refusal(&actor(caller), query.project.as_deref());
    ok(json!({
        "create": refusal.is_none(),
        "refusals": match refusal {
            Some(sentence) => json!({ "create": sentence }),
            None => json!({}),
        },
    }))
}

async fn nodes(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    ok(app.nodes(&actor(caller), &id)?)
}

/// What a node's form sends: each field absent keeps what is there (a new
/// node: its default); `folder: null` is the default folder, `repository: null`
/// the Projet's primary one, `branch: null` the repository's default one.
#[derive(Deserialize, Default)]
struct NodeForm {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, deserialize_with = "present")]
    folder: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    repository: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    branch: Option<Option<String>>,
    #[serde(default)]
    no_repository: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    harness: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    model: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    effort: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    prompt: Option<Option<String>>,
}

/// A field given, `null` included (`Some(None)`); absent is `None`, by
/// `default`.
fn present<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

impl NodeForm {
    fn configures(&self) -> bool {
        self.harness.is_some()
            || self.model.is_some()
            || self.effort.is_some()
            || self.prompt.is_some()
    }

    /// The configuration it gives over `base`.
    fn config(&self, base: NodeConfig) -> NodeConfig {
        NodeConfig {
            harness: self.harness.clone().unwrap_or(base.harness),
            model: self.model.clone().unwrap_or(base.model),
            effort: self.effort.clone().unwrap_or(base.effort),
            prompt: self.prompt.clone().unwrap_or(base.prompt),
        }
    }

    /// The change it makes to the node `id`.
    fn change(self, app: &App, actor: &Actor, id: &str) -> Result<NodeChange, CanvasError> {
        let config = if self.configures() {
            Some(self.config(app.node(actor, id)?.config))
        } else {
            None
        };
        Ok(NodeChange {
            name: self.name,
            folder: self.folder,
            repository: self.repository,
            branch: self.branch,
            no_repository: self.no_repository,
            config,
        })
    }
}

async fn create_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Result<Json<NodeForm>, JsonRejection>,
) -> Answer {
    let Json(form) = body?;
    form.kind
        .as_deref()
        .map(NodeKind::parse)
        .transpose()
        .map_err(CanvasError::from)?;
    let new = NewNode {
        name: form.name.clone(),
        folder: form.folder.clone().flatten(),
        copy: CopyChoice {
            repository: form.repository.clone().flatten(),
            branch: form.branch.clone().flatten(),
            no_repository: form.no_repository.unwrap_or_default(),
        },
        config: form.config(NodeConfig::default()),
    };
    let node = app.create_node(&actor(caller), &id, new)?;
    Ok((StatusCode::CREATED, Json(node)).into_response())
}

async fn node(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    ok(app.node(&actor(caller), &id)?)
}

async fn change_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Result<Json<NodeForm>, JsonRejection>,
) -> Answer {
    let Json(form) = body?;
    let actor = actor(caller);
    let change = form.change(&app, &actor, &id)?;
    ok(app.change_node(&actor, &id, change).await?)
}

/// Its body, the form of the node, is optional: an empty one starts it as
/// it is.
async fn start_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> Answer {
    let form: NodeForm = if body.iter().all(u8::is_ascii_whitespace) {
        NodeForm::default()
    } else {
        pdo_extension_kit::serde_json::from_slice(&body)
            .map_err(|e| CanvasError::Invalid(format!("the form of the node: {e}")))?
    };
    let actor = actor(caller);
    let change = form.change(&app, &actor, &id)?;
    ok(app.start_node(&actor, &id, change).await?)
}

async fn terminate_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Answer {
    ok(app.terminate_node(&actor(caller), &id).await?)
}

async fn relaunch_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Answer {
    ok(app.relaunch_node(&actor(caller), &id).await?)
}

/// What a node set aside is resumed with.
#[derive(Deserialize, Default)]
struct Resume {
    /// What its agent reads first; absent: nothing.
    #[serde(default)]
    answer: Option<String>,
}

/// Its body, the answer, is optional.
async fn resume_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Bytes,
) -> Answer {
    let resume: Resume = if body.iter().all(u8::is_ascii_whitespace) {
        Resume::default()
    } else {
        pdo_extension_kit::serde_json::from_slice(&body)
            .map_err(|e| CanvasError::Invalid(format!("the answer to the node: {e}")))?
    };
    ok(app
        .resume_node(&actor(caller), &id, resume.answer.as_deref())
        .await?)
}

/// Where a copy of a node goes: a Canvas.
#[derive(Deserialize)]
struct NodeCopy {
    canvas_id: String,
}

async fn copy_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Result<Json<NodeCopy>, JsonRejection>,
) -> Answer {
    let Json(body) = body?;
    let node = app.copy_node(&actor(caller), &id, &body.canvas_id)?;
    Ok((StatusCode::CREATED, Json(node)).into_response())
}

/// The counter of the « Canvas » icon, for the caller.
async fn counter(State(app): State<Arc<App>>, caller: Caller) -> Answer {
    ok(app.counter(&actor(caller))?)
}

#[derive(Debug, Default, Deserialize)]
struct CallerQuery {
    /// The folder the call is made from.
    cwd: Option<std::path::PathBuf>,
}

/// The node the caller's session holds: a node's agent asking for its own.
async fn caller_node(
    State(app): State<Arc<App>>,
    caller: Caller,
    Query(query): Query<CallerQuery>,
) -> Answer {
    ok(app.caller_node(&actor(caller), query.cwd.as_deref())?)
}

/// The Agent nodes a selection may go to.
async fn send_targets(State(app): State<Arc<App>>, caller: Caller) -> Answer {
    ok(app.send_targets(&actor(caller))?)
}

#[derive(Deserialize, Default)]
struct SendQuery {
    /// What the image is named after (`selection`, the file sent).
    name: Option<String>,
}

/// The body: the image, raw. Its kind is read from its bytes.
async fn send(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    query: Result<Query<SendQuery>, QueryRejection>,
    body: Bytes,
) -> Answer {
    let Query(query) = query.unwrap_or_default();
    ok(app
        .send_to_node(&actor(caller), &id, query.name.as_deref(), &body)
        .await?)
}

/// An image sent to a node, as its agent reads it, wherever it works.
async fn sent_image(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path((id, file)): Path<(String, String)>,
) -> Answer {
    let bytes = app.sent_image(&actor(caller), &id, &file)?;
    let mime_type = match crate::domain::send::image_extension(&bytes) {
        Ok("jpg") => "image/jpeg".to_string(),
        Ok(extension) => format!("image/{extension}"),
        Err(_) => "application/octet-stream".to_string(),
    };
    Ok((
        [
            (header::CONTENT_TYPE, mime_type),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize, Default)]
struct SceneQuery {
    /// Also the deleted Elements (`true`).
    #[serde(default)]
    deleted: bool,
}

async fn scene(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    Query(query): Query<SceneQuery>,
) -> Answer {
    ok(app.scene(&actor(caller), &id, query.deleted)?)
}

#[derive(Deserialize)]
struct SceneSave {
    elements: Vec<Value>,
    #[serde(default)]
    background: Option<String>,
}

/// The header a browser open live puts on its saves: its session, which the
/// relay skips (it has the Elements already).
pub const SESSION_HEADER: &str = "x-canvas-session";

async fn save_scene(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Result<Json<SceneSave>, JsonRejection>,
) -> Answer {
    let Json(body) = body?;
    let origin = headers.get(SESSION_HEADER).and_then(|v| v.to_str().ok());
    let outcome = app
        .save_scene(&actor(caller), &id, body.elements, body.background, origin)
        .await?;
    ok(json!({
        "applied": outcome.applied.len(),
        "scene_version": outcome.scene_version,
        "stale": outcome.stale.iter().map(|e| &e.data).collect::<Vec<_>>(),
    }))
}

async fn file(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path((id, file_id)): Path<(String, String)>,
) -> Answer {
    let (meta, bytes) = app.file(&actor(caller), &id, &file_id)?;
    Ok((
        [
            (header::CONTENT_TYPE, meta.mime_type),
            // A file never changes under its id.
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable".to_string(),
            ),
            // An SVG uploaded by someone never runs as a page of the daemon.
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox".to_string(),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn put_file(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path((id, file_id)): Path<(String, String)>,
    headers: HeaderMap,
    bytes: Bytes,
) -> Answer {
    let mime_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let new = app.put_file(&actor(caller), &id, &file_id, mime_type, &bytes)?;
    Ok(if new {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    }
    .into_response())
}

#[derive(Deserialize)]
struct NewRender {
    /// The version of the scene the SVG shows.
    scene_version: i64,
    /// Where its top left corner lies in the Canvas.
    x: f64,
    y: f64,
    svg: String,
}

async fn put_render(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    body: Result<Json<NewRender>, JsonRejection>,
) -> Answer {
    let Json(body) = body?;
    let actor = actor(caller);
    ok(blocking(move || {
        app.put_render(&actor, &id, body.scene_version, (body.x, body.y), body.svg)
    })
    .await?)
}

/// `work` off the runtime's threads: reading an SVG of up to 64 MB, or
/// rasterizing one, takes a while.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CanvasError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| ApiError(CanvasError::Storage(e.to_string())))?
        .map_err(ApiError)
}

async fn render(State(app): State<Arc<App>>, caller: Caller, Path(id): Path<String>) -> Answer {
    ok(app.render(&actor(caller), &id)?)
}

/// The headers of a PNG of `view`: what it shows, every rectangle as
/// `x,y,w,h` in the Canvas's coordinates.
pub mod view_headers {
    /// Where the Canvas's image lies: its bounds.
    pub const BOUNDS: &str = "x-canvas-bounds";
    /// The part of the Canvas the PNG shows: the bounds, or the zone.
    pub const AREA: &str = "x-canvas-area";
    /// The size of the PNG, `w,h` in pixels.
    pub const PIXELS: &str = "x-canvas-pixels";
    /// Pixels per unit of the Canvas.
    pub const SCALE: &str = "x-canvas-scale";
    /// The version of the scene the image shows.
    pub const SCENE_VERSION: &str = "x-canvas-scene-version";
    /// The version of the scene now.
    pub const CURRENT_VERSION: &str = "x-canvas-current-version";
}

fn rect(r: &Rect) -> String {
    format!("{},{},{},{}", r.x, r.y, r.width, r.height)
}

#[derive(Deserialize, Default)]
struct ViewQuery {
    /// `x,y,w,h`, in the Canvas's coordinates.
    zone: Option<String>,
}

async fn view(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    query: Result<Query<ViewQuery>, QueryRejection>,
) -> Answer {
    let Query(query) = query
        .map_err(|_| CanvasError::Invalid("`zone` is x,y,w,h in canvas coordinates".into()))?;
    let actor = actor(caller);
    let picture = blocking(move || app.picture(&actor, &id, query.zone.as_deref())).await?;
    Ok((
        [
            (header::CONTENT_TYPE.as_str(), "image/png".to_string()),
            (header::CACHE_CONTROL.as_str(), "no-store".to_string()),
            (view_headers::BOUNDS, rect(&picture.render.bounds)),
            (view_headers::AREA, rect(&picture.area)),
            (
                view_headers::PIXELS,
                format!("{},{}", picture.pixels.0, picture.pixels.1),
            ),
            (view_headers::SCALE, picture.scale.to_string()),
            (
                view_headers::SCENE_VERSION,
                picture.render.scene_version.to_string(),
            ),
            (
                view_headers::CURRENT_VERSION,
                picture.render.canvas_scene_version.to_string(),
            ),
        ],
        picture.png,
    )
        .into_response())
}

#[derive(Deserialize)]
struct ExportQuery {
    format: String,
}

async fn export(
    State(app): State<Arc<App>>,
    caller: Caller,
    Path(id): Path<String>,
    query: Result<Query<ExportQuery>, QueryRejection>,
) -> Answer {
    let Query(query) =
        query.map_err(|_| CanvasError::Invalid("`format` is png, svg or excalidraw".into()))?;
    let format = ExportFormat::parse(&query.format)?;
    let actor = actor(caller);
    let export = blocking(move || app.export(&actor, &id, format)).await?;
    // An attachment, never a page: an SVG drawn by someone never runs here.
    let disposition = format!(
        "attachment; filename=\"{}\"; filename*=UTF-8''{}",
        export
            .file_name
            .replace(|c: char| !c.is_ascii() || c == '"', "_"),
        percent(&export.file_name)
    );
    Ok((
        [
            (header::CONTENT_TYPE, format.mime_type().to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; sandbox".to_string(),
            ),
        ],
        export.bytes,
    )
        .into_response())
}

/// `value` percent-encoded (RFC 5987), but for the unreserved characters.
fn percent(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

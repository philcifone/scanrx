//! HTTP routes and the access token (SPEC 7 and 9).
//!
//! The token guard is photoRx's (`crates/photorx/src/api.rs`, itself
//! glitchRx's), kept behaviorally identical: a cookie, or `?token=` once,
//! which sets the cookie and redirects to the clean URL.

use crate::sync::Grab;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::assets;
use crate::browse::{BrowseError, Places};
use crate::docs::{self, Docs, Render, Used};
use crate::flatbed::{Glass, Tone};
use crate::holder::{Area, ContactFrame, Station};
use crate::settings::{Settings, Store};
use crate::thumbs::Thumbs;

/// Shared server state.
pub struct AppState {
    pub token: Option<String>,
    /// The token cookie's name, which carries the port.
    pub cookie: String,
    /// Where Open may browse.
    pub places: Places,
    /// The open files.
    pub docs: Docs,
    /// The scanner, its one job and the last holder preview.
    pub station: Station,
    /// settings.toml.
    pub settings: Store,
    /// Heavy work under way: at most HEAVY at once (`heavy`).
    pub heavy: tokio::sync::Semaphore,
    /// Open's thumbnails (thumbs.rs).
    pub thumbs: Thumbs,
}

pub type Shared = Arc<AppState>;

/// The token cookie's name for a server on `port`. Browsers keep cookies
/// per host, not per port, so two servers on one computer (the installed
/// app and a development server) would otherwise sign each other out.
pub fn token_cookie(port: u16) -> String {
    format!("scanrx_token_{port}")
}

pub fn router(state: Shared) -> Router {
    Router::new()
        .route("/api/status", get(status))
        .route("/api/browse", get(browse))
        .route("/api/open", post(open))
        .route("/api/thumb", get(file_thumb))
        .route("/api/mkdir", post(mkdir))
        .route("/api/docs/{id}", axum::routing::delete(close))
        .route("/api/docs/{id}/thumb", get(thumb))
        .route("/api/docs/{id}/render", post(render))
        .route("/api/docs/{id}/base", post(base))
        .route("/api/docs/{id}/save", post(save))
        .route("/api/docs/{id}/frames", post(find_frames))
        .route("/api/docs/{id}/export", post(export_doc))
        .route("/api/export/check", post(export_check))
        .route("/api/scanner", get(scanner))
        .route("/api/profile", get(profile))
        .route("/api/preview", post(preview))
        .route("/api/scan", post(scan))
        .route("/api/cancel", post(cancel))
        .route("/api/live", get(live))
        .route("/api/holder", get(holder))
        .route("/api/holder/image", get(holder_image))
        .route("/api/holder/render", post(holder_render))
        .route("/api/holder/contact", post(holder_contact))
        .route("/api/holder/base", post(holder_base))
        .route("/api/holder/frames", post(holder_frames))
        .route("/api/flatbed", get(flatbed))
        .route("/api/flatbed/preview", post(flatbed_preview))
        .route("/api/flatbed/image", get(flatbed_image))
        .route("/api/flatbed/scan", post(flatbed_scan))
        .route("/api/pdf", post(make_pdf))
        .route("/api/settings", get(settings).put(save_settings))
        .fallback(assets::serve)
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

#[derive(Serialize)]
struct Status {
    version: &'static str,
    /// False when the binary carries the placeholder page, not the app.
    web_built: bool,
}

async fn status() -> Json<Status> {
    Json(Status {
        version: env!("CARGO_PKG_VERSION"),
        web_built: assets::BUILT,
    })
}

// ---- Open files ---------------------------------------------------------

/// An error as the browser gets it: a status and one line of text. A
/// server error (a bug, not a bad request) goes to the log too.
fn fail(status: StatusCode, msg: impl Into<String>) -> Response {
    let msg = msg.into();
    if status.is_server_error() {
        fault!("{status}: {msg}");
    }
    (status, msg).into_response()
}

/// How much heavy work runs at once.
pub const HEAVY: usize = 2;

/// Run heavy work on a blocking thread: reading a file, rendering,
/// finding frames, exporting. Each can hold hundreds of MB, so at most
/// [`HEAVY`] run at once and the rest wait their turn: two devices
/// dragging sliders on a big strip can't stack renders up past the
/// memory. (Scans and previews are the scanner's one job, apart.)
async fn heavy<T: Send + 'static>(
    st: &Shared,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    let _turn = st.heavy.acquire().await.expect("never closed");
    tokio::task::spawn_blocking(work).await
}

fn not_found() -> Response {
    fail(StatusCode::NOT_FOUND, "not found")
}

#[derive(Deserialize)]
struct BrowseQuery {
    #[serde(default)]
    path: String,
    /// List the files Open offers, not only folders.
    #[serde(default)]
    files: bool,
}

async fn browse(State(st): State<Shared>, Query(q): Query<BrowseQuery>) -> Response {
    match st.places.list(&q.path, q.files) {
        Ok(l) => Json(l).into_response(),
        Err(BrowseError::NotFound) => not_found(),
        Err(BrowseError::Io(e)) => fail(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
struct MkdirBody {
    /// The folder to make it in, as the browse listing gave it.
    path: String,
    name: String,
}

/// New folder (the folder picker's): make one, and list the new folder.
async fn mkdir(State(st): State<Shared>, Json(b): Json<MkdirBody>) -> Response {
    let Ok(parent) = st.places.resolve(&b.path) else {
        return not_found();
    };
    let name = b.name.trim();
    if let Err(e) = crate::export::check_name(name, false) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, e.to_string());
    }
    let dir = parent.join(name);
    if let Err(e) = std::fs::create_dir(&dir) {
        let msg = if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("{name} is already there")
        } else {
            format!("making {name}: {e}")
        };
        return fail(StatusCode::CONFLICT, msg);
    }
    let wire = st
        .places
        .wire(&dir.canonicalize().unwrap_or(dir))
        .unwrap_or_default();
    match st.places.list(&wire, false) {
        Ok(l) => Json(l).into_response(),
        Err(BrowseError::NotFound) => not_found(),
        Err(BrowseError::Io(e)) => fail(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
struct OpenBody {
    /// One file, as the browse listing gave its path. The browser opens
    /// several one after another, so each shows as soon as it is read.
    path: String,
}

async fn open(State(st): State<Shared>, Json(b): Json<OpenBody>) -> Response {
    let Ok(real) = st.places.resolve(&b.path) else {
        return not_found();
    };
    if !real.is_file() || !crate::browse::is_openable(&real) {
        return not_found();
    }
    let t = std::time::Instant::now();
    let shown = b.path.clone();
    match heavy(&st, move || docs::read(&real)).await {
        Ok(Ok(doc)) => {
            let info = st.docs.add(doc);
            note!(
                "opened {shown} ({} x {}) in {:.1} s",
                info.width,
                info.height,
                t.elapsed().as_secs_f64()
            );
            Json(info).into_response()
        }
        Ok(Err(e)) => {
            fault!("could not open {shown}: {e:#}");
            fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}"))
        }
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ThumbQuery {
    /// The file, as the browse listing gave it.
    path: String,
    /// The file's size and modification time, or anything that changes
    /// with it: only the address changes, so the browser may keep the
    /// thumbnail for as long as the address stands.
    #[serde(default)]
    v: Option<String>,
}

/// A small JPEG of a file Open offers, as it is (thumbs.rs): made once and
/// kept, so a folder shown again fills at once.
async fn file_thumb(State(st): State<Shared>, Query(q): Query<ThumbQuery>) -> Response {
    let Ok(real) = st.places.resolve(&q.path) else {
        return not_found();
    };
    if !real.is_file() || !crate::browse::is_openable(&real) {
        return not_found();
    }
    match st.thumbs.get(real).await {
        Ok(jpeg) => {
            // Versioned addresses never change their answer.
            let cache = if q.v.is_some() {
                "private, max-age=31536000, immutable"
            } else {
                "private, max-age=600"
            };
            (
                [
                    (header::CONTENT_TYPE, "image/jpeg"),
                    (header::CACHE_CONTROL, cache),
                ],
                jpeg,
            )
                .into_response()
        }
        Err(e) => fail(StatusCode::UNPROCESSABLE_ENTITY, e),
    }
}

async fn close(State(st): State<Shared>, Path(id): Path<u64>) -> StatusCode {
    if st.docs.close(id) {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    }
}

/// A render, with what its conversion used in `X-Conversion` (JSON:
/// the film base and each channel's ends), for Adjust to show.
fn render_response(bytes: Vec<u8>, used: &Used) -> Response {
    let mut r = jpeg_response(bytes);
    if let Ok(v) = HeaderValue::from_str(&serde_json::to_string(used).unwrap_or_default()) {
        r.headers_mut().insert("x-conversion", v);
    }
    r
}

fn jpeg_response(bytes: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/jpeg"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        bytes,
    )
        .into_response()
}

async fn thumb(State(st): State<Shared>, Path(id): Path<u64>) -> Response {
    match st.docs.get(id) {
        Some(doc) => jpeg_response(doc.thumb.clone()),
        None => not_found(),
    }
}

#[derive(Deserialize)]
struct DocRender {
    #[serde(flatten)]
    render: Render,
    /// A frame cut from the file; none for all of it.
    #[serde(default)]
    area: Option<Area>,
    /// The open files (or frames of them) of its roll, for Balance Roll.
    #[serde(default)]
    roll: Vec<RollPart>,
}

/// One of a roll of open files: a file, or a frame cut from one.
#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum RollPart {
    File(u64),
    Part { id: u64, area: Option<Area> },
}

/// The preview with these settings, as a JPEG.
async fn render(
    State(st): State<Shared>,
    Path(id): Path<u64>,
    Json(b): Json<DocRender>,
) -> Response {
    let Some(doc) = st.docs.get(id) else {
        return not_found();
    };
    let roll = roll_stats(&st, &b.roll);
    let work = move || docs::render(&doc, &b.render, b.area.as_ref(), roll.as_ref());
    match heavy(&st, work).await {
        Ok(Ok((jpg, used))) => render_response(jpg, &used),
        Ok(Err(e)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// The statistics of a roll of open files and frames, together (Balance
/// Roll).
fn roll_stats(st: &Shared, parts: &[RollPart]) -> Option<rx_film::Stats> {
    let mut all: Option<rx_film::Stats> = None;
    for p in parts {
        let (id, area) = match p {
            RollPart::File(id) => (*id, None),
            RollPart::Part { id, area } => (*id, area.as_ref()),
        };
        let Some(s) = st.docs.get(id).and_then(|d| d.stats_of(area)) else {
            continue;
        };
        match &mut all {
            Some(t) => t.merge(&s),
            None => all = Some(s),
        }
    }
    all
}

#[derive(Deserialize)]
struct FramesBody {
    /// The film's format: the frames' length and gaps.
    #[serde(default)]
    format: crate::frames::Format,
    /// A positive: the gaps between frames are dark.
    #[serde(default)]
    positive: bool,
}

/// Find the frames along an open strip scan (SPEC 5): boxes on its
/// preview, as shares of it.
async fn find_frames(
    State(st): State<Shared>,
    Path(id): Path<u64>,
    Json(b): Json<FramesBody>,
) -> Response {
    let Some(doc) = st.docs.get(id) else {
        return not_found();
    };
    let work = move || crate::frames::on_strip(&doc.rgb, doc.pw, doc.ph, b.format, b.positive);
    match heavy(&st, work).await {
        Ok(found) => Json(found).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Where and what a scan or export writes, checked: the folder, the
/// output and file keys, and names that are good and free (invariant 1).
struct Destination {
    folder: std::path::PathBuf,
    output: crate::export::Output,
    format: crate::export::Format,
    names: Vec<String>,
}

fn destination(
    st: &Shared,
    folder: &str,
    output: &str,
    format: &str,
    names: &[String],
) -> Result<Destination, Response> {
    use crate::export::{Format, Output, check_name, conflicts};
    let output =
        Output::parse(output).map_err(|e| fail(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    let format =
        Format::parse(format).map_err(|e| fail(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    let Ok(folder) = st.places.resolve(folder) else {
        return Err(fail(
            StatusCode::NOT_FOUND,
            "That folder isn't there any more.",
        ));
    };
    if !folder.is_dir() {
        return Err(fail(StatusCode::NOT_FOUND, "That isn't a folder."));
    }
    let names: Vec<String> = names.iter().map(|n| n.trim().to_string()).collect();
    for n in &names {
        check_name(n, false).map_err(|e| fail(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
    }
    let taken = conflicts(&folder, &names, output, format);
    if !taken.is_empty() {
        let shown = st.places.shown(&folder);
        return Err(fail(
            StatusCode::CONFLICT,
            format!("Already in {shown}, or named twice: {}", taken.join(", ")),
        ));
    }
    Ok(Destination {
        folder,
        output,
        format,
        names,
    })
}

#[derive(Deserialize)]
struct CheckBody {
    folder: String,
    output: String,
    #[serde(default = "tiff")]
    format: String,
    /// Every name of the export, across all its files.
    names: Vec<String>,
}

/// Check an export's folder and names before any file is written: 204, or
/// what is wrong (409 naming the files already there).
async fn export_check(State(st): State<Shared>, Json(b): Json<CheckBody>) -> Response {
    match destination(&st, &b.folder, &b.output, &b.format, &b.names) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
struct ExportBody {
    folder: String,
    output: String,
    #[serde(default = "tiff")]
    format: String,
    items: Vec<ExportPart>,
}

/// One file or frame to export, with its settings.
#[derive(Deserialize)]
struct ExportPart {
    name: String,
    #[serde(default)]
    area: Option<Area>,
    #[serde(flatten)]
    render: Render,
    #[serde(default)]
    roll: Vec<RollPart>,
}

#[derive(Serialize)]
struct Written {
    files: Vec<String>,
}

/// Export an open file, or the frames cut from it (SPEC 6, Export): read
/// once at full size, each written as the screen shows it. Returns the
/// files written.
async fn export_doc(
    State(st): State<Shared>,
    Path(id): Path<u64>,
    Json(b): Json<ExportBody>,
) -> Response {
    let Some(doc) = st.docs.get(id) else {
        return not_found();
    };
    if b.items.is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "Nothing to export.");
    }
    let names: Vec<String> = b.items.iter().map(|i| i.name.clone()).collect();
    let dest = match destination(&st, &b.folder, &b.output, &b.format, &names) {
        Ok(d) => d,
        Err(r) => return r,
    };
    let items: Vec<docs::ExportItem> = b
        .items
        .into_iter()
        .zip(dest.names)
        .map(|(p, name)| docs::ExportItem {
            name,
            area: p.area,
            roll: match p.render.conversion.balance {
                rx_film::Balance::Roll => roll_stats(&st, &p.roll),
                rx_film::Balance::Frame => None,
            },
            render: p.render,
        })
        .collect();
    // Room for it: the file read whole again, and every picture written.
    let (w, h) = (doc.width as u64, doc.height as u64);
    let sizes: Vec<u64> = items
        .iter()
        .map(|i| match &i.area {
            Some(a) => (a.w * w as f64) as u64 * (a.h * h as f64) as u64,
            None => w * h,
        })
        .collect();
    let mut needs = crate::room::Needs::of(&sizes, dest.output, dest.format);
    needs.memory += w * h * crate::room::PIXEL;
    if let Err(why) = needs.check(&dest.folder) {
        return fail(StatusCode::INSUFFICIENT_STORAGE, why);
    }
    let shown = format!(
        "{} ({} pictures) into {}",
        doc.name,
        items.len(),
        dest.folder.display()
    );
    let t = std::time::Instant::now();
    let work = move || {
        let mut files = Vec::new();
        let r = docs::export(
            &doc,
            &dest.folder,
            dest.output,
            dest.format,
            &items,
            &mut |f| files.push(f.to_string()),
        );
        (r, files)
    };
    let result = heavy(&st, work).await;
    match &result {
        Ok((Ok(()), files)) => note!(
            "exported {shown} in {:.0} s: {}",
            t.elapsed().as_secs_f64(),
            files.join(", ")
        ),
        Ok((Err(e), _)) => fault!("export of {shown} failed: {e:#}"),
        Err(_) => {}
    }
    match result {
        Ok((Ok(()), files)) => Json(Written { files }).into_response(),
        Ok((Err(e), files)) if !files.is_empty() => fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("{e:#} (written before it: {})", files.join(", ")),
        ),
        Ok((Err(e), _)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Save an open project with these settings (SPEC 6.1): written over the
/// `.snrx`, which is read again; returns its new info. 422 for a file that
/// isn't a project.
async fn save(State(st): State<Shared>, Path(id): Path<u64>, Json(b): Json<DocRender>) -> Response {
    let Some(doc) = st.docs.get(id) else {
        return not_found();
    };
    if doc.project.is_none() {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Only a ScanRx project (.snrx) saves.",
        );
    }
    let roll = roll_stats(&st, &b.roll);
    let work = move || docs::save_project(&doc, &b.render, roll.as_ref());
    match heavy(&st, work).await {
        Ok(Ok(new)) => Json(st.docs.put(id, new)).into_response(),
        Ok(Err(e)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct BaseBody {
    /// Where, from 0 to 1 across and down the picture.
    x: f64,
    y: f64,
    source_gamma: f64,
}

#[derive(Serialize)]
struct BaseColor {
    /// Linear light, 0 to 1 per channel.
    base: [f64; 3],
}

/// The film base's color sampled at a point of the preview.
async fn base(State(st): State<Shared>, Path(id): Path<u64>, Json(b): Json<BaseBody>) -> Response {
    let Some(doc) = st.docs.get(id) else {
        return not_found();
    };
    let base = rx_film::sample_base(&doc.rgb, doc.pw, doc.ph, b.x, b.y, b.source_gamma);
    Json(BaseColor { base }).into_response()
}

// ---- The scanner and the holder ----------------------------------------

/// The scanner profile's public part: its model, resolutions, preview
/// resolution and film area (SPEC 4).
async fn profile() -> Json<&'static crate::profile::Profile> {
    Json(crate::profile::ACTIVE)
}

/// The scanner's job, progress and last error, for the page to poll.
async fn scanner(State(st): State<Shared>) -> Json<crate::holder::Status> {
    Json(st.station.status.grab().clone())
}

/// Start a preview of the film holder; 409 while the scanner is busy.
async fn preview(State(st): State<Shared>) -> Response {
    if let Err(e) = st.station.begin("preview") {
        return fail(StatusCode::CONFLICT, e.to_string());
    }
    // Frame finding looks for frames of the roll's format.
    let format = st.settings.current.grab().film_format;
    tokio::task::spawn_blocking(move || st.station.preview(format));
    StatusCode::ACCEPTED.into_response()
}

#[derive(Deserialize)]
struct ScanBody {
    /// Where to write, as the browse listing gave it.
    folder: String,
    /// as-is, positive or both.
    output: String,
    /// tiff, jpeg or both; tiff when left out.
    #[serde(default = "tiff")]
    format: String,
    frames: Vec<ScanFrame>,
}

fn tiff() -> String {
    "tiff".into()
}

#[derive(Deserialize)]
struct ScanFrame {
    area: Area,
    strip: usize,
    name: String,
    #[serde(flatten)]
    render: Render,
    /// The frames of its roll, for Balance Roll.
    #[serde(default)]
    roll: Vec<Area>,
}

/// Scan the frames and write them: 202, or an error before the lamp
/// moves (no preview, a bad folder or name, a file already there).
async fn scan(State(st): State<Shared>, Json(b): Json<ScanBody>) -> Response {
    if st.station.holder.grab().is_none() {
        return fail(StatusCode::CONFLICT, "Preview the holder first.");
    }
    if b.frames.is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "No frames to scan.");
    }
    let names: Vec<String> = b.frames.iter().map(|f| f.name.clone()).collect();
    let Destination {
        folder,
        output,
        format,
        names,
    } = match destination(&st, &b.folder, &b.output, &b.format, &names) {
        Ok(d) => d,
        Err(r) => return r,
    };
    let job = crate::holder::ScanJob {
        folder,
        output,
        format,
        dpi: st.settings.current.grab().dpi,
        frames: b
            .frames
            .into_iter()
            .zip(names)
            .map(|(f, name)| crate::holder::JobFrame {
                area: f.area,
                strip: f.strip,
                name,
                render: f.render,
                roll: f.roll,
            })
            .collect(),
    };
    // Room for it on the disk and in memory, before the lamp moves.
    if let Some(needs) = st.station.needs(&job)
        && let Err(why) = needs.check(&job.folder)
    {
        return fail(StatusCode::INSUFFICIENT_STORAGE, why);
    }
    if let Err(e) = st.station.begin("scan") {
        return fail(StatusCode::CONFLICT, e.to_string());
    }
    tokio::task::spawn_blocking(move || st.station.scan_frames(job));
    StatusCode::ACCEPTED.into_response()
}

/// Stop the running job.
async fn cancel(State(st): State<Shared>) -> StatusCode {
    st.station
        .cancel
        .store(true, std::sync::atomic::Ordering::Relaxed);
    StatusCode::NO_CONTENT
}

/// The running scan so far, as the eye sees it: a JPEG, 404 when none.
async fn live(State(st): State<Shared>) -> Response {
    let jpg = st.station.live.grab().as_ref().map(|l| l.jpeg());
    match jpg {
        Some(Ok(bytes)) => jpeg_response(bytes),
        Some(Err(e)) => fail(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        None => not_found(),
    }
}

#[derive(Serialize)]
struct HolderInfo {
    serial: u64,
    width: usize,
    height: usize,
    dpi: u32,
    #[serde(flatten)]
    found: crate::frames::Found,
}

fn current_holder(st: &Shared) -> Option<Arc<crate::holder::Holder>> {
    st.station.holder.grab().clone()
}

/// The last preview: its size, the frames found and the film base.
async fn holder(State(st): State<Shared>) -> Response {
    let Some(h) = current_holder(&st) else {
        return not_found();
    };
    Json(HolderInfo {
        serial: h.serial,
        width: h.width,
        height: h.height,
        dpi: h.dpi,
        found: h.found.clone(),
    })
    .into_response()
}

/// The last preview as the eye would see it.
async fn holder_image(State(st): State<Shared>) -> Response {
    match current_holder(&st) {
        Some(h) => jpeg_response(h.display.clone()),
        None => not_found(),
    }
}

#[derive(Deserialize)]
struct FrameRender {
    area: Area,
    /// The frame's strip, for its film base when the settings have none.
    strip: Option<usize>,
    #[serde(flatten)]
    render: Render,
    /// The frames of its roll, for Balance Roll.
    #[serde(default)]
    roll: Vec<Area>,
}

/// One frame of the preview, converted with these settings.
async fn holder_render(State(st): State<Shared>, Json(b): Json<FrameRender>) -> Response {
    let Some(h) = current_holder(&st) else {
        return not_found();
    };
    match heavy(&st, move || h.render(&b.area, &b.render, b.strip, &b.roll)).await {
        Ok(Ok((jpg, used))) => render_response(jpg, &used),
        Ok(Err(e)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct ContactBody {
    frames: Vec<ContactFrame>,
}

/// The holder with each frame shown as its positive, in place.
async fn holder_contact(State(st): State<Shared>, Json(b): Json<ContactBody>) -> Response {
    let Some(h) = current_holder(&st) else {
        return not_found();
    };
    match heavy(&st, move || h.contact(&b.frames)).await {
        Ok(Ok(jpg)) => jpeg_response(jpg),
        Ok(Err(e)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// The film base's color sampled at a point of the holder (shares of it).
#[derive(Deserialize)]
struct HolderFramesBody {
    #[serde(default)]
    format: crate::frames::Format,
}

/// Find the frames on the last preview again (SPEC 8, Find frames), as a
/// preview does: for another format, or when the first try missed.
async fn holder_frames(State(st): State<Shared>, Json(b): Json<HolderFramesBody>) -> Response {
    let Some(h) = current_holder(&st) else {
        return not_found();
    };
    let work = move || crate::frames::detect(&h.rgb, h.width, h.height, h.dpi, b.format);
    match heavy(&st, work).await {
        Ok(found) => Json(found).into_response(),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn holder_base(State(st): State<Shared>, Json(b): Json<BaseBody>) -> Response {
    let Some(h) = current_holder(&st) else {
        return not_found();
    };
    Json(BaseColor {
        base: h.sample(b.x, b.y, b.source_gamma),
    })
    .into_response()
}

async fn settings(State(st): State<Shared>) -> Json<Settings> {
    Json(st.settings.current.grab().clone())
}

async fn save_settings(State(st): State<Shared>, Json(s): Json<Settings>) -> Response {
    match st.settings.save(s) {
        Ok(s) => Json(s).into_response(),
        Err(e) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
    }
}

// ---- Pages on the flatbed ---------------------------------------------

/// Start a preview of the flatbed's whole glass; 409 while the scanner is
/// busy.
async fn flatbed_preview(State(st): State<Shared>) -> Response {
    if let Err(e) = st.station.begin("flatbed-preview") {
        return fail(StatusCode::CONFLICT, e.to_string());
    }
    tokio::task::spawn_blocking(move || st.station.flatbed_preview());
    StatusCode::ACCEPTED.into_response()
}

#[derive(Serialize)]
struct GlassInfo {
    serial: u64,
    width: usize,
    height: usize,
    dpi: u32,
    /// The glass it covers, in mm: width, height.
    mm: [f64; 2],
}

fn current_glass(st: &Shared) -> Option<Arc<Glass>> {
    st.station.flatbed.grab().clone()
}

/// The last glass preview: its size; 404 before one.
async fn flatbed(State(st): State<Shared>) -> Response {
    let Some(g) = current_glass(&st) else {
        return not_found();
    };
    Json(GlassInfo {
        serial: g.serial,
        width: g.width,
        height: g.height,
        dpi: g.dpi,
        mm: g.size_mm(),
    })
    .into_response()
}

#[derive(Deserialize)]
struct GlassImageQuery {
    #[serde(default)]
    tone: Tone,
    /// Balance to the page's own paper (in the box, if any).
    #[serde(default)]
    paper: bool,
    /// A box of the preview (shares of it), all four or none.
    x: Option<f64>,
    y: Option<f64>,
    w: Option<f64>,
    h: Option<f64>,
}

/// The glass preview as the page will come out, or a box of it: a JPEG.
async fn flatbed_image(State(st): State<Shared>, Query(q): Query<GlassImageQuery>) -> Response {
    let Some(g) = current_glass(&st) else {
        return not_found();
    };
    let area = match (q.x, q.y, q.w, q.h) {
        (Some(x), Some(y), Some(w), Some(h)) => Some(Area { x, y, w, h }),
        (None, None, None, None) => None,
        _ => {
            return fail(
                StatusCode::UNPROCESSABLE_ENTITY,
                "a box needs x, y, w and h",
            );
        }
    };
    match heavy(&st, move || g.image(q.tone, q.paper, area.as_ref())).await {
        Ok(Ok(jpg)) => jpeg_response(jpg),
        Ok(Err(e)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct PageBody {
    /// Where to write, as the browse listing gave it.
    folder: String,
    /// tiff, jpeg or both; tiff when left out.
    #[serde(default = "tiff")]
    format: String,
    /// One of the profile's page resolutions; its default when left out.
    dpi: Option<u32>,
    #[serde(default)]
    tone: Tone,
    /// Balance each page to its own paper rather than the profile's white.
    #[serde(default)]
    paper: bool,
    pages: Vec<PageItem>,
}

#[derive(Deserialize)]
struct PageItem {
    name: String,
    /// The page's box on the glass preview.
    area: Area,
    /// Quarter turns clockwise.
    #[serde(default)]
    turns: u8,
}

/// Scan pages in one pass and write each as a picture: 202, or an error
/// before the lamp moves (no preview, a bad box, folder or name, a file
/// already there, no room).
async fn flatbed_scan(State(st): State<Shared>, Json(b): Json<PageBody>) -> Response {
    let profile = crate::profile::ACTIVE;
    let dpi = b.dpi.unwrap_or(profile.page_default_dpi);
    if !profile.page_dpis.contains(&dpi) {
        return fail(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("{dpi} dpi isn't offered for a page"),
        );
    }
    let names: Vec<String> = b.pages.iter().map(|p| p.name.clone()).collect();
    let Destination {
        folder,
        format,
        names,
        ..
    } = match destination(&st, &b.folder, "picture", &b.format, &names) {
        Ok(d) => d,
        Err(r) => return r,
    };
    let job = crate::flatbed::PageJob {
        folder,
        format,
        dpi,
        tone: b.tone,
        paper: b.paper,
        pages: b
            .pages
            .into_iter()
            .zip(names)
            .map(|(p, name)| crate::flatbed::Page {
                name,
                area: p.area,
                turns: p.turns,
            })
            .collect(),
    };
    if let Err(e) = st.station.pages_mm(&job) {
        return fail(StatusCode::CONFLICT, e.to_string());
    }
    if let Some(needs) = st.station.page_needs(&job)
        && let Err(why) = needs.check(&job.folder)
    {
        return fail(StatusCode::INSUFFICIENT_STORAGE, why);
    }
    if let Err(e) = st.station.begin("flatbed-scan") {
        return fail(StatusCode::CONFLICT, e.to_string());
    }
    tokio::task::spawn_blocking(move || st.station.scan_pages(job));
    StatusCode::ACCEPTED.into_response()
}

#[derive(Deserialize)]
struct PdfBody {
    /// The folder the pages are in, and the PDF goes.
    folder: String,
    /// The PDF's name, without `.pdf`.
    name: String,
    /// The pages' file names in the folder, in order.
    pages: Vec<String>,
    /// The pages' resolution, for the PDF's page size; the profile's page
    /// default when left out.
    dpi: Option<u32>,
}

#[derive(Serialize)]
struct Made {
    file: String,
}

/// A PDF of pictures in a folder, one a page: `{file}`, or what is wrong
/// (409 when the PDF's name is taken, 404 for a page not there).
async fn make_pdf(State(st): State<Shared>, Json(b): Json<PdfBody>) -> Response {
    use crate::export::check_name;
    let Ok(folder) = st.places.resolve(&b.folder) else {
        return fail(StatusCode::NOT_FOUND, "That folder isn't there any more.");
    };
    let name = b.name.trim();
    if let Err(e) = check_name(name, false) {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, e.to_string());
    }
    if b.pages.is_empty() {
        return fail(StatusCode::UNPROCESSABLE_ENTITY, "No pages for the PDF.");
    }
    let mut pages = Vec::with_capacity(b.pages.len());
    for p in &b.pages {
        if let Err(e) = check_name(p, false) {
            return fail(StatusCode::UNPROCESSABLE_ENTITY, e.to_string());
        }
        let path = folder.join(p);
        if !path.is_file() {
            return fail(StatusCode::NOT_FOUND, format!("{p} isn't in that folder."));
        }
        pages.push(path);
    }
    let file = format!("{name}.pdf");
    let path = folder.join(&file);
    if path.exists() {
        let shown = st.places.shown(&folder);
        return fail(StatusCode::CONFLICT, format!("Already in {shown}: {file}"));
    }
    let dpi = b.dpi.unwrap_or(crate::profile::ACTIVE.page_default_dpi);
    let done = heavy(&st, move || {
        let pages: Vec<&std::path::Path> = pages.iter().map(|p| p.as_path()).collect();
        crate::export::write_new(&path, |w| crate::pdf::write(w, &pages, dpi))
    })
    .await;
    match done {
        Ok(Ok(())) => {
            note!("PDF written: {file}");
            Json(Made { file }).into_response()
        }
        Ok(Err(e)) => fail(StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")),
        Err(e) => fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ---- The access token -------------------------------------------------

/// Compare two secrets in time that doesn't depend on where they differ.
fn same_secret(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// The tokens the request's cookies carry for this server.
fn cookie_tokens<'a>(headers: &'a HeaderMap, name: &'a str) -> impl Iterator<Item = &'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .filter(move |(k, _)| *k == name)
        .map(|(_, v)| v)
}

fn query_token(req: &Request) -> Option<String> {
    req.uri()
        .query()?
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == "token")
        .map(|(_, v)| v.to_string())
}

/// The page a browser gets instead of the app when it has no token: one
/// field to paste it into. No script; the form reloads with `?token=`.
const SIGN_IN: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="color-scheme" content="dark light">
<title>ScanRx: sign in</title>
<style>
@font-face{font-family:'Young Serif';font-weight:400;font-display:swap;src:url(/fonts/young-serif.woff2) format('woff2')}
:root{--bg:#f4efe0;--card:#fbf7ec;--fg:#3c3836;--dim:#928374;--fill:rgb(60 56 54/.07);--accent:#79740e;--on:#fbf7ec}
@media (prefers-color-scheme:dark){:root{--bg:#1d2021;--card:#282828;--fg:#ebdbb2;--fill:rgb(235 219 178/.08);--accent:#b8bb26;--on:#1d2021}}
*{box-sizing:border-box}
body{margin:0;min-height:100dvh;display:grid;place-items:center;padding:24px;background:var(--bg);color:var(--fg);
font:15px/1.4 -apple-system,BlinkMacSystemFont,system-ui,'Segoe UI',Roboto,sans-serif;-webkit-font-smoothing:antialiased}
main{width:min(360px,100%);background:var(--card);border-radius:14px;padding:24px 20px;text-align:center}
h1{font:400 1.4rem 'Young Serif',Georgia,serif;margin:0 0 4px}
p{color:var(--dim);margin:0 0 18px;font-size:.9rem}
code{white-space:nowrap}
img{width:64px;height:64px;border-radius:14px}
input,button{font:inherit;width:100%;min-height:44px;border:none;border-radius:10px}
input{background:var(--fill);color:var(--fg);padding:0 12px;font-size:16px}
button{margin-top:10px;background:var(--accent);color:var(--on);font-weight:600}
</style></head>
<body><main>
<img src="/apple-touch-icon.png" alt="">
<h1>ScanRx</h1>
<p>Paste the access token: the part after <code>?token=</code> in the address <code>scanrx serve</code> printed.</p>
<form method="get" action="">
<input name="token" type="password" autocomplete="current-password" autocapitalize="off" spellcheck="false" placeholder="Access token" required autofocus>
<button type="submit">Open</button>
</form>
</main></body></html>
"#;

fn wants_html(req: &Request) -> bool {
    req.method() == axum::http::Method::GET
        && req
            .headers()
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|a| a.contains("text/html"))
}

/// Token check plus security headers on every response.
async fn guard(State(st): State<Shared>, req: Request, next: Next) -> Response {
    let mut res = check_token(&st, req, next).await;
    let h = res.headers_mut();
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // Everything comes from this server; the browser enforces it.
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'self'; img-src 'self' blob: data:; style-src 'self' 'unsafe-inline'; \
             object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
        ),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    res
}

/// Files that need no token: the web app manifest, its icons and the
/// sign-in page's font. Browsers fetch a manifest without cookies, and iOS
/// fetches the home-screen icon on its own, so these must be public. They
/// are static and say nothing about the user's pictures. (As photoRx.)
const PUBLIC: &[&str] = &[
    "/manifest.webmanifest",
    "/favicon.svg",
    "/icon.svg",
    "/icon-192.png",
    "/icon-512.png",
    "/icon-maskable-512.png",
    "/apple-touch-icon.png",
    "/fonts/young-serif.woff2",
];

async fn check_token(st: &Shared, req: Request, next: Next) -> Response {
    if let Some(token) = &st.token {
        let from_cookie = cookie_tokens(req.headers(), &st.cookie).any(|t| same_secret(t, token));
        let public = PUBLIC.contains(&req.uri().path());
        if !from_cookie && !public {
            if query_token(&req).is_some_and(|t| same_secret(&t, token)) {
                let cookie = format!(
                    "{}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age=31536000",
                    st.cookie
                );
                let mut res = Response::new(Body::empty());
                *res.status_mut() = StatusCode::SEE_OTHER;
                let location = req.uri().path().to_string();
                res.headers_mut().insert(
                    header::LOCATION,
                    HeaderValue::from_str(&location).unwrap_or(HeaderValue::from_static("/")),
                );
                if let Ok(v) = HeaderValue::from_str(&cookie) {
                    res.headers_mut().insert(header::SET_COOKIE, v);
                }
                return res;
            }
            if wants_html(&req) {
                return (
                    StatusCode::UNAUTHORIZED,
                    [
                        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                        (header::CACHE_CONTROL, "no-store"),
                    ],
                    SIGN_IN,
                )
                    .into_response();
            }
            return (
                StatusCode::UNAUTHORIZED,
                "scanrx: access token required. Open the URL printed by `scanrx serve` \
                 (it ends in ?token=...).\n",
            )
                .into_response();
        }
    }
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    fn app(token: Option<&str>) -> Router {
        router(Arc::new(AppState {
            token: token.map(str::to_string),
            cookie: token_cookie(7676),
            places: Places::default(),
            docs: Docs::default(),
            station: Station::new(Box::new(crate::scanner::Scanimage::new(
                crate::profile::ACTIVE,
            ))),
            settings: Store::open(&std::env::temp_dir().join("scanrx-test-none")).unwrap(),
            thumbs: Thumbs::default(),
            heavy: tokio::sync::Semaphore::new(HEAVY),
        }))
    }

    async fn get(app: Router, uri: &str, headers: &[(&str, &str)]) -> Response {
        let mut req = Request::builder().uri(uri);
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap()
    }

    #[tokio::test]
    async fn open_without_a_token() {
        let res = get(app(None), "/api/status", &[]).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert!(res.headers().contains_key(header::CONTENT_SECURITY_POLICY));
    }

    #[tokio::test]
    async fn token_required() {
        let res = get(app(Some("s3cret")), "/api/status", &[]).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        // A browser gets the sign-in page, not an error string.
        let res = get(app(Some("s3cret")), "/", &[("accept", "text/html")]).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            res.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );
        // The icon is public.
        let res = get(app(Some("s3cret")), "/favicon.svg", &[]).await;
        assert_ne!(res.status(), StatusCode::UNAUTHORIZED);
    }

    /// Every public path is a real file in the embedded frontend, and none
    /// is under /api. (Skipped when the frontend was not built: the
    /// placeholder build has no icons.) As photoRx.
    #[test]
    fn public_paths_are_static_icons() {
        let built = crate::assets::ASSETS
            .iter()
            .any(|(p, _, _)| *p == "manifest.webmanifest");
        for path in PUBLIC {
            assert!(!path.starts_with("/api"), "{path}");
            if built {
                let name = path.trim_start_matches('/');
                assert!(
                    crate::assets::ASSETS.iter().any(|(p, _, _)| *p == name),
                    "{path} is public but not in the build"
                );
            }
        }
    }

    #[tokio::test]
    async fn query_token_sets_cookie_and_redirects() {
        let res = get(app(Some("s3cret")), "/?token=s3cret", &[]).await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(res.headers()[header::LOCATION], "/");
        let cookie = res.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.starts_with("scanrx_token_7676=s3cret;"));
        assert!(cookie.contains("HttpOnly"));
        // A wrong one doesn't.
        let res = get(app(Some("s3cret")), "/api/status?token=nope", &[]).await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn cookie_lets_requests_through() {
        let res = get(
            app(Some("s3cret")),
            "/api/status",
            &[("cookie", "other=1; scanrx_token_7676=s3cret")],
        )
        .await;
        assert_eq!(res.status(), StatusCode::OK);
        // Another port's cookie is not this server's.
        let res = get(
            app(Some("s3cret")),
            "/api/status",
            &[("cookie", "scanrx_token_7171=s3cret")],
        )
        .await;
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    }
}

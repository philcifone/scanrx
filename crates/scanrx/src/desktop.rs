//! The desktop app's own routes (`serve --desktop`, SPEC 7): what its
//! Settings card shows and changes (Open to other devices, the address and
//! its QR code, the token), and a `.snrx` opened from the file manager.
//!
//! Copied from photoRx's desktop routes (`crates/photorx/src/api.rs`:
//! `serving_view`, `set_open`, `new_token`, `address_qr`, `from_app`); read
//! those before changing a copied piece. Every route here answers the
//! app's own window alone: it sends the desktop key (`<data>/desktop-key`)
//! in `X-ScanRx-Desktop`, which a page holding only the token does not
//! have. So a phone signed in with the token cannot open the server to the
//! network, take the token from the people using it, or name files on the
//! server's disk (`/api/open` takes a full path from the window alone).
//!
//! What differs from photoRx: the scanner. A restart in place (a new
//! address or token) would cut a preview or scan short, so both are
//! refused while the scanner works, with the reason.

use std::time::Duration;

use axum::Json;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};

use crate::api::{Shared, fail, same_secret};
use crate::sync::Grab;

/// The header the window sends its key in.
const DESKTOP_HEADER: &str = "x-scanrx-desktop";

/// The routes, under `/api/desktop`.
pub fn routes() -> axum::Router<Shared> {
    axum::Router::new()
        .route("/api/desktop/serving", get(serving))
        .route("/api/desktop/open", post(set_open))
        .route("/api/desktop/token", post(new_token))
        .route("/api/desktop/qr", get(address_qr))
        .route("/api/desktop/file", post(launch_file))
}

/// Does this request come from the desktop app's own window? It carries
/// the app's secret in `X-ScanRx-Desktop`.
pub(crate) fn from_app(st: &crate::api::AppState, headers: &HeaderMap) -> bool {
    match (&st.desktop_key, headers.get(DESKTOP_HEADER)) {
        (Some(key), Some(v)) => v.to_str().is_ok_and(|v| same_secret(v, key)),
        _ => false,
    }
}

/// 403 unless the request is the window's.
fn window_only(st: &crate::api::AppState, headers: &HeaderMap) -> Result<(), Response> {
    if from_app(st, headers) {
        Ok(())
    } else {
        Err(fail(
            StatusCode::FORBIDDEN,
            "only the ScanRx app's own window can do this",
        ))
    }
}

/// 409 while the scanner works: a restart would cut the job short.
fn scanner_idle(st: &crate::api::AppState) -> Result<(), Response> {
    match &st.station.status.grab().job {
        None => Ok(()),
        Some(_) => Err(fail(
            StatusCode::CONFLICT,
            "The scanner is working. Try again when it has finished.",
        )),
    }
}

/// Answer, then start again in place: the server comes back on the same
/// port with what changed. A job started by another device in the moment
/// between is cut short; the chance is small and the job says it failed.
fn restart_soon(st: &crate::api::AppState, why: &str) {
    note!("{why}; starting again");
    let token = st.token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let e = crate::restart::exec_self(token.as_deref());
        fault!("could not restart ({e}); the change applies at the next start");
    });
}

#[derive(Serialize)]
struct Serving {
    /// Listening on the network (Open to other devices).
    open: bool,
    port: u16,
    /// This computer's addresses other devices can use (LAN, VPN), IPv4,
    /// in a steady order; empty while not open.
    addresses: Vec<String>,
    /// The token, for the window to show and copy (it is the window's own
    /// person asking).
    token: Option<String>,
}

/// How other devices reach this server.
fn serving_view(st: &crate::api::AppState) -> Serving {
    Serving {
        open: st.open,
        port: st.port,
        addresses: if st.open {
            reachable_addresses(&default_route_interface())
        } else {
            Vec::new()
        },
        token: st.token.clone(),
    }
}

async fn serving(State(st): State<Shared>, headers: HeaderMap) -> Response {
    if let Err(r) = window_only(&st, &headers) {
        return r;
    }
    Json(serving_view(&st)).into_response()
}

/// Interfaces other devices cannot reach this computer through: container
/// and virtual machine bridges.
const INNER_INTERFACES: &[&str] = &[
    "docker", "br-", "veth", "virbr", "lxcbr", "lxdbr", "podman", "cni",
];

/// This computer's IPv4 addresses another device might use: no loopback,
/// no link-local, no container bridges; the one on `first` (the default
/// route's interface, usually the LAN) before the rest (VPNs).
fn reachable_addresses(first: &str) -> Vec<String> {
    let mut ips: Vec<(bool, std::net::Ipv4Addr)> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !INNER_INTERFACES.iter().any(|p| i.name.starts_with(p)))
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local() => {
                Some((i.name != first, v4))
            }
            _ => None,
        })
        .collect();
    ips.sort();
    ips.dedup();
    ips.into_iter().map(|(_, ip)| ip.to_string()).collect()
}

/// The interface of the default route (`/proc/net/route`'s line whose
/// destination is 0), or "" if there is none.
fn default_route_interface() -> String {
    std::fs::read_to_string("/proc/net/route")
        .ok()
        .and_then(|t| {
            t.lines()
                .skip(1)
                .map(|l| l.split_whitespace().collect::<Vec<_>>())
                .find(|f| f.get(1) == Some(&"00000000"))
                .and_then(|f| f.first().map(|n| n.to_string()))
        })
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct SetOpen {
    open: bool,
}

/// Open to other devices: listen on the network, or on this computer only.
/// Saved, then the server starts again on the same port; the window
/// reloads. Refused while the scanner works.
async fn set_open(
    State(st): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<SetOpen>,
) -> Response {
    if let Err(r) = window_only(&st, &headers).and_then(|()| scanner_idle(&st)) {
        return r;
    }
    if let Err(e) = st.settings.set_open(req.open) {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    let restarting = req.open != st.open;
    if restarting {
        restart_soon(
            &st,
            if req.open {
                "open to other devices"
            } else {
                "this computer only"
            },
        );
    }
    Json(serde_json::json!({ "restarting": restarting })).into_response()
}

/// A new token: every other device must sign in again. The window gets it
/// in the answer, to sign itself back in after the restart. Refused while
/// the scanner works.
async fn new_token(State(st): State<Shared>, headers: HeaderMap) -> Response {
    if let Err(r) = window_only(&st, &headers).and_then(|()| scanner_idle(&st)) {
        return r;
    }
    let token = match crate::write_secret(&st.data.join(crate::TOKEN_FILE)) {
        Ok(t) => t,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    };
    restart_soon(&st, "a new token");
    Json(serde_json::json!({ "token": token })).into_response()
}

#[derive(Deserialize)]
struct QrQuery {
    address: String,
}

/// A QR code of the address that signs a phone in (`?token=`), as SVG, for
/// one of this computer's addresses. In the theme's colors, as photoRx's.
async fn address_qr(
    State(st): State<Shared>,
    headers: HeaderMap,
    Query(q): Query<QrQuery>,
) -> Response {
    if let Err(r) = window_only(&st, &headers) {
        return r;
    }
    if !serving_view(&st).addresses.contains(&q.address) {
        return fail(
            StatusCode::BAD_REQUEST,
            "not one of this computer's addresses",
        );
    }
    let mut url = format!("http://{}:{}/", q.address, st.port);
    if let Some(t) = &st.token {
        url.push_str(&format!("?token={t}"));
    }
    let code = match qrcode::QrCode::new(url.as_bytes()) {
        Ok(c) => c,
        Err(e) => return fail(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let svg = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(160, 160)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#1d2021"))
        .light_color(qrcode::render::svg::Color("#ebdbb2"))
        .build();
    ([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response()
}

#[derive(Deserialize)]
struct LaunchFile {
    /// The file, in full, as the system handed it to the desktop app.
    path: String,
}

#[derive(Serialize)]
struct Launched {
    /// The file as Open's listing writes it, for the page to open as any.
    path: String,
}

/// A `.snrx` double-clicked in the file manager, or named on the desktop
/// app's command line. The app hands its full path to the window, which
/// asks here how to name it to `/api/open`: inside home, as Open's listing
/// does (so previous and next in its folder work); anywhere else, in full,
/// which `/api/open` takes from the window alone. Only from the window: a
/// browser names no files on the server's disk.
async fn launch_file(
    State(st): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<LaunchFile>,
) -> Response {
    if let Err(r) = window_only(&st, &headers) {
        return r;
    }
    let is_project = std::path::Path::new(&req.path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(crate::project::EXTENSION));
    if !is_project {
        return fail(
            StatusCode::BAD_REQUEST,
            "ScanRx opens its own projects (.snrx) this way",
        );
    }
    let real = match std::path::Path::new(&req.path).canonicalize() {
        Ok(p) if p.is_file() => p,
        _ => return fail(StatusCode::NOT_FOUND, format!("{}: not found", req.path)),
    };
    let path = st
        .places
        .wire(&real)
        .unwrap_or_else(|| real.to_string_lossy().into_owned());
    Json(Launched { path }).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{AppState, router};
    use axum::body::Body;
    use axum::http::Request;
    use std::sync::Arc;
    use tower::ServiceExt;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    /// A desktop server with no token, its home `home`, its data `data`.
    fn state(home: &std::path::Path, data: &std::path::Path) -> Shared {
        Arc::new(AppState {
            token: None,
            cookie: crate::api::token_cookie(7676),
            desktop_key: Some(KEY.into()),
            open: false,
            port: 7676,
            data: data.to_path_buf(),
            places: crate::browse::Places {
                home: Some(home.canonicalize().unwrap()),
            },
            docs: crate::docs::Docs::default(),
            station: crate::holder::Station::new(Box::new(crate::scanner::Scanimage::new(
                crate::profile::ACTIVE,
            ))),
            settings: crate::settings::Store::open(data).unwrap(),
            heavy: tokio::sync::Semaphore::new(crate::api::HEAVY),
            thumbs: crate::thumbs::Thumbs::default(),
        })
    }

    async fn ask(st: Shared, method: &str, uri: &str, key: Option<&str>, body: &str) -> Response {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(k) = key {
            req = req.header(DESKTOP_HEADER, k);
        }
        router(st)
            .oneshot(req.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap()
    }

    async fn text(res: Response) -> String {
        let b = axum::body::to_bytes(res.into_body(), 1 << 20)
            .await
            .unwrap();
        String::from_utf8_lossy(&b).into_owned()
    }

    #[tokio::test]
    async fn only_the_window_may_ask() {
        let (home, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let st = state(home.path(), data.path());
        for (method, uri, body) in [
            ("GET", "/api/desktop/serving", ""),
            ("POST", "/api/desktop/open", r#"{"open":true}"#),
            ("POST", "/api/desktop/token", ""),
            ("GET", "/api/desktop/qr?address=1.2.3.4", ""),
            ("POST", "/api/desktop/file", r#"{"path":"/x.snrx"}"#),
        ] {
            for key in [None, Some("wrong")] {
                let res = ask(st.clone(), method, uri, key, body).await;
                assert_eq!(res.status(), StatusCode::FORBIDDEN, "{uri} with {key:?}");
            }
        }
        let res = ask(st, "GET", "/api/desktop/serving", Some(KEY), "").await;
        assert_eq!(res.status(), StatusCode::OK);
        let body = text(res).await;
        assert!(body.contains(r#""open":false"#) && body.contains(r#""port":7676"#));
    }

    #[tokio::test]
    async fn no_restart_while_the_scanner_works() {
        let (home, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let st = state(home.path(), data.path());
        st.station.begin("scan").unwrap();
        let res = ask(
            st.clone(),
            "POST",
            "/api/desktop/open",
            Some(KEY),
            r#"{"open":true}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::CONFLICT);
        assert!(
            !st.settings.current.grab().open_to_other_devices,
            "not saved"
        );
        let res = ask(st.clone(), "POST", "/api/desktop/token", Some(KEY), "").await;
        assert_eq!(res.status(), StatusCode::CONFLICT);
        assert!(
            !data.path().join(crate::TOKEN_FILE).exists(),
            "no new token"
        );
    }

    #[tokio::test]
    async fn the_same_setting_saves_without_a_restart() {
        let (home, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let st = state(home.path(), data.path());
        let res = ask(
            st,
            "POST",
            "/api/desktop/open",
            Some(KEY),
            r#"{"open":false}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(text(res).await, r#"{"restarting":false}"#);
    }

    #[tokio::test]
    async fn a_launched_project_opens_from_anywhere() {
        let (home, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::create_dir(home.path().join("Scans")).unwrap();
        let file = home.path().join("Scans/MB1068-4-1.snrx");
        std::fs::write(&file, "").unwrap();
        let st = state(home.path(), data.path());
        let body = format!(r#"{{"path":"{}"}}"#, file.display());
        let res = ask(st.clone(), "POST", "/api/desktop/file", Some(KEY), &body).await;
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(text(res).await, r#"{"path":"Scans/MB1068-4-1.snrx"}"#);
        // Outside home: in full, which /api/open takes from the window.
        let away = data.path().join("elsewhere.snrx");
        std::fs::write(&away, "").unwrap();
        let body = format!(r#"{{"path":"{}"}}"#, away.display());
        let res = ask(st.clone(), "POST", "/api/desktop/file", Some(KEY), &body).await;
        assert_eq!(res.status(), StatusCode::OK);
        let full = away.canonicalize().unwrap();
        assert_eq!(
            text(res).await,
            format!(r#"{{"path":"{}"}}"#, full.display())
        );
        // Not a project, or not there: refused.
        let res = ask(
            st.clone(),
            "POST",
            "/api/desktop/file",
            Some(KEY),
            r#"{"path":"/etc/passwd"}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::BAD_REQUEST);
        let res = ask(
            st,
            "POST",
            "/api/desktop/file",
            Some(KEY),
            r#"{"path":"/nowhere/a.snrx"}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn only_the_window_opens_a_file_outside_home() {
        let (home, data) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // Not a real picture: reading it fails (422), which still shows it
        // was let through; a refusal is 404, as for a file outside Open's.
        let away = data.path().join("elsewhere.tif");
        std::fs::write(&away, "not a tiff").unwrap();
        let st = state(home.path(), data.path());
        let body = format!(r#"{{"path":"{}"}}"#, away.display());
        let res = ask(st.clone(), "POST", "/api/open", None, &body).await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let res = ask(st, "POST", "/api/open", Some(KEY), &body).await;
        assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }
}

//! ScanRx desktop: the web app in a native window (SPEC 3.1), copied from
//! photoRx's `photorx-desktop`; read that before changing a copied piece.
//!
//! The window shows the same server as `scanrx serve`, so the desktop app
//! and the LAN app are one code path. That server is `scanrx serve
//! --desktop` on ScanRx's port (7676), with the token and the desktop key
//! kept in the data folder, so a phone stays signed in from one start to
//! the next. It is either the app's own child, or, with Settings' Keep
//! running on, the systemd user service (`service.rs`), which the window
//! joins. As photoRx, the server is a child process rather than part of
//! the app: it restarts itself in place for a new address or token
//! (`restart.rs`, an `exec`), and the window and the service then run the
//! very same program.
//!
//! **The scanner has one owner** (SPEC 2). There is one ScanRx server on
//! 7676 at a time: the window joins one that answers to its secrets (the
//! service, or another window's) instead of starting its own; with Keep
//! running on, the app starts no server at all; and switching Keep running
//! stops one server before the other starts, refused while the scanner
//! works. Closing the window while its own server previews or scans waits
//! for the scanner to finish, then closes: never a cancel.
//!
//! - The `scanrx` binary is found beside this one (where the install
//!   script puts both), else on the `PATH`; `SCANRX_BIN` overrides.
//! - The data folder is ScanRx's usual one (`~/.local/share/scanrx`).
//!   `scanrx-desktop --data DIR` uses another.
//! - The child dies with the app: it is stopped when the app exits, and the
//!   kernel stops it if the app is killed (`PR_SET_PDEATHSIG`). A joined
//!   service keeps running.
//! - If something else holds the port, the app's own child takes a free
//!   one, and Keep running is not offered. A second ScanRx that way cannot
//!   take the scanner from the first: SANE's claim on the USB device makes
//!   the second one find it busy, and ScanRx never resets a busy scanner.
//! - A second random secret, the **desktop key** (`<data>/desktop-key`), is
//!   read by the server and given to the window's pages from the server's
//!   address only; the page sends it with every request, and the server
//!   answers its desktop routes (the Settings card's: Open to other
//!   devices, the address's QR code, the token) only with it. The window
//!   may call the app's three commands from that address, and nothing else.
//! - Started with a `.snrx` (`scanrx-desktop MB1068-4-1.snrx`, which is
//!   what a Linux file manager runs on a double click once `.snrx` is
//!   registered), the page opens that project first (`launch_file`). macOS
//!   passes no argument: it sends the app an "open these files" event
//!   instead, at startup or while it runs (`RunEvent::Opened`), which lands
//!   in the same place.
//! - One app at a time (on the default data folder): started again, by a
//!   double click or the launcher, the running app opens the file and
//!   comes forward, and the new copy quits.
//! - The window opens at once on the bundled opening page
//!   (`loading/index.html`): the lamp under the title warms while the
//!   server starts; when it answers, the lamp sweeps up the page, and then
//!   the window goes to the server. If the server cannot start, the page
//!   says why.

// Release builds on Windows should not open a console; harmless elsewhere.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
// For pre_exec, used on Linux only (an unused import fails the gate on a Mac).
#[cfg(target_os = "linux")]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod service;

use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

/// Label of the one window.
const MAIN: &str = "main";
/// ScanRx's port (the server's own default), where the app's server
/// listens so other devices find it in the same place each time.
const PORT: u16 = 7676;
/// How long the server may take to answer before the app gives up. It
/// listens at once, so this is only ever reached on a fault.
const READY_WITHIN: Duration = Duration::from_secs(30);
/// The server's last lines kept, to show if it fails to start.
const KEPT_LINES: usize = 12;
/// The least time the opening page's lamp warms once the page is on
/// screen, before it sweeps (the server is usually quicker). Timed from
/// the page's load, not the window's creation: the web view can take most
/// of a second to draw its first frame (photoRx's finding).
const WARM_AT_LEAST: Duration = Duration::from_millis(1100);
/// The sweep, as long as the page's (`SWEEP` in `loading/index.html`):
/// the window goes to the server when it has played.
const SWEEP: Duration = Duration::from_millis(1100);
/// The longest the app waits for the opening page to say it is showing.
const OPENING_WAIT_AT_MOST: Duration = Duration::from_secs(3);
/// How long the app's server may go without answering, while the window
/// waits to close after a job, before it is taken as hung and the window
/// closes anyway.
const SILENT_FOR: Duration = Duration::from_secs(120);

/// When the opening page finished loading, once it has.
#[derive(Default)]
struct Opening(Mutex<Option<Instant>>);

/// Where the window's server comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Source {
    /// The app starts `scanrx serve --desktop` as its child.
    Child,
    /// A server already answers (the Keep running service, or another
    /// window's); the window joins it.
    Join,
}

/// The address and secrets, settled before the window opens: the window's
/// initialization script and its permission name the address. Kept in the
/// app's state for the Keep running commands.
#[derive(Clone)]
struct Session {
    port: u16,
    token: String,
    key: String,
    source: Source,
    /// Keep running can be offered: on Linux with systemd, the default data
    /// folder (the unit's), and ScanRx's own port.
    keep_running: bool,
}

impl Session {
    fn new() -> Result<Session, String> {
        let data = data_dir().ok_or("no HOME; pass --data")?;
        std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
        let token = secret_file(&data.join("token"))?;
        let key = secret_file(&data.join("desktop-key"))?;
        let default_data = data_arg().is_none();
        let systemd = cfg!(target_os = "linux") && service::available();
        // With Keep running on, the service is the server: start it if it
        // is not running yet, and join it.
        if default_data && systemd && service::enabled() {
            service::start()?;
            return Ok(Session {
                port: PORT,
                token,
                key,
                source: Source::Join,
                keep_running: true,
            });
        }
        // Otherwise ScanRx's port: joined if this folder's server already
        // answers there, else the app's own child's, unless something else
        // holds it.
        let (port, source) = if answers(PORT, &token, &key) {
            (PORT, Source::Join)
        } else if TcpStream::connect((Ipv4Addr::LOCALHOST, PORT)).is_err() {
            (PORT, Source::Child)
        } else {
            (
                free_port().map_err(|e| format!("no free port: {e}"))?,
                Source::Child,
            )
        };
        Ok(Session {
            port,
            token,
            key,
            source,
            keep_running: default_data && systemd && port == PORT,
        })
    }

    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Ask this session's server, as the window would.
    fn ask(&self, method: &str, path: &str) -> Option<(u16, String)> {
        ask(self.port, method, path, &self.token, &self.key)
    }

    /// The scanner's job on this session's server ("preview", "scan", ...),
    /// if one runs. None when the server doesn't answer, which is not the
    /// same as idle: a busy server may be slow to answer.
    fn job(&self) -> Option<Job> {
        let (status, body) = self.ask("GET", "/api/scanner")?;
        (status == 200).then_some(())?;
        // `"job":"scan"` while one runs, `"job":null` when idle: no JSON
        // parser needed for one string field.
        Some(match body.split_once("\"job\":\"") {
            Some((_, rest)) => Job::Running(rest.split('"').next().unwrap_or("").to_string()),
            None => Job::Idle,
        })
    }
}

/// What the scanner is doing, as the server says.
#[derive(Debug, PartialEq)]
enum Job {
    Idle,
    /// A preview or scan ("preview", "scan", "flatbed-preview", ...).
    Running(String),
}

/// One request to a ScanRx server on `port`, with the token's cookie and
/// the desktop key, by plain HTTP/1.0: the status and the body, or None if
/// nothing answers.
fn ask(port: u16, method: &str, path: &str, token: &str, key: &str) -> Option<(u16, String)> {
    use std::io::Write;
    let mut s = TcpStream::connect_timeout(
        &(Ipv4Addr::LOCALHOST, port).into(),
        Duration::from_millis(300),
    )
    .ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let request = format!(
        "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\n\
         Cookie: scanrx_token_{port}={token}\r\nX-ScanRx-Desktop: {key}\r\n\
         Content-Length: 0\r\n\r\n"
    );
    s.write_all(request.as_bytes()).ok()?;
    let mut reply = String::new();
    let _ = s.take(1 << 20).read_to_string(&mut reply);
    let status = reply.split_whitespace().nth(1)?.parse().ok()?;
    let body = reply
        .split_once("\r\n\r\n")
        .map_or("", |(_, b)| b)
        .to_string();
    Some((status, body))
}

/// Does a `scanrx serve --desktop` holding these secrets answer on `port`?
/// Only such a server answers its desktop routes to this key.
fn answers(port: u16, token: &str, key: &str) -> bool {
    ask(port, "GET", "/api/desktop/serving", token, key)
        .is_some_and(|(status, body)| status == 200 && body.contains("\"port\""))
}

/// The running server, and what it last said.
#[derive(Default)]
struct Server {
    child: Mutex<Option<Child>>,
    said: Arc<Mutex<VecDeque<String>>>,
}

impl Server {
    /// Stop it (the app is closing, or the service takes over).
    fn stop(&self) {
        if let Some(mut c) = self.child.lock().unwrap().take() {
            // SIGTERM first, so it stops as Ctrl-C would; then make sure.
            // SAFETY: kill only sends a signal to the pid we started.
            unsafe { libc::kill(c.id() as libc::pid_t, libc::SIGTERM) };
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if matches!(c.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// The `scanrx` program to run.
fn scanrx_bin() -> PathBuf {
    if let Some(p) = std::env::var_os("SCANRX_BIN") {
        return p.into();
    }
    std::env::current_exe()
        .ok()
        .and_then(|me| Some(me.parent()?.join("scanrx")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("scanrx"))
}

/// The data folder: `--data`, else ScanRx's default (as the server's
/// `default_data`).
fn data_dir() -> Option<PathBuf> {
    if let Some(d) = data_arg() {
        return Some(d.into());
    }
    if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()) {
        return Some(PathBuf::from(x).join("scanrx"));
    }
    Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share/scanrx"))
}

/// A secret in the data folder, as the server keeps it (its `secret_file`):
/// the file's first line, or a new one written there, readable by its
/// owner alone. The app makes them when it starts first, as the window's
/// script needs the key before the server runs.
fn secret_file(path: &Path) -> Result<String, String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(text) = std::fs::read_to_string(path) {
        let line = text.lines().next().unwrap_or("").trim();
        if line.len() >= 32 {
            return Ok(line.to_string());
        }
    }
    let secret = token().map_err(|e| format!("no random secret: {e}"))?;
    let part = path.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let written = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&part)?;
        f.write_all(format!("{secret}\n").as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&part, path)
    })();
    written.map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(secret)
}

/// The file the app was started with, if any: the page asks for it once.
#[derive(Default)]
struct LaunchFile(Mutex<Option<PathBuf>>);

/// The file the app was started with, in full, once: a reload starts as
/// usual. The page hands it to the server (`/api/desktop/file`), which
/// checks it is a project and says how to open it.
#[tauri::command]
fn launch_file(launch: tauri::State<'_, LaunchFile>) -> Option<String> {
    launch
        .0
        .lock()
        .unwrap()
        .take()
        .map(|p| p.to_string_lossy().into_owned())
}

/// The file named on the command line (a file manager's `%f`): the first
/// argument that is neither a flag nor `--data`'s folder, if it is a file.
fn launch_arg() -> Option<PathBuf> {
    file_arg(std::env::args_os().skip(1), Path::new("."))
}

/// The first argument of `args` that is neither a flag nor `--data`'s
/// folder, if it is a file; a relative one is taken from `cwd`.
fn file_arg(mut args: impl Iterator<Item = OsString>, cwd: &Path) -> Option<PathBuf> {
    while let Some(a) = args.next() {
        if a == "--data" {
            args.next();
            continue;
        }
        if a.to_str().is_some_and(|a| a.starts_with("--")) {
            continue;
        }
        let p = cwd.join(a);
        return p.is_file().then(|| p.canonicalize().unwrap_or(p));
    }
    None
}

/// ScanRx started again while it runs (a `.snrx` double-clicked, or the
/// launcher): the running app takes it instead, and that copy quits
/// (tauri-plugin-single-instance). The file opens in this window, as
/// macOS's open event does, and the window comes forward. One window: two
/// would share one server, and one of them could stop it under the other
/// (Keep running turned off in one, then that one closed).
fn second_start(app: &AppHandle, argv: Vec<String>, cwd: String) {
    if let Some(path) = file_arg(
        argv.into_iter().skip(1).map(OsString::from),
        Path::new(&cwd),
    ) {
        *app.state::<LaunchFile>().0.lock().unwrap() = Some(path);
        if let Some(w) = app.get_webview_window(MAIN) {
            // Only the app's page listens; on the opening page this does
            // nothing, and the page asks for the file as it starts.
            let _ = w.eval("window.dispatchEvent(new Event('scanrx-launch'))");
        }
    }
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// macOS: a `.snrx` double-clicked in Finder (or dropped on the Dock
/// icon). The first file becomes the launch file, as an argument would on
/// Linux. A page already open is told to ask for it; a page still on its
/// way asks anyway as it starts (`launch_file` hands it out only once, so
/// the two cannot both open it). As photoRx's.
#[cfg(target_os = "macos")]
fn opened(app: &AppHandle, urls: Vec<tauri::Url>) {
    let Some(path) = urls
        .iter()
        .filter_map(|u| u.to_file_path().ok())
        .find(|p| p.is_file())
        .and_then(|p| p.canonicalize().ok())
    else {
        return;
    };
    *app.state::<LaunchFile>().0.lock().unwrap() = Some(path);
    if let Some(w) = app.get_webview_window(MAIN) {
        // Only the app's page listens; on the opening page this does nothing.
        let _ = w.eval("window.dispatchEvent(new Event('scanrx-launch'))");
    }
}

/// `--data DIR` from this app's arguments, if given.
fn data_arg() -> Option<OsString> {
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        if a == "--data" {
            return args.next();
        }
        if let Some(d) = a.to_str().and_then(|a| a.strip_prefix("--data=")) {
            return Some(d.into());
        }
    }
    None
}

/// A free port on 127.0.0.1. Asked of the kernel and let go at once, for
/// the server to take; the moment between is the one place two programs
/// could want the same port, and then the server says so and stops.
fn free_port() -> std::io::Result<u16> {
    Ok(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port())
}

/// 16 random bytes from the kernel, as hex: a token or key. Other users on
/// this machine can reach 127.0.0.1 too; the token keeps them out.
fn token() -> std::io::Result<String> {
    let mut buf = [0u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Start `scanrx serve --desktop` on `port`. The token and the key it
/// reads from the data folder; where it listens (this computer, or the
/// network) Settings says.
fn start_server(
    bin: &Path,
    data: Option<&OsString>,
    port: u16,
    server: &Server,
) -> Result<(), String> {
    let mut cmd = Command::new(bin);
    cmd.args(["serve", "--desktop", "--port"])
        .arg(port.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(d) = data {
        cmd.arg("--data").arg(d);
    }
    // SAFETY: prctl is async-signal-safe, and all this child does between
    // fork and exec. The kernel then stops the server if the app dies
    // without stopping it. It holds across ScanRx's own restart (an exec).
    // Linux only.
    #[cfg(target_os = "linux")]
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    // Elsewhere (macOS) there is no such request: the server is told the
    // app's process id and watches for it to go (`PARENT_ENV` there).
    #[cfg(not(target_os = "linux"))]
    cmd.env("SCANRX_PARENT", std::process::id().to_string());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot run {}: {e}", bin.display()))?;
    // Pass its messages on, and keep the last few for an error dialog.
    if let Some(err) = child.stderr.take() {
        let said = server.said.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                eprintln!("{line}");
                let mut s = said.lock().unwrap();
                if s.len() == KEPT_LINES {
                    s.pop_front();
                }
                s.push_back(line);
            }
        });
    }
    *server.child.lock().unwrap() = Some(child);
    Ok(())
}

/// Wait until the server answers on `port`, or say why it never will.
fn wait_ready(port: u16, server: &Server) -> Result<(), String> {
    let until = Instant::now() + READY_WITHIN;
    while Instant::now() < until {
        if TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok() {
            return Ok(());
        }
        if let Some(c) = server.child.lock().unwrap().as_mut()
            && let Ok(Some(status)) = c.try_wait()
        {
            // Give the reader a moment to catch its last words.
            std::thread::sleep(Duration::from_millis(100));
            let said: Vec<String> = server.said.lock().unwrap().iter().cloned().collect();
            return Err(format!("ScanRx stopped ({status}):\n{}", said.join("\n")));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("ScanRx did not answer in time".into())
}

/// Open the window at once, on the opening page; [`launch`] sends it to
/// the server when the server answers.
fn open_window(app: &AppHandle, session: &Session) -> tauri::Result<()> {
    let origin = session.origin();
    // The pages from this server, in this window, may call the app's three
    // commands (and nothing else in the app).
    app.add_capability(
        tauri::ipc::CapabilityBuilder::new("server-pages")
            .remote(format!("{origin}/*"))
            .window(MAIN)
            .permission("allow-keep-running")
            .permission("allow-set-keep-running")
            .permission("allow-launch-file"),
    )?;
    // The key, for pages from this server only: neither the opening page
    // nor a page from anywhere else that ended up in the window gets it.
    // The key is hex, so it needs no escaping.
    let key = &session.key;
    let script = format!(
        "if (location.origin === '{origin}') {{ \
           Object.defineProperty(window, '__SCANRX_DESKTOP__', \
             {{ value: Object.freeze({{ key: '{key}' }}) }}); }}"
    );
    WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
        .title("ScanRx")
        .inner_size(1280.0, 840.0)
        .min_inner_size(640.0, 480.0)
        // The page color, so nothing flashes white between the two pages.
        .background_color(tauri::window::Color(0x1d, 0x20, 0x21, 0xff))
        .initialization_script(&script)
        // The token's cookie is SameSite=Strict, and the first trip to
        // the server starts from this app's own page, another site: the
        // browser stores the cookie but leaves it off that trip's redirect,
        // which then asks for the token. So, once that first page has
        // loaded, the app opens the app again, now from the server's own
        // page, with the cookie. Once only. (photoRx's finding.)
        .on_page_load({
            let origin = origin.clone();
            let again = AtomicBool::new(true);
            move |w, load| {
                // The opening page (the app's own, not the server's) is up.
                if load.event() == tauri::webview::PageLoadEvent::Finished
                    && !load.url().as_str().starts_with(&format!("{origin}/"))
                {
                    let opening = w.state::<Opening>();
                    opening.0.lock().unwrap().get_or_insert_with(Instant::now);
                }
                if load.event() == tauri::webview::PageLoadEvent::Finished
                    && load.url().as_str().starts_with(&format!("{origin}/"))
                    && again.swap(false, Ordering::SeqCst)
                    && let Ok(url) = format!("{origin}/").parse()
                {
                    let _ = w.navigate(url);
                }
            }
        })
        .build()?;
    Ok(())
}

/// Send the window to the server.
fn show_app(app: &AppHandle, session: &Session) -> Result<(), String> {
    // `?token=` sets the cookie and redirects to the clean URL.
    let url = format!("{}/?token={}", session.origin(), session.token);
    if cfg!(debug_assertions) {
        // So the same session can be opened in a browser with its tools.
        eprintln!("scanrx desktop: serving {url}");
    }
    let window = app.get_webview_window(MAIN).ok_or("the window is gone")?;
    window
        .navigate(url.parse().map_err(|e| format!("bad address: {e}"))?)
        .map_err(|e| format!("cannot open ScanRx: {e}"))
}

/// `text` as a JavaScript string literal.
fn js_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            // `<` too, so the text can never close a script.
            '<' => out.push_str("\\u003c"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Say on the opening page why ScanRx could not start; closing the window
/// quits. Without the window, the error dialog says it instead.
fn fail_in_window(app: &AppHandle, message: String) {
    eprintln!("scanrx desktop: {message}");
    match app.get_webview_window(MAIN) {
        Some(w) => {
            if w.eval(format!("window.scanrxFailed({})", js_string(&message)))
                .is_err()
            {
                fail(app, message);
            }
        }
        None => fail(app, message),
    }
}

/// Tell the person what went wrong, then quit.
fn fail(app: &AppHandle, message: String) {
    eprintln!("scanrx desktop: {message}");
    let handle = app.clone();
    app.dialog()
        .message(message)
        .title("ScanRx could not start")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

/// Start the app's own server, off the UI thread, and say on the returned
/// channel when it answers or why it never will.
///
/// The thread then stays, watching the server, for two reasons. The
/// kernel's "stop it when I die" (`PR_SET_PDEATHSIG`) is tied to the
/// thread that started the child, not the whole program: were this thread
/// to end, the server would be stopped with it. And a server that stops
/// on its own while the window is open is said, rather than leaving a
/// window that no longer answers.
fn serve_child(app: AppHandle, port: u16) -> std::sync::mpsc::Receiver<Result<(), String>> {
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let server = app.state::<Server>();
        let ready = start_server(&scanrx_bin(), data_arg().as_ref(), port, &server)
            .and_then(|()| wait_ready(port, &server));
        let failed = ready.is_err();
        if failed {
            server.stop();
        }
        let _ = tell.send(ready);
        if failed {
            return;
        }
        // Watch. `stop` takes the child out when the app closes or Keep
        // running hands over to the service, which ends this loop.
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let mut guard = server.child.lock().unwrap();
            let Some(c) = guard.as_mut() else { return };
            if let Ok(Some(status)) = c.try_wait() {
                guard.take();
                drop(guard);
                std::thread::sleep(Duration::from_millis(100));
                let said: Vec<String> = server.said.lock().unwrap().iter().cloned().collect();
                fail(
                    &app,
                    format!("ScanRx stopped ({status}):\n{}", said.join("\n")),
                );
                return;
            }
        }
    });
    told
}

/// Wait until this folder's server answers on the session's port (the
/// service just started, or another window's).
fn wait_joined(session: &Session) -> Result<(), String> {
    let until = Instant::now() + READY_WITHIN;
    while Instant::now() < until {
        if answers(session.port, &session.token, &session.key) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "ScanRx's service did not answer on port {}. What it said: \
         journalctl --user -u {}",
        session.port,
        service::UNIT
    ))
}

/// Get the server going and send the window to it, off the UI thread: the
/// wait would freeze it.
fn launch(app: AppHandle, session: Session, opened: Instant) {
    std::thread::spawn(move || {
        let ready = match session.source {
            Source::Child => serve_child(app.clone(), session.port)
                .recv()
                .unwrap_or_else(|_| Err("ScanRx stopped".into())),
            Source::Join => wait_joined(&session),
        };
        let shown = ready.and_then(|()| {
            // Let the lamp warm its least: from when the page showed, or,
            // if it never says, from when the window opened.
            let mut shown = None;
            while shown.is_none() && opened.elapsed() < OPENING_WAIT_AT_MOST {
                shown = *app.state::<Opening>().0.lock().unwrap();
                if shown.is_none() {
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            let since = shown.unwrap_or(opened);
            std::thread::sleep(WARM_AT_LEAST.saturating_sub(since.elapsed()));
            // Then the sweep, and the server once it has played. A page
            // that cannot be told simply skips it.
            if let Some(w) = app.get_webview_window(MAIN)
                && w.eval("window.scanrxReady && window.scanrxReady()").is_ok()
            {
                std::thread::sleep(SWEEP);
            }
            show_app(&app, &session)
        });
        if let Err(e) = shown {
            app.state::<Server>().stop();
            fail_in_window(&app, e);
        }
    });
}

/// What Settings shows for Keep running.
#[derive(serde::Serialize)]
struct KeepRunning {
    /// Offered here at all.
    available: bool,
    /// The service is enabled: it starts at login and runs with the window
    /// closed.
    on: bool,
}

/// Keep running's state, for the window's Settings.
#[tauri::command]
fn keep_running(session: tauri::State<'_, Session>) -> KeepRunning {
    KeepRunning {
        available: session.keep_running,
        on: session.keep_running && service::enabled(),
    }
}

/// Turn Keep running on or off. On: the app's own server stops and the
/// service takes over, on the same port with the same secrets. Off: the
/// service stops and the app serves again. The window reloads after.
/// Refused while the scanner works: the hand-over would end the job.
#[tauri::command]
async fn set_keep_running(app: AppHandle, on: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>().inner().clone();
        if !session.keep_running {
            return Err("Keep running is not available here".to_string());
        }
        if session.job() != Some(Job::Idle) {
            return Err("The scanner is working. Try again when it has finished.".to_string());
        }
        if on {
            app.state::<Server>().stop();
            let joined = service::enable(&scanrx_bin()).and_then(|()| wait_joined(&session));
            if let Err(e) = joined {
                // The service did not take over: take it back out of login
                // and serve from the app again, so the window keeps working.
                let _ = service::disable();
                let _ = serve_child(app.clone(), session.port).recv();
                return Err(e);
            }
            Ok(())
        } else {
            service::disable()?;
            serve_child(app.clone(), session.port)
                .recv()
                .unwrap_or_else(|_| Err("ScanRx stopped".into()))
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Closing the window while the app's own server is previewing or
/// scanning: the window stays until the scanner has finished, then closes
/// by itself. Never a cancel: the V600 is a machine with a lamp and a
/// motor, and a job cut short (a kill in the lamp's warm-up) once left its
/// firmware hung until it was turned off and on, perhaps with no one at
/// home to do it. A message says why the window is still there. The
/// service (Keep running) carries on by itself, so its window just closes.
///
/// "Its own server" is whether the app holds a child now, not how the
/// session began: Keep running turned off starts one in a window that
/// began by joining the service.
fn close_requested(app: &AppHandle, api: &tauri::CloseRequestApi) {
    // No session: the app is already failing, and closing quits.
    let Some(session) = app.try_state::<Session>().map(|s| s.inner().clone()) else {
        return;
    };
    let waiting = app.state::<Waiting>();
    if waiting.0.load(Ordering::SeqCst) {
        // Closed again while waiting: still waiting.
        api.prevent_close();
        return;
    }
    let own = app.state::<Server>().child.lock().unwrap().is_some();
    let job = if own { session.job() } else { Some(Job::Idle) };
    // Phil's words, formal on purpose.
    match &job {
        Some(Job::Idle) => return,
        // Running, or not answering while it holds a child: taken as
        // working.
        Some(Job::Running(_)) | None => {}
    }
    api.prevent_close();
    waiting.0.store(true, Ordering::SeqCst);
    // Where the app offers Keep running, how to close at once next time.
    let tip = if session.keep_running {
        "\n\nIf you wish to keep this application running in the background, \
         toggle on 'Keep Running' at the bottom of the settings page in the \
         desktop application."
    } else {
        ""
    };
    app.dialog()
        .message(format!(
            "ScanRx is currently performing a precise mechanical operation \
             involving delicate optical technology and has chosen to wait for \
             the operation to complete before risking damage to the attached \
             device.\n\nRest assured, this message and the application will \
             close once the operation is complete.{tip}"
        ))
        .title("ScanRx")
        .kind(MessageDialogKind::Warning)
        .show(|_| {});
    // Off the UI thread: wait for the scanner, then close (the next close
    // request finds it idle and goes through).
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut silent_since: Option<Instant> = None;
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let child_gone = handle.state::<Server>().child.lock().unwrap().is_none();
            match session.job() {
                Some(Job::Idle) => break,
                Some(Job::Running(_)) => silent_since = None,
                // A server that stops answering for good (it stopped, or
                // hung) is no longer protecting a job.
                None if child_gone => break,
                None => {
                    if silent_since.get_or_insert_with(Instant::now).elapsed() > SILENT_FOR {
                        break;
                    }
                }
            }
        }
        handle.state::<Waiting>().0.store(false, Ordering::SeqCst);
        if let Some(w) = handle.get_webview_window(MAIN) {
            let _ = w.close();
        }
    });
}

/// The window was closed during a job and is waiting for it to finish.
#[derive(Default)]
struct Waiting(AtomicBool);

fn main() {
    let mut builder = tauri::Builder::default();
    // One app at a time on the default data folder (first, as the plugin
    // asks). With `--data`, a development copy runs beside the installed
    // one, on a port of its own.
    if data_arg().is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            second_start(app, argv, cwd)
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            keep_running,
            set_keep_running,
            launch_file
        ])
        .manage(LaunchFile(Mutex::new(launch_arg())))
        .manage(Server::default())
        .manage(Opening::default())
        .manage(Waiting::default())
        .setup(|app| {
            let handle = app.handle().clone();
            let session = match Session::new() {
                Ok(s) => s,
                Err(e) => {
                    fail(&handle, e);
                    return Ok(());
                }
            };
            handle.manage(session.clone());
            // The window first, at once: everything after happens in it.
            if let Err(e) = open_window(&handle, &session) {
                fail(&handle, format!("cannot open the window: {e}"));
                return Ok(());
            }
            launch(handle, session, Instant::now());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("scanrx desktop failed to start")
        .run(|app, event| match event {
            RunEvent::WindowEvent {
                label,
                event: WindowEvent::CloseRequested { api, .. },
                ..
            } if label == MAIN => close_requested(app, &api),
            RunEvent::Exit => app.state::<Server>().stop(),
            #[cfg(target_os = "macos")]
            RunEvent::Opened { urls } => opened(app, urls),
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_names_its_file_from_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("scanrx-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("MB1068-4-1.snrx"), "").unwrap();
        let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>().into_iter();
        let want = dir.join("MB1068-4-1.snrx").canonicalize().unwrap();
        // Relative to where it was started, past flags and --data's folder.
        assert_eq!(
            file_arg(args(&["--data", "x", "--y", "MB1068-4-1.snrx"]), &dir),
            Some(want.clone())
        );
        // A full path stays as it is; nothing, or no such file, is none.
        assert_eq!(
            file_arg(args(&[want.to_str().unwrap()]), Path::new("/")),
            Some(want)
        );
        assert_eq!(file_arg(args(&[]), &dir), None);
        assert_eq!(file_arg(args(&["gone.snrx"]), &dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_error_is_a_safe_javascript_string() {
        assert_eq!(js_string("a \"b\"\n\\c"), r#""a \"b\"\n\\c""#);
        assert_eq!(js_string("</script>"), r#""\u003c/script>""#);
        assert_eq!(js_string("\t\u{2028}"), r#""\u0009\u2028""#);
    }
}

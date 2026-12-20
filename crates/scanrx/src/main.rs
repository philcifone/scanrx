//! ScanRx: film scanning and negative conversion, served to any browser on
//! the LAN (SPEC 3.1).
//!
//! - [`api`]: routes and the access token
//! - [`assets`]: the embedded web app
//! - [`browse`]: the server's folders, for Open
//! - [`docs`]: open files, their previews and renders
//!
//! The server shell (token rules, data folder, the start-up message) is
//! copied from photoRx's `crates/photorx/src/main.rs`; read that before
//! changing a copied piece.

/// A line of the server's log (SPEC 3.1, Log): stderr, kept by journald
/// when ScanRx runs as a service, which adds the time. `note!` for what
/// happened, `fault!` for what failed.
macro_rules! note {
    ($($t:tt)*) => { eprintln!("scanrx: {}", format_args!($($t)*)) };
}
macro_rules! fault {
    ($($t:tt)*) => { eprintln!("scanrx: error: {}", format_args!($($t)*)) };
}

mod api;
mod assets;
mod browse;
mod docs;
mod export;
mod flatbed;
mod frames;
mod holder;
mod pdf;
mod profile;
mod project;
mod room;
mod scanner;
mod settings;
mod source;
mod spool;
mod sync;
mod thumbs;
mod tiffw;

use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

/// The environment variable that carries the token.
pub(crate) const TOKEN_ENV: &str = "SCANRX_TOKEN";

#[derive(Parser)]
#[command(
    name = "scanrx",
    version,
    about = "Film scanning and negative conversion"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the web app.
    Serve(ServeArgs),
}

#[derive(Args)]
struct ServeArgs {
    /// Address to listen on. 0.0.0.0 for the LAN or a VPN (use a token).
    #[arg(long, default_value = "127.0.0.1")]
    host: IpAddr,
    /// Port to listen on.
    #[arg(long, default_value_t = 7676)]
    port: u16,
    /// The data folder: settings and the desktop app's token. Default:
    /// $XDG_DATA_HOME/scanrx, or ~/.local/share/scanrx.
    #[arg(long)]
    data: Option<PathBuf>,
    /// Require an access token. Without a value it comes from --token-file
    /// or SCANRX_TOKEN, or else one is generated and printed.
    #[arg(long, num_args = 0..=1, default_missing_value = "")]
    token: Option<Option<String>>,
    /// Read the access token from a file (its first line).
    #[arg(long)]
    token_file: Option<PathBuf>,
    /// Scan from this file instead of the scanner (for development).
    #[arg(long, hide = true)]
    fake_scan: Option<PathBuf>,
    /// The resolution the --fake-scan file was scanned at.
    #[arg(long, hide = true, default_value_t = 800)]
    fake_scan_dpi: u32,
    /// Scan pages on the flatbed from this file (for development): a raw
    /// scan of the whole glass, linear, as ScanRx scans.
    #[arg(long, hide = true)]
    fake_page: Option<PathBuf>,
    /// The resolution the --fake-page file was scanned at.
    #[arg(long, hide = true, default_value_t = 400)]
    fake_page_dpi: u32,
}

/// The development stand-in for the scanner: --fake-scan for the film
/// unit, --fake-page for the flatbed (either one serves both when alone);
/// None when neither is given.
fn fake_scanner(args: &ServeArgs) -> Option<Box<dyn scanner::Scanner>> {
    let page = args.fake_page.clone().map(|path| {
        Box::new(scanner::FileScanner {
            path,
            dpi: args.fake_page_dpi,
            page: None,
        })
    });
    match (&args.fake_scan, page) {
        (Some(path), page) => Some(Box::new(scanner::FileScanner {
            path: path.clone(),
            dpi: args.fake_scan_dpi,
            page,
        })),
        (None, Some(page)) => Some(page),
        (None, None) => None,
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Serve(args) => serve(args),
    }
}

fn serve(args: ServeArgs) -> Result<()> {
    let scanner =
        fake_scanner(&args).unwrap_or_else(|| Box::new(scanner::Scanimage::new(profile::ACTIVE)));
    let data = match args.data {
        Some(d) => d,
        None => default_data()?,
    };
    std::fs::create_dir_all(&data).with_context(|| format!("creating {}", data.display()))?;

    let file_token = args
        .token_file
        .as_deref()
        .map(read_token_file)
        .transpose()?;
    let (token, generated) = resolve_token(args.token, file_token, std::env::var(TOKEN_ENV).ok())?;

    let state = Arc::new(api::AppState {
        token: token.clone(),
        cookie: api::token_cookie(args.port),
        places: browse::Places::from_env(),
        docs: docs::Docs::default(),
        station: holder::Station::new(scanner).spooling(spool::default_dir()),
        settings: settings::Store::open(&data)?,
        heavy: tokio::sync::Semaphore::new(api::HEAVY),
        thumbs: thumbs::default_dir()
            .map(thumbs::Thumbs::in_dir)
            .unwrap_or_default(),
    });

    let addr = SocketAddr::new(args.host, args.port);
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .with_context(|| format!("cannot listen on {addr}"))?;
        announce(args.host, args.port, token.as_deref(), generated, &data);
        axum::serve(listener, api::router(state))
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
            .context("server stopped")
    })
}

/// `$XDG_DATA_HOME/scanrx`, or `~/.local/share/scanrx`.
fn default_data() -> Result<PathBuf> {
    if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()) {
        return Ok(PathBuf::from(x).join("scanrx"));
    }
    let home = std::env::var_os("HOME").context("no HOME; pass --data")?;
    Ok(PathBuf::from(home).join(".local/share/scanrx"))
}

/// Print where to point a browser, plus a warning about exposure.
fn announce(host: IpAddr, port: u16, token: Option<&str>, generated: bool, data: &Path) {
    let suffix = match token {
        None => String::new(),
        Some(t) if generated => format!("/?token={t}"),
        Some(_) => "/?token=...".to_string(),
    };
    let url = |ip: IpAddr| match ip {
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}{suffix}"),
        IpAddr::V4(v4) => format!("http://{v4}:{port}{suffix}"),
    };
    eprintln!("scanrx serve {}", env!("CARGO_PKG_VERSION"));
    if host.is_unspecified() {
        // Listening everywhere: list this machine's addresses (LAN, VPN).
        let mut addrs: Vec<IpAddr> = if_addrs::get_if_addrs()
            .map(|v| v.into_iter().map(|i| i.ip()).collect())
            .unwrap_or_default();
        addrs.retain(|ip| ip.is_ipv4() || host.is_ipv6());
        addrs.sort_by_key(|ip| (ip.is_loopback(), *ip));
        addrs.dedup();
        for ip in addrs {
            eprintln!("  open {}", url(ip));
        }
    } else {
        eprintln!("  open {}", url(host));
    }
    eprintln!("  data: {}", data.display());
    if token.is_some() && !generated {
        eprintln!("  (the token is the one you supplied; it is not printed)");
    }
    if !host.is_loopback() && token.is_none() {
        eprintln!(
            "  warning: reachable from other machines with no access token \
             (set {TOKEN_ENV} or add --token)"
        );
    }
    if !assets::BUILT {
        eprintln!("  note: built without the web UI; run `just web` and rebuild");
    }
    eprintln!("  Ctrl-C to stop");
}

/// Pick the access token (glitchRx's rules): `--token=SECRET`, then
/// `--token-file`, then SCANRX_TOKEN; a bare `--token` with none of those
/// generates one. Returns the token and whether it was generated (only a
/// generated token is printed, so a chosen one stays out of logs).
fn resolve_token(
    flag: Option<Option<String>>,
    file: Option<String>,
    env: Option<String>,
) -> Result<(Option<String>, bool)> {
    let given = |t: String, what: &str| -> Result<(Option<String>, bool)> {
        check_token(&t, what)?;
        Ok((Some(t), false))
    };
    if let Some(Some(t)) = &flag
        && !t.is_empty()
    {
        return given(t.clone(), "--token");
    }
    if let Some(t) = file {
        return given(t, "the --token-file");
    }
    if let Some(t) = env.filter(|t| !t.is_empty()) {
        return given(t, TOKEN_ENV);
    }
    Ok(match flag {
        Some(_) => (Some(random_hex(16)?), true),
        None => (None, false),
    })
}

/// A token travels in a URL and a cookie, so it is limited to characters
/// that need no escaping in either.
fn check_token(t: &str, what: &str) -> Result<()> {
    if t.is_empty() {
        bail!("{what} is empty");
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_.~".contains(c))
    {
        bail!("{what} may only use letters, digits and -_.~");
    }
    Ok(())
}

fn read_token_file(path: &Path) -> Result<String> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("--token-file {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path)
            && meta.permissions().mode() & 0o077 != 0
        {
            eprintln!(
                "scanrx: warning: {} can be read by other users (chmod 600 it)",
                path.display()
            );
        }
    }
    Ok(text.lines().next().unwrap_or("").trim().to_string())
}

/// `n` random bytes from the kernel, as hex.
fn random_hex(n: usize) -> Result<String> {
    let mut buf = vec![0u8; n];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> Option<String> {
        Some(v.to_string())
    }

    #[test]
    fn token_precedence() {
        assert_eq!(resolve_token(None, None, None).unwrap(), (None, false));
        assert_eq!(
            resolve_token(Some(s("flag")), s("file"), s("env")).unwrap(),
            (s("flag"), false)
        );
        assert_eq!(
            resolve_token(Some(None), s("file"), s("env")).unwrap(),
            (s("file"), false)
        );
        assert_eq!(
            resolve_token(None, None, s("env")).unwrap(),
            (s("env"), false)
        );
        // A bare --token with nothing else: generated, 32 hex digits.
        let (t, generated) = resolve_token(Some(None), None, None).unwrap();
        assert!(generated);
        assert_eq!(t.unwrap().len(), 32);
    }

    #[test]
    fn token_characters() {
        assert!(check_token("abc-DEF_1.2~", "t").is_ok());
        assert!(check_token("has space", "t").is_err());
        assert!(check_token("semi;colon", "t").is_err());
        assert!(check_token("", "t").is_err());
    }
}

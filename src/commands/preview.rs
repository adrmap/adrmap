//! `adrmap preview`: serves the site from memory and reloads open pages when
//! the ADRs, their attachments or `adrmap.toml` change.

use std::convert::Infallible;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use axum::extract::State;
use axum::http::{header, StatusCode, Uri};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::Router;
use notify_debouncer_mini::notify::RecursiveMode;
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, DebouncedEventBatch};
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::config::CONFIG_FILE;
use crate::repo::Project;
use crate::site::{self, Site};
use crate::validate::Diagnostic;

const RELOAD_JS: &str = include_str!("../../assets/reload.js");
const EVENTS_PATH: &str = "/__adrmap/events";
const DEBOUNCE: Duration = Duration::from_millis(200);

#[derive(Clone)]
struct AppState {
    site: Arc<RwLock<Site>>,
    reload: broadcast::Sender<()>,
}

pub fn run(root: &Path, port: u16, open: bool) -> Result<()> {
    let loaded = Project::load(root)?;
    report(&loaded.diagnostics);
    let project = &loaded.project;
    // Canonical, like the paths in the file events, so they can be compared.
    let watched_dirs: Vec<PathBuf> = project
        .config
        .adr
        .dirs
        .iter()
        .map(|d| canonical(&root.join(d)))
        .collect();
    let state = AppState {
        site: Arc::new(RwLock::new(site::render(project, &loaded.diagnostics)?)),
        reload: broadcast::channel(16).0,
    };

    let runtime = tokio::runtime::Runtime::new().context("cannot start the async runtime")?;
    let listener = runtime.block_on(bind(port))?;
    let url = format!("http://localhost:{}", listener.local_addr()?.port());

    // Kept alive until the process ends; dropping it stops watching.
    let _watcher = watch(root, &watched_dirs, state.clone())?;

    println!("Preview: {url}");
    println!("Watching for changes, press Ctrl+C to stop.");
    if open {
        if let Err(err) = open::that_detached(&url) {
            eprintln!("warning: cannot open the browser: {err}");
        }
    }

    let app = Router::new()
        .route(EVENTS_PATH, get(events))
        .fallback(get(serve_file))
        .with_state(state);
    runtime
        .block_on(async { axum::serve(listener, app).await })
        .context("preview server failed")
}

async fn bind(port: u16) -> Result<tokio::net::TcpListener> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => Ok(listener),
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => {
            bail!("port {port} is already in use, choose another one with --port <PORT>")
        }
        Err(err) => Err(err).with_context(|| format!("cannot listen on port {port}")),
    }
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Watches the ADR directories (with their attachments, recursively) and `adrmap.toml`;
/// re-renders on every change.
fn watch(
    root: &Path,
    dirs: &[PathBuf],
    state: AppState,
) -> Result<notify_debouncer_mini::Debouncer<notify_debouncer_mini::notify::RecommendedWatcher>> {
    let project_root = root.to_path_buf();
    let adr_dirs = dirs.to_vec();
    let mut debouncer = new_debouncer(DEBOUNCE, move |result: DebounceEventResult| {
        let relevant = match result {
            Ok(DebouncedEventBatch::Events(events)) => {
                events.iter().any(|e| is_relevant(&e.path, &adr_dirs))
            }
            // Events were missed: re-render to be safe.
            Ok(_) => true,
            Err(err) => {
                eprintln!("warning: watching files failed: {err}");
                false
            }
        };
        if relevant {
            rebuild(&project_root, &state);
        }
    })
    .context("cannot watch files")?;
    let watcher = debouncer.watcher();
    for dir in dirs {
        watcher
            .watch(dir, RecursiveMode::Recursive)
            .with_context(|| format!("cannot watch {}", dir.display()))?;
    }
    // The root itself, non-recursively, for adrmap.toml: watching the file
    // directly would miss editors that save by replacing it.
    watcher
        .watch(&canonical(root), RecursiveMode::NonRecursive)
        .with_context(|| format!("cannot watch {}", root.display()))?;
    Ok(debouncer)
}

/// `adrmap.toml`, or an ADR or attachment: a file in an ADR directory that is not hidden
/// (`.DS_Store`, `.x.md.swp`) or an editor backup (`x.md~`).
fn is_relevant(path: &Path, adr_dirs: &[PathBuf]) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name == CONFIG_FILE {
        return true;
    }
    let Some(rel) = adr_dirs.iter().find_map(|dir| path.strip_prefix(dir).ok()) else {
        return false;
    };
    let hidden = rel
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
    !hidden && !name.ends_with('~')
}

/// Prints the problems found in the ADRs to stderr; invalid ADRs are skipped.
fn report(diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        eprintln!("{diagnostic}");
    }
    if diagnostics.iter().any(Diagnostic::is_adr_error) {
        eprintln!("(invalid ADRs are left out of the preview until they are fixed)");
    }
}

/// Re-renders the site, skipping invalid ADRs; if the project cannot be loaded
/// at all (e.g. a broken adrmap.toml), keeps serving the last good one.
fn rebuild(root: &Path, state: &AppState) {
    let result = Project::load(root).and_then(|loaded| {
        let site = site::render(&loaded.project, &loaded.diagnostics)?;
        Ok((site, loaded.diagnostics))
    });
    match result {
        Ok((site, diagnostics)) => {
            *state.site.write().unwrap() = site;
            println!("Change detected, site re-rendered");
            report(&diagnostics);
            // No receivers (no open page) is not an error.
            let _ = state.reload.send(());
        }
        Err(err) => eprintln!("error: {err:#}\n(still serving the last good version)"),
    }
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(state.reload.subscribe())
        .map(|_| Ok(Event::default().event("reload").data("reload")));
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn serve_file(State(state): State<AppState>, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let key = if path.is_empty() || path.ends_with('/') {
        format!("{path}index.html")
    } else {
        path.to_string()
    };

    let site = state.site.read().unwrap();
    if let Some(content) = site.files.get(Path::new(&key)) {
        let content_type = content_type(&key);
        let body = if content_type.starts_with("text/html") {
            inject_reload(content)
        } else {
            content.clone()
        };
        // Always revalidate: a replaced image shows up on reload.
        let headers = [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ];
        return (headers, body).into_response();
    }
    // `/adr/<id>` → `/adr/<id>/`, so the relative links on the page resolve.
    if site
        .files
        .contains_key(Path::new(&format!("{key}/index.html")))
    {
        return Redirect::permanent(&format!("/{key}/")).into_response();
    }
    (StatusCode::NOT_FOUND, "404 Not Found").into_response()
}

fn content_type(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("pdf") => "application/pdf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("csv") => "text/csv; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Inserts the reload script before the last `</body>`, or appends it.
fn inject_reload(html: &[u8]) -> Vec<u8> {
    let script = format!("<script>\n{RELOAD_JS}</script>\n");
    let pos = html
        .windows(b"</body>".len())
        .rposition(|w| w.eq_ignore_ascii_case(b"</body>"))
        .unwrap_or(html.len());
    let mut out = Vec::with_capacity(html.len() + script.len());
    out.extend_from_slice(&html[..pos]);
    out.extend_from_slice(script.as_bytes());
    out.extend_from_slice(&html[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_reload_script_before_body_end() {
        let html = String::from_utf8(inject_reload(b"<html><body><p>x</p></body></html>")).unwrap();
        let script = html.find(EVENTS_PATH).expect("script injected");
        assert!(script > html.find("<p>x</p>").unwrap());
        assert!(script < html.find("</body>").unwrap());
        assert!(html.ends_with("</body></html>"));
    }

    #[test]
    fn appends_reload_script_without_body_end() {
        let html = String::from_utf8(inject_reload(b"<p>x</p>")).unwrap();
        assert!(html.starts_with("<p>x</p><script>"), "{html}");
        assert!(html.trim_end().ends_with("</script>"), "{html}");
    }

    #[test]
    fn content_type_by_extension() {
        assert_eq!(content_type("index.html"), "text/html; charset=utf-8");
        assert_eq!(content_type("assets/style.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("adr/img/arch.PNG"), "image/png");
        assert_eq!(content_type("adr/files/x.pdf"), "application/pdf");
        assert_eq!(content_type("x.bin"), "application/octet-stream");
    }

    #[test]
    fn only_adrs_attachments_and_config_trigger_rebuild() {
        let dirs = [PathBuf::from("/p/docs/adr")];
        let relevant = |p: &str| is_relevant(Path::new(p), &dirs);
        assert!(relevant("/p/docs/adr/20260101-x.md"));
        assert!(relevant("/p/docs/adr/img/arch.png"));
        assert!(relevant("/p/adrmap.toml"));
        assert!(!relevant("/p/.adrmap"));
        assert!(!relevant("/p/Cargo.toml"));
        assert!(!relevant("/p/README.md"));
        assert!(!relevant("/p/docs/adr/.DS_Store"));
        assert!(!relevant("/p/docs/adr/.git/index"));
        assert!(!relevant("/p/docs/adr/20260101-x.md~"));
    }
}

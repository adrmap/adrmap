use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// Kills the preview server when the test ends, even on panic.
struct Preview {
    child: Child,
    port: u16,
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn adrmap(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_adrmap"));
    cmd.current_dir(dir);
    cmd
}

fn start_preview(dir: &Path, port: u16) -> Preview {
    let mut child = adrmap(dir)
        .args(["preview", "--port", &port.to_string()])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let port = line
        .trim()
        .strip_prefix("Preview: http://localhost:")
        .unwrap_or_else(|| panic!("unexpected first line: {line:?}"))
        .parse()
        .unwrap();
    // Keep draining stdout so the server never blocks on a full pipe.
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut stdout, &mut std::io::sink());
    });
    Preview { child, port }
}

/// A minimal HTTP/1.1 GET; returns (status, body).
fn get(port: u16, path: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let status = response[9..12].parse().unwrap();
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

fn first_adr(dir: &Path) -> (String, std::path::PathBuf) {
    let today = chrono::Local::now().date_naive().format("%Y%m%d");
    let id = format!("{today}-use-architecture-decision-records");
    let path = dir.join(format!("docs/adr/{id}.md"));
    (id, path)
}

fn init(dir: &Path) {
    assert!(adrmap(dir).arg("init").status().unwrap().success());
}

fn wait_until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("timed out waiting for {what}");
}

#[test]
fn preview_serves_site_and_rerenders_on_change() {
    let tmp = TempDir::new().unwrap();
    init(tmp.path());
    let (id, path) = first_adr(tmp.path());
    let preview = start_preview(tmp.path(), 0);

    let (status, index) = get(preview.port, "/");
    assert_eq!(status, 200);
    assert!(
        index.contains("Use Architecture Decision Records"),
        "{index}"
    );
    assert!(index.contains("/__adrmap/events"), "reload script injected");
    let (status, css) = get(preview.port, "/assets/style.css");
    assert_eq!(status, 200);
    assert!(!css.contains("__adrmap"));
    assert_eq!(get(preview.port, "/nope").0, 404);
    assert_eq!(get(preview.port, &format!("/adr/{id}")).0, 308);

    // Same HTML as `build`, apart from the reload script.
    assert!(adrmap(tmp.path()).arg("build").status().unwrap().success());
    let built =
        fs::read_to_string(tmp.path().join(format!(".adrmap/out/adr/{id}/index.html"))).unwrap();
    let (_, served) = get(preview.port, &format!("/adr/{id}/"));
    let script_start = served.find("<script>").unwrap();
    let script_end =
        script_start + served[script_start..].find("</script>\n").unwrap() + "</script>\n".len();
    let stripped = format!("{}{}", &served[..script_start], &served[script_end..]);
    assert_eq!(stripped, built);
    assert!(!built.contains("__adrmap/events"));

    // Editing an ADR re-renders it.
    let src = fs::read_to_string(&path).unwrap();
    fs::write(
        &path,
        src.replace(
            "title: Use Architecture Decision Records",
            "title: Record Decisions",
        ),
    )
    .unwrap();
    wait_until("the edited title", || {
        get(preview.port, &format!("/adr/{id}/"))
            .1
            .contains("Record Decisions")
    });

    // A broken ADR keeps the last good site and the server running.
    let broken = tmp.path().join("docs/adr/20200101-broken.md");
    fs::write(
        &broken,
        "---\ntitle: Broken\nstatus: maybe\ndate: 2020-01-01\n---\n",
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(1000));
    let (status, index) = get(preview.port, "/");
    assert_eq!(status, 200);
    assert!(index.contains("Record Decisions"), "{index}");

    // A new ADR appears in the list once the broken one is fixed.
    fs::remove_file(&broken).unwrap();
    fs::write(
        tmp.path().join("docs/adr/20200101-use-postgres.md"),
        "---\ntitle: Use Postgres\nstatus: accepted\ndate: 2020-01-01\n---\n\nPostgres.\n",
    )
    .unwrap();
    wait_until("the new ADR in the list", || {
        get(preview.port, "/").1.contains("Use Postgres")
    });
}

#[test]
fn preview_fails_when_port_is_taken() {
    let tmp = TempDir::new().unwrap();
    init(tmp.path());
    let first = start_preview(tmp.path(), 0);

    let output = adrmap(tmp.path())
        .args(["preview", "--port", &first.port.to_string()])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("port {} is already in use", first.port)),
        "{stderr}"
    );
    assert!(stderr.contains("--port"), "{stderr}");
}

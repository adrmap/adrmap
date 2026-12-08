//! `adrmap mcp`: the read-only MCP server, driven over stdio with JSON-RPC like an agent does.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

use serde_json::{json, Value};
use tempfile::TempDir;

const TIMEOUT: Duration = Duration::from_secs(20);

/// A running `adrmap mcp`, initialized.
struct Server {
    child: Child,
    stdin: ChildStdin,
    /// Every stdout line, as read.
    lines: Receiver<String>,
    next_id: u64,
}

impl Server {
    fn start(dir: &Path, args: &[&str]) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_adrmap"))
            .arg("mcp")
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut server = Server {
            child,
            stdin,
            lines,
            next_id: 1,
        };
        let init = server.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "cli_mcp", "version": "1"},
            }),
        );
        assert_eq!(init["serverInfo"]["name"], "adrmap", "{init}");
        server.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        server
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").unwrap();
        self.stdin.flush().unwrap();
    }

    /// Sends a request and returns its `result`. Every stdout line must be JSON-RPC.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let line = self
                .lines
                .recv_timeout(TIMEOUT)
                .unwrap_or_else(|_| panic!("no answer to {method}"));
            let message: Value = serde_json::from_str(&line)
                .unwrap_or_else(|err| panic!("stdout is not JSON-RPC ({err}): {line}"));
            assert_eq!(message["jsonrpc"], "2.0", "{line}");
            if message["id"] == id {
                assert!(message.get("error").is_none(), "{line}");
                return message["result"].clone();
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name": tool, "arguments": arguments}))
    }

    /// The structured result of a successful tool call.
    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        let result = self.call(tool, arguments);
        assert_ne!(result["isError"], true, "{result}");
        result["structuredContent"].clone()
    }

    /// The message of a failed tool call.
    fn error(&mut self, tool: &str, arguments: Value) -> String {
        let result = self.call(tool, arguments);
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// Closes stdin: the server exits. Returns its stderr.
    fn stop(self) -> String {
        drop(self.stdin);
        let output = self.child.wait_with_output().unwrap();
        assert!(output.status.success(), "{output:?}");
        // Nothing but MCP messages, all read already.
        assert!(self.lines.try_iter().all(|l| l.trim().is_empty()));
        String::from_utf8(output.stderr).unwrap()
    }
}

fn adr(title: &str, status: &str, date: &str, extra: &str) -> String {
    format!("---\ntitle: {title}\nstatus: {status}\ndate: {date}\n{extra}---\n# {title}\n\nWe decided.\n")
}

/// A project with three ADRs, the newest superseding the oldest.
fn project() -> TempDir {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("docs/adr");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        tmp.path().join("adrmap.toml"),
        "[project]\nname = \"t\"\n[adr]\ndirs = [\"docs/adr\"]\n",
    )
    .unwrap();
    fs::write(
        dir.join("20260101-use-mysql.md"),
        adr("Use MySQL", "superseded", "2026-01-01", ""),
    )
    .unwrap();
    fs::write(
        dir.join("20260301-use-rest.md"),
        adr(
            "Use REST",
            "accepted",
            "2026-03-01",
            "tags: [api]\ndeciders: [Ann, Bob]\n",
        ),
    )
    .unwrap();
    fs::write(
        dir.join("20260601-use-postgres.md"),
        adr(
            "Use Postgres",
            "accepted",
            "2026-06-01",
            "tags: [db]\nsupersedes: [20260101-use-mysql]\n",
        ),
    )
    .unwrap();
    tmp
}

fn ids(list: &Value) -> Vec<&str> {
    list["adrs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect()
}

#[test]
fn lists_exactly_four_described_tools() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    let tools = server.request("tools/list", json!({}));
    let mut names = Vec::new();
    for tool in tools["tools"].as_array().unwrap() {
        names.push(tool["name"].as_str().unwrap().to_string());
        let description = tool["description"].as_str().unwrap();
        assert!(
            description.contains("architectural decisions"),
            "{description}"
        );
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert_eq!(tool["outputSchema"]["type"], "object", "{tool}");
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
    }
    names.sort();
    assert_eq!(
        names,
        ["get_adr", "get_history", "list_adrs", "search_adrs"]
    );
    let schema = |name: &str| {
        tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()["inputSchema"]
            .clone()
    };
    assert_eq!(schema("get_adr")["required"], json!(["adr"]));
    let search = schema("search_adrs");
    assert_eq!(search["required"], json!(["query"]));
    for name in ["search_adrs", "list_adrs"] {
        let properties = schema(name)["properties"].clone();
        for filter in ["status", "tag", "decider", "package", "from", "to", "limit"] {
            assert!(properties.get(filter).is_some(), "{name} {filter}");
        }
    }
    // The six statuses, as an enum.
    let status = search["properties"]["status"]["items"]["$ref"]
        .as_str()
        .unwrap();
    let status = &search["$defs"][status.rsplit('/').next().unwrap()];
    assert_eq!(
        status["enum"],
        json!([
            "draft",
            "proposed",
            "accepted",
            "rejected",
            "deprecated",
            "superseded"
        ])
    );
    server.stop();
}

#[test]
fn list_adrs_gives_every_field_newest_first() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    let list = server.ok("list_adrs", json!({}));
    assert_eq!(list["total"], 3);
    assert_eq!(list["skipped"], json!([]));
    assert_eq!(
        ids(&list),
        [
            "20260601-use-postgres",
            "20260301-use-rest",
            "20260101-use-mysql"
        ]
    );
    assert_eq!(
        list["adrs"][1],
        json!({
            "id": "20260301-use-rest",
            "title": "Use REST",
            "status": "accepted",
            "date": "2026-03-01",
            "tags": ["api"],
            "deciders": ["Ann", "Bob"],
            "package": null,
            "path": "docs/adr/20260301-use-rest.md",
            "supersedes": [],
            "superseded_by": [],
        })
    );
    assert_eq!(list["adrs"][0]["supersedes"], json!(["20260101-use-mysql"]));
    assert_eq!(
        list["adrs"][2]["superseded_by"],
        json!(["20260601-use-postgres"])
    );
    let text = server.call("list_adrs", json!({}))["content"][0]["text"].clone();
    assert_eq!(text, "3 ADRs");

    let limited = server.call("list_adrs", json!({"limit": 1}));
    assert_eq!(limited["structuredContent"]["total"], 3);
    assert_eq!(
        ids(&limited["structuredContent"]),
        ["20260601-use-postgres"]
    );
    assert_eq!(limited["content"][0]["text"], "3 ADRs, the newest 1 shown");
    let stderr = server.stop();
    assert!(stderr.contains("serving"), "{stderr}");
}

#[test]
fn get_adr_resolves_like_the_cli() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    let detail = server.ok("get_adr", json!({"adr": "use-postgres"}));
    assert_eq!(detail["id"], "20260601-use-postgres");
    assert_eq!(detail["title"], "Use Postgres");
    assert_eq!(detail["status"], "accepted");
    assert_eq!(detail["tags"], json!(["db"]));
    assert_eq!(detail["supersedes"], json!(["20260101-use-mysql"]));
    assert_eq!(detail["body"], "# Use Postgres\n\nWe decided.\n");
    // The full id and a unique part work too.
    for reference in ["20260301-use-rest", "rest"] {
        assert_eq!(
            server.ok("get_adr", json!({"adr": reference}))["id"],
            "20260301-use-rest"
        );
    }

    assert_eq!(
        server.error("get_adr", json!({"adr": "oracle"})),
        "ADR not found: oracle"
    );
    assert_eq!(
        server.error("get_adr", json!({"adr": "use"})),
        "ambiguous ADR reference `use`, candidates: 20260101-use-mysql, 20260301-use-rest, 20260601-use-postgres"
    );
    server.stop();
}

#[test]
fn invalid_adrs_are_skipped_with_the_reason() {
    let tmp = project();
    fs::write(
        tmp.path().join("docs/adr/20260401-use-grpc.md"),
        adr("Use gRPC", "foo", "2026-04-01", ""),
    )
    .unwrap();
    let mut server = Server::start(tmp.path(), &[]);
    let list = server.ok("list_adrs", json!({}));
    assert_eq!(list["total"], 3);
    assert!(!ids(&list).contains(&"20260401-use-grpc"));
    let skipped = list["skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{list}");
    assert_eq!(skipped[0]["path"], "docs/adr/20260401-use-grpc.md");
    let message = skipped[0]["message"].as_str().unwrap();
    assert!(message.contains("unknown status"), "{message}");
    let text = server.call("list_adrs", json!({}))["content"][0]["text"].clone();
    assert_eq!(text, "3 ADRs (1 skipped)");
    server.stop();
}

#[test]
fn sees_adrs_written_while_running() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    assert_eq!(server.ok("list_adrs", json!({}))["total"], 3);

    let new = Command::new(env!("CARGO_BIN_EXE_adrmap"))
        .args(["new", "Use Kafka", "--status", "proposed", "--no-edit"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(new.status.success(), "{new:?}");

    let list = server.ok("list_adrs", json!({}));
    assert_eq!(list["total"], 4);
    assert!(list["adrs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["title"] == "Use Kafka" && a["status"] == "proposed"));
    assert_eq!(
        server.ok("get_adr", json!({"adr": "use-kafka"}))["title"],
        "Use Kafka"
    );
    server.stop();
}

#[test]
fn finds_the_root_from_a_subdirectory_or_root_flag() {
    let tmp = project();
    let mut server = Server::start(&tmp.path().join("docs/adr"), &[]);
    let list = server.ok("list_adrs", json!({}));
    assert_eq!(list["total"], 3);
    // Paths stay relative to the project root.
    assert_eq!(list["adrs"][0]["path"], "docs/adr/20260601-use-postgres.md");
    server.stop();

    let elsewhere = TempDir::new().unwrap();
    let root = tmp.path().to_str().unwrap();
    let mut server = Server::start(elsewhere.path(), &["--root", root]);
    assert_eq!(server.ok("list_adrs", json!({}))["total"], 3);
    server.stop();
}

#[test]
fn without_adrmap_toml_the_tools_explain_and_the_server_keeps_running() {
    let tmp = TempDir::new().unwrap();
    let mut server = Server::start(tmp.path(), &[]);
    let message = server.error("list_adrs", json!({}));
    assert!(
        message.starts_with("no adrmap.toml found from ")
            && message.ends_with(" upwards; run adrmap init"),
        "{message}"
    );
    let message = server.error("get_adr", json!({"adr": "x"}));
    assert!(message.contains("run adrmap init"), "{message}");

    // adrmap init while running: the next call finds the project.
    let init = Command::new(env!("CARGO_BIN_EXE_adrmap"))
        .arg("init")
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    assert_eq!(server.ok("list_adrs", json!({}))["total"], 1);

    let stderr = server.stop();
    assert!(stderr.contains("no adrmap.toml found"), "{stderr}");
}

#[test]
fn lists_every_package_of_the_demo() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let mut server = Server::start(&demo, &[]);
    let list = server.ok("list_adrs", json!({"limit": 1000}));
    let adrs = list["adrs"].as_array().unwrap();
    assert_eq!(list["total"], adrs.len());
    assert!(adrs.len() >= 20, "{list}");
    assert_eq!(list["skipped"], json!([]));
    let dates: Vec<&str> = adrs.iter().map(|a| a["date"].as_str().unwrap()).collect();
    assert!(dates.windows(2).all(|w| w[0] >= w[1]), "{dates:?}");
    for field in [
        "id",
        "title",
        "status",
        "date",
        "tags",
        "deciders",
        "package",
        "path",
        "supersedes",
        "superseded_by",
    ] {
        assert!(adrs.iter().all(|a| a.get(field).is_some()), "{field}");
    }
    let packaged = adrs.iter().find(|a| a["package"] == "ledger").unwrap();
    let id = packaged["id"].as_str().unwrap();
    assert!(id.starts_with("ledger/"), "{id}");
    assert_eq!(server.ok("get_adr", json!({"adr": id}))["id"], id);
    server.stop();
}

fn search_ids(results: &Value) -> Vec<&str> {
    results["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap())
        .collect()
}

#[test]
fn search_adrs_finds_typos_and_prefixes_title_matches_first() {
    let tmp = project();
    fs::write(
        tmp.path().join("docs/adr/20260701-use-kafka.md"),
        "---\ntitle: Use Kafka\nstatus: proposed\ndate: 2026-07-01\n---\n\
         Events go to Kafka; the outbox lives in Postgres.\n",
    )
    .unwrap();
    let mut server = Server::start(tmp.path(), &[]);
    for query in ["postgres", "postgrs", "postg", "POSTGRES"] {
        let results = server.ok("search_adrs", json!({"query": query}));
        // The title match first, the text-only match behind it.
        assert_eq!(
            search_ids(&results),
            ["20260601-use-postgres", "20260701-use-kafka"],
            "{query}"
        );
        assert_eq!(results["total"], 2);
    }
    let results = server.ok("search_adrs", json!({"query": "postgres"}));
    let first = &results["results"][0];
    assert_eq!(first["title"], "Use Postgres");
    assert_eq!(first["status"], "accepted");
    assert_eq!(first["path"], "docs/adr/20260601-use-postgres.md");
    assert!(first["score"].as_f64().unwrap() > results["results"][1]["score"].as_f64().unwrap());
    let snippet = results["results"][1]["snippet"].as_str().unwrap();
    assert_eq!(snippet, "Events go to Kafka; the outbox lives in Postgres.");

    // Every word must match.
    let both = server.ok("search_adrs", json!({"query": "kafka outbox"}));
    assert_eq!(search_ids(&both), ["20260701-use-kafka"]);
    assert!(search_ids(&server.ok("search_adrs", json!({"query": "kafka mysql"}))).is_empty());

    let text = server.call("search_adrs", json!({"query": "postgres", "limit": 1}));
    assert_eq!(
        text["content"][0]["text"],
        "2 ADRs match \"postgres\", the best 1 shown"
    );
    assert_eq!(
        search_ids(&text["structuredContent"]),
        ["20260601-use-postgres"]
    );
    server.stop();
}

#[test]
fn get_history_gives_the_whole_chain_from_its_middle() {
    let tmp = project();
    let dir = tmp.path().join("docs/adr");
    // Postgres is superseded too: mysql <- postgres <- cockroach.
    fs::write(
        dir.join("20260601-use-postgres.md"),
        adr(
            "Use Postgres",
            "superseded",
            "2026-06-01",
            "supersedes: [20260101-use-mysql]\n",
        ),
    )
    .unwrap();
    fs::write(
        dir.join("20260901-use-cockroachdb.md"),
        adr(
            "Use CockroachDB",
            "accepted",
            "2026-09-01",
            "supersedes: [20260601-use-postgres]\n",
        ),
    )
    .unwrap();
    let mut server = Server::start(tmp.path(), &[]);
    let result = server.call("get_history", json!({"adr": "postgres"}));
    assert_eq!(
        result["content"][0]["text"],
        "20260601-use-postgres: 3 ADRs in its supersede history, in force: 20260901-use-cockroachdb"
    );
    let history = &result["structuredContent"];
    assert_eq!(history["adr"], "20260601-use-postgres");
    assert_eq!(history["current"], json!(["20260901-use-cockroachdb"]));
    assert_eq!(history["warning"], Value::Null);
    let nodes = history["nodes"].as_array().unwrap();
    let field = |name: &str| -> Vec<Value> { nodes.iter().map(|n| n[name].clone()).collect() };
    assert_eq!(
        field("id"),
        [
            "20260101-use-mysql",
            "20260601-use-postgres",
            "20260901-use-cockroachdb"
        ]
    );
    assert_eq!(field("status"), ["superseded", "superseded", "accepted"]);
    assert_eq!(field("queried"), [false, true, false]);
    assert_eq!(field("current"), [false, false, true]);
    assert_eq!(nodes[1]["supersedes"], json!(["20260101-use-mysql"]));
    assert_eq!(
        nodes[1]["superseded_by"],
        json!(["20260901-use-cockroachdb"])
    );
    assert_eq!(nodes[1]["date"], "2026-06-01");
    assert_eq!(nodes[1]["package"], Value::Null);
    assert_eq!(
        history["edges"],
        json!([
            {"from": "20260601-use-postgres", "to": "20260101-use-mysql"},
            {"from": "20260901-use-cockroachdb", "to": "20260601-use-postgres"},
        ])
    );

    // No links: the ADR alone, not an error.
    let alone = server.call("get_history", json!({"adr": "rest"}));
    assert_eq!(
        alone["content"][0]["text"],
        "20260301-use-rest: no supersede links"
    );
    let alone = &alone["structuredContent"];
    assert_eq!(alone["nodes"].as_array().unwrap().len(), 1);
    assert_eq!(alone["nodes"][0]["queried"], true);
    assert_eq!(alone["current"], json!(["20260301-use-rest"]));
    assert_eq!(alone["edges"], json!([]));

    // The same errors as get_adr.
    assert_eq!(
        server.error("get_history", json!({"adr": "oracle"})),
        server.error("get_adr", json!({"adr": "oracle"}))
    );
    assert!(server
        .error("get_history", json!({"adr": "use"}))
        .starts_with("ambiguous ADR reference `use`, candidates: "));
    server.stop();
}

#[test]
fn search_adrs_without_a_match_is_an_empty_result() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    let result = server.call("search_adrs", json!({"query": "oracle"}));
    assert_ne!(result["isError"], true, "{result}");
    assert_eq!(result["structuredContent"]["results"], json!([]));
    assert_eq!(result["structuredContent"]["total"], 0);
    assert_eq!(result["content"][0]["text"], "No ADRs match \"oracle\"");
    server.stop();
}

#[test]
fn filters_work_alike_in_search_adrs_and_list_adrs() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    let list = |server: &mut Server, args: Value| {
        ids(&server.ok("list_adrs", args))
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let search = |server: &mut Server, mut args: Value| {
        args["query"] = json!("use");
        let mut found: Vec<String> = search_ids(&server.ok("search_adrs", args))
            .into_iter()
            .map(String::from)
            .collect();
        found.sort_by(|a, b| b.cmp(a)); // newest first, like list_adrs
        found
    };
    let cases = [
        (
            json!({"status": ["accepted"]}),
            vec!["20260601-use-postgres", "20260301-use-rest"],
        ),
        (
            json!({"status": ["accepted", "superseded"]}),
            vec![
                "20260601-use-postgres",
                "20260301-use-rest",
                "20260101-use-mysql",
            ],
        ),
        (
            json!({"status": ["accepted"], "tag": ["db"]}),
            vec!["20260601-use-postgres"],
        ),
        (json!({"decider": ["Bob"]}), vec!["20260301-use-rest"]),
        (
            json!({"from": "2026-03-01", "to": "2026-06-01"}),
            vec!["20260601-use-postgres", "20260301-use-rest"],
        ),
        (json!({"to": "2026-01-01"}), vec!["20260101-use-mysql"]),
        (json!({"status": ["rejected"]}), vec![]),
    ];
    for (filters, expected) in cases {
        assert_eq!(
            list(&mut server, filters.clone()),
            expected,
            "list {filters}"
        );
        assert_eq!(
            search(&mut server, filters.clone()),
            expected,
            "search {filters}"
        );
    }
    let text = server.call("list_adrs", json!({"tag": ["db"]}));
    assert_eq!(text["content"][0]["text"], "1 ADR matches the filters");
    assert_eq!(text["structuredContent"]["total"], 1);
    let text = server.call("list_adrs", json!({"tag": ["nope"]}));
    assert_eq!(text["content"][0]["text"], "No ADRs match the filters");
    assert_eq!(text["structuredContent"]["adrs"], json!([]));
    server.stop();
}

#[test]
fn an_invalid_date_is_a_tool_error() {
    let tmp = project();
    let mut server = Server::start(tmp.path(), &[]);
    assert_eq!(
        server.error("search_adrs", json!({"query": "use", "from": "2026-02-30"})),
        "invalid `from` date `2026-02-30`: expected YYYY-MM-DD, e.g. 2026-12-01"
    );
    assert_eq!(
        server.error("list_adrs", json!({"to": "June"})),
        "invalid `to` date `June`: expected YYYY-MM-DD, e.g. 2026-12-01"
    );
    server.stop();
}

#[test]
fn packages_of_the_demo_filter_and_an_unknown_one_warns() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let mut server = Server::start(&demo, &[]);
    let results = server.ok(
        "search_adrs",
        json!({"query": "events", "package": ["payments"]}),
    );
    let found = search_ids(&results);
    assert!(!found.is_empty(), "{results}");
    assert!(
        found.iter().all(|id| id.starts_with("payments/")),
        "{found:?}"
    );
    assert!(results.get("warning").is_none(), "{results}");
    let list = server.ok("list_adrs", json!({"package": ["payments"], "limit": 1000}));
    assert!(ids(&list).iter().all(|id| id.starts_with("payments/")));
    assert_eq!(list["total"], 4);

    for tool in ["search_adrs", "list_adrs"] {
        let result = server.call(tool, json!({"query": "events", "package": ["paymnts"]}));
        let value = &result["structuredContent"];
        assert_eq!(value["total"], 0, "{result}");
        assert_eq!(
            value["warning"],
            "unknown package `paymnts`; the packages are: ledger, merchant-portal, payments"
        );
        let text = result["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("unknown package `paymnts`"), "{text}");
    }
    server.stop();
}

#[test]
fn search_adrs_on_the_demo_finds_the_postgresql_adr() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let mut server = Server::start(&demo, &[]);
    for query in ["postgres", "postgrs", "postg"] {
        let results = server.ok("search_adrs", json!({"query": query}));
        let first = &results["results"][0];
        assert!(
            first["title"].as_str().unwrap().contains("PostgreSQL"),
            "{query}: {results}"
        );
    }
    let results = server.ok("search_adrs", json!({"query": "event payments"}));
    assert!(results["total"].as_u64().unwrap() > 0);
    for hit in results["results"].as_array().unwrap() {
        let snippet = hit["snippet"].as_str().unwrap();
        assert!(
            !snippet.is_empty() && snippet.chars().count() <= 200,
            "{snippet}"
        );
    }
    let accepted = server.ok(
        "search_adrs",
        json!({"query": "database", "status": ["accepted"], "limit": 100}),
    );
    let statuses: Vec<&str> = accepted["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["status"].as_str().unwrap())
        .collect();
    assert!(!statuses.is_empty() && statuses.iter().all(|s| *s == "accepted"));
    server.stop();
}

#[test]
fn get_history_warns_about_a_cycle() {
    let tmp = project();
    // MySQL and Postgres supersede each other.
    fs::write(
        tmp.path().join("docs/adr/20260101-use-mysql.md"),
        adr(
            "Use MySQL",
            "superseded",
            "2026-01-01",
            "supersedes: [20260601-use-postgres]\n",
        ),
    )
    .unwrap();
    let mut server = Server::start(tmp.path(), &[]);
    let history = server.ok("get_history", json!({"adr": "mysql"}));
    assert_eq!(history["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(history["current"], json!([]));
    let warning = history["warning"].as_str().unwrap();
    assert!(
        warning.contains("cycle among 20260101-use-mysql, 20260601-use-postgres"),
        "{warning}"
    );
    server.stop();
}

/// The ids the `<dt>{label}</dt>` links of an ADR page of the site point to.
fn page_links(out: &Path, id: &str, label: &str) -> Vec<String> {
    let page = out.join("adr").join(id).join("index.html");
    let html = fs::read_to_string(&page).unwrap();
    let Some((_, rest)) = html.split_once(&format!("<dt>{label}</dt>")) else {
        return Vec::new();
    };
    let dd = &rest[..rest.find("</dd>").unwrap()];
    let adr_root = out.join("adr").canonicalize().unwrap();
    let mut ids: Vec<String> = dd
        .split("href=\"")
        .skip(1)
        .map(|s| {
            let href = &s[..s.find('"').unwrap()];
            let target = page.parent().unwrap().join(href).canonicalize().unwrap();
            let rel = target.parent().unwrap().strip_prefix(&adr_root).unwrap();
            rel.to_str().unwrap().replace('\\', "/")
        })
        .collect();
    ids.sort();
    ids
}

#[test]
fn get_history_matches_the_supersede_links_of_the_demo_site() {
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("demo");
    let out = TempDir::new().unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_adrmap"))
        .args(["build", "--out"])
        .arg(out.path())
        .current_dir(&demo)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");

    let mut server = Server::start(&demo, &[]);
    // A package ADR superseded by a project-wide one.
    let history = server.ok(
        "get_history",
        json!({"adr": "payments/20251006-publish-events-with-a-polling-outbox"}),
    );
    let nodes = history["nodes"].as_array().unwrap();
    assert!(nodes.len() >= 2, "{history}");
    assert!(history["edges"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["to"] == "payments/20251006-publish-events-with-a-polling-outbox"));
    for node in nodes {
        let id = node["id"].as_str().unwrap();
        let sorted = |v: &Value| {
            let mut ids: Vec<String> = v
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().to_string())
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(
            sorted(&node["supersedes"]),
            page_links(out.path(), id, "Supersedes"),
            "{id}"
        );
        assert_eq!(
            sorted(&node["superseded_by"]),
            page_links(out.path(), id, "Superseded by"),
            "{id}"
        );
    }
    server.stop();
}

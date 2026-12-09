//! The Claude Code plugin (`plugins/adrmap`) and its marketplace (`.claude-plugin/marketplace.json`):
//! valid manifests, one version everywhere (the crate's), the `.mcp.json` command answering
//! `tools/list`, and the workshop demo in `demo/agent`.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_json(rel: &str) -> Value {
    let text = fs::read_to_string(repo().join(rel)).unwrap_or_else(|err| panic!("{rel}: {err}"));
    serde_json::from_str(&text).unwrap_or_else(|err| panic!("{rel} is not JSON: {err}"))
}

/// The `mcpServers.adrmap` entry of the plugin's `.mcp.json`.
fn mcp_server() -> Value {
    read_json("plugins/adrmap/.mcp.json")["mcpServers"]["adrmap"].clone()
}

#[test]
fn marketplace_lists_the_plugin() {
    let market = read_json(".claude-plugin/marketplace.json");
    assert_eq!(market["name"], "adrmap");
    assert!(market["owner"]["name"].is_string());
    let plugins = market["plugins"].as_array().unwrap();
    assert_eq!(plugins.len(), 1);
    let entry = &plugins[0];
    assert_eq!(entry["name"], "adrmap");
    assert_eq!(entry["source"], "./plugins/adrmap");
    assert!(entry["description"].is_string());
    assert!(repo()
        .join("plugins/adrmap/.claude-plugin/plugin.json")
        .is_file());
}

#[test]
fn plugin_marketplace_and_npx_use_the_crate_version() {
    let plugin = read_json("plugins/adrmap/.claude-plugin/plugin.json");
    assert_eq!(plugin["name"], "adrmap");
    assert_eq!(plugin["license"], "Apache-2.0");
    assert_eq!(plugin["version"], VERSION, "plugin.json");
    let market = read_json(".claude-plugin/marketplace.json");
    assert_eq!(market["plugins"][0]["version"], VERSION, "marketplace.json");
    let server = mcp_server();
    assert_eq!(server["command"], "npx");
    assert_eq!(
        server["args"],
        json!(["-y", format!("adrmap@{VERSION}"), "mcp"]),
        ".mcp.json"
    );
}

#[test]
fn skill_has_a_trigger_and_names_the_tools() {
    let skill = fs::read_to_string(repo().join("plugins/adrmap/skills/adrmap/SKILL.md")).unwrap();
    let front = skill
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(front, _)| front)
        .expect("YAML frontmatter");
    assert!(front.lines().any(|l| l == "name: adrmap"), "{front}");
    let description = front
        .lines()
        .find_map(|l| l.strip_prefix("description: "))
        .expect("description");
    assert!(description.starts_with("Use BEFORE"), "{description}");
    for tool in ["search_adrs", "list_adrs", "get_adr"] {
        assert!(skill.contains(&format!("`{tool}`")), "{tool}");
    }
    for file in ["CLAUDE.md", "AGENTS.md"] {
        assert!(skill.contains(file), "the skill forbids writing {file}");
    }
}

/// Runs the `.mcp.json` command with the binary built here in place of `npx -y adrmap@<version>`,
/// in `dir`, and returns the answers to `initialize`, `tools/list` and `tools/call list_adrs`.
fn ask_plugin_server(dir: &Path) -> Vec<Value> {
    let server = mcp_server();
    let args: Vec<&str> = server["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    // ["-y", "adrmap@X.Y.Z", "mcp", ...]: what follows the package goes to the binary.
    let package = args.iter().position(|a| a.starts_with("adrmap@")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_adrmap"))
        .args(&args[package + 1..])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut lines = stdout.lines();
    let mut send = |message: Value| {
        writeln!(stdin, "{message}").unwrap();
        stdin.flush().unwrap();
    };
    let mut answer = |id: u64| {
        let line = lines.next().unwrap().unwrap();
        let message: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(message["id"], id, "{line}");
        message["result"].clone()
    };
    let mut answers = Vec::new();
    send(
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "plugin-smoke", "version": "1"}}}),
    );
    answers.push(answer(1));
    send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    send(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}));
    answers.push(answer(2));
    send(json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "list_adrs", "arguments": {}}}));
    answers.push(answer(3));
    drop(stdin);
    assert!(child.wait().unwrap().success());
    answers
}

#[test]
fn mcp_json_command_answers_tools_list_in_the_demo() {
    let answers = ask_plugin_server(&repo().join("demo/agent"));
    assert_eq!(answers[0]["serverInfo"]["name"], "adrmap");
    assert_eq!(answers[0]["serverInfo"]["version"], VERSION);
    let tools: Vec<&str> = answers[1]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for tool in ["list_adrs", "get_adr"] {
        assert!(tools.contains(&tool), "{tools:?}");
    }
    let list = &answers[2]["structuredContent"];
    assert_eq!(list["total"], 6, "{list}");
    assert_eq!(list["skipped"], json!([]));
    let no_orm = list["adrs"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["title"] == "Use plain SQL, no ORM")
        .expect("the plain SQL ADR");
    assert_eq!(no_orm["status"], "accepted");
    assert_eq!(no_orm["id"], "20260216-use-plain-sql-no-orm");
}

#[test]
fn agent_demo_has_no_context_files_and_stays_out_of_the_site_demo() {
    for dir in ["", "demo", "demo/agent", "plugins/adrmap"] {
        for file in ["CLAUDE.md", "AGENTS.md"] {
            assert!(!repo().join(dir).join(file).exists(), "{dir}/{file}");
        }
    }
    // The Quaybridge demo (demo/) lists its ADR directories: demo/agent/docs/adr is not a package.
    let answers = ask_plugin_server(&repo().join("demo"));
    let adrs = answers[2]["structuredContent"]["adrs"].as_array().unwrap();
    assert!(!adrs.is_empty());
    assert!(adrs.iter().all(|a| a["package"] != "agent"));
    assert!(adrs
        .iter()
        .all(|a| !a["path"].as_str().unwrap().starts_with("agent/")));
}

fn skill_text() -> String {
    fs::read_to_string(repo().join("plugins/adrmap/skills/adrmap/SKILL.md")).unwrap()
}

#[test]
fn skill_writes_proposed_adrs_with_adrmap_new_and_never_decides() {
    let skill = skill_text();
    for needle in [
        "adrmap new",
        "--status proposed",
        "--no-edit",
        "adrmap check",
        "Shall I record this as a proposed ADR?",
        "adrmap status <id> accepted",
        "adrmap supersede <old id> <new id>",
    ] {
        assert!(skill.contains(needle), "the skill should mention {needle}");
    }
    // The section that forbids deciding for the team.
    let never = skill.split("### Never").nth(1).expect("a Never section");
    for forbidden in ["`adrmap status`", "`adrmap supersede`", "--supersedes"] {
        assert!(never.contains(forbidden), "{forbidden}");
    }
}

/// The skill takes the npx version from `${CLAUDE_SKILL_DIR}/../../.mcp.json`: that path must be
/// the plugin's `.mcp.json`, so the CLI it runs is the release of the MCP server.
#[test]
fn skill_points_at_the_plugin_mcp_json_for_the_npx_version() {
    let rel = "${CLAUDE_SKILL_DIR}/../../.mcp.json";
    assert!(skill_text().contains(rel));
    let skill_dir = repo().join("plugins/adrmap/skills/adrmap");
    let path = skill_dir.join(rel.trim_start_matches("${CLAUDE_SKILL_DIR}/"));
    assert_eq!(
        path.canonicalize().unwrap(),
        repo()
            .join("plugins/adrmap/.mcp.json")
            .canonicalize()
            .unwrap()
    );
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// Runs the command of the skill's example in a copy of the agent demo and returns the printed
/// path and the content of the new ADR.
fn skill_new_in_demo(dir: &Path) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_adrmap"))
        .args([
            "new",
            "Use Redis for the product catalogue cache",
            "--status",
            "proposed",
            "--tags",
            "cache",
            "--no-edit",
        ])
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let printed = String::from_utf8(out.stdout).unwrap().trim().to_string();
    assert_eq!(printed.lines().count(), 1, "one line: {printed}");
    assert!(
        printed.starts_with("docs/adr/")
            && printed.ends_with("-use-redis-for-the-product-catalogue-cache.md"),
        "{printed}"
    );
    let content = fs::read_to_string(dir.join(&printed)).unwrap();
    assert!(content.contains("status: proposed"), "{content}");
    assert!(content.contains("tags: [cache]"), "{content}");
    (printed, content)
}

#[test]
fn the_skill_command_creates_a_proposed_adr_from_the_project_template() {
    let tmp = tempfile::TempDir::new().unwrap();
    let demo = tmp.path().join("agent");
    copy_dir(&repo().join("demo/agent"), &demo);
    let (_, madr) = skill_new_in_demo(&demo);
    assert!(madr.contains("## Considered Options"), "{madr}");

    // `template = "nygard"` in adrmap.toml: the skill fills Nygard sections.
    let nygard = tmp.path().join("nygard");
    copy_dir(&repo().join("demo/agent"), &nygard);
    let config = fs::read_to_string(nygard.join("adrmap.toml")).unwrap();
    fs::write(
        nygard.join("adrmap.toml"),
        config.replace("[adr]\n", "[adr]\ntemplate = \"nygard\"\n"),
    )
    .unwrap();
    let (_, body) = skill_new_in_demo(&nygard);
    for heading in ["## Context", "## Decision", "## Consequences"] {
        assert!(body.contains(heading), "{heading}: {body}");
    }
    assert!(!body.contains("## Considered Options"), "{body}");

    // The other ADRs are untouched, and the project still checks.
    let check = Command::new(env!("CARGO_BIN_EXE_adrmap"))
        .arg("check")
        .current_dir(&demo)
        .output()
        .unwrap();
    assert!(check.status.success(), "{check:?}");
}

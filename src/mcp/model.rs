//! The parameters and the structured results of the MCP tools: `Deserialize`/`Serialize` for the
//! wire, `JsonSchema` for the schemas that `tools/list` shows the agent.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::adr::{Adr, AdrKey};
use crate::repo::{relative, Project};
use crate::validate::{display_path, Diagnostic};

/// The `limit` of a list when the agent gives none.
pub const DEFAULT_LIMIT: usize = 50;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ListAdrsParams {
    /// The most ADRs to return, newest first (default 50).
    #[schemars(range(min = 1))]
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GetAdrParams {
    /// The ADR: its id (`20261201-use-postgres`), its slug (`use-postgres`), a unique part of its
    /// id (`postgres`), or `package/id` in a monorepo (`backend/use-postgres`).
    pub adr: String,
}

/// The metadata of one ADR.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct AdrSummary {
    /// The id to pass to `get_adr`: the file name without `.md`, `package/id` in a package.
    pub id: String,
    pub title: String,
    /// draft | proposed | accepted | rejected | deprecated | superseded
    pub status: String,
    /// The decision date, YYYY-MM-DD.
    pub date: String,
    pub tags: Vec<String>,
    pub deciders: Vec<String>,
    /// The monorepo package of the ADR; null for a project-wide ADR.
    pub package: Option<String>,
    /// The ADR file, relative to the project root.
    pub path: String,
    /// The ids of the ADRs this one replaces.
    pub supersedes: Vec<String>,
    /// The ids of the ADRs that replace this one, newest first.
    pub superseded_by: Vec<String>,
}

/// One ADR with its full text.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct AdrDetail {
    #[serde(flatten)]
    pub summary: AdrSummary,
    /// The Markdown text of the ADR, below its frontmatter.
    pub body: String,
}

/// An ADR file left out because it is invalid.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct Skipped {
    /// The file, relative to the project root.
    pub path: String,
    /// Why it is left out, e.g. "unknown status `foo`, allowed: …".
    pub message: String,
}

/// The result of `list_adrs`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct AdrList {
    /// How many valid ADRs the project has (`adrs` holds at most `limit` of them).
    pub total: usize,
    /// Newest first.
    pub adrs: Vec<AdrSummary>,
    /// The invalid ADR files, left out of `adrs`.
    pub skipped: Vec<Skipped>,
}

/// One ADR of a supersede history.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct HistoryNode {
    #[serde(flatten)]
    pub summary: AdrSummary,
    /// This is the ADR asked for.
    pub queried: bool,
    /// No other ADR supersedes this one: it is in force (unless its status says otherwise).
    pub current: bool,
}

/// A supersede link: `from` supersedes `to`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct SupersedeEdge {
    /// The id of the newer ADR.
    pub from: String,
    /// The id of the ADR it replaces.
    pub to: String,
}

/// The result of `get_history`.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct AdrHistory {
    /// The id of the ADR asked for.
    pub adr: String,
    /// The ids of the ADRs in force: those of `nodes` no other ADR supersedes.
    pub current: Vec<String>,
    /// Every ADR linked to the one asked for through `supersedes`, in both directions and
    /// transitively, in time order: oldest first. One node when it has no supersede links.
    pub nodes: Vec<HistoryNode>,
    /// The supersede links between `nodes`.
    pub edges: Vec<SupersedeEdge>,
    /// Set when the data is inconsistent, e.g. the `supersedes` links form a cycle.
    pub warning: Option<String>,
    /// The invalid ADR files, left out of the history.
    pub skipped: Vec<Skipped>,
}

impl AdrHistory {
    pub fn new(project: &Project, root: &Path, adr: &Adr, skipped: Vec<Skipped>) -> AdrHistory {
        let history = project.history(adr);
        let ids = |keys: &[AdrKey]| keys.iter().map(ToString::to_string).collect::<Vec<_>>();
        AdrHistory {
            adr: adr.key().to_string(),
            current: ids(&history.current),
            nodes: history
                .adrs
                .iter()
                .map(|a| HistoryNode {
                    summary: AdrSummary::new(project, root, a),
                    queried: a.key() == adr.key(),
                    current: history.current.contains(&a.key()),
                })
                .collect(),
            edges: history
                .edges
                .iter()
                .map(|(from, to)| SupersedeEdge {
                    from: from.to_string(),
                    to: to.to_string(),
                })
                .collect(),
            warning: match history.cycle.as_slice() {
                [] => None,
                cycle => Some(format!(
                    "the supersedes links form a cycle among {}; fix their `supersedes` (adrmap check)",
                    ids(cycle).join(", ")
                )),
            },
            skipped,
        }
    }
}

impl AdrSummary {
    pub fn new(project: &Project, root: &Path, adr: &Adr) -> AdrSummary {
        let ids = |keys: Vec<crate::adr::AdrKey>| keys.iter().map(ToString::to_string).collect();
        let exists = |key: &crate::adr::AdrKey| project.adrs.iter().any(|a| a.key() == *key);
        AdrSummary {
            id: adr.key().to_string(),
            title: adr.title.clone(),
            status: adr.status.to_string(),
            date: adr.date.format("%Y-%m-%d").to_string(),
            tags: adr.tags.clone(),
            deciders: adr.deciders.clone(),
            package: adr.package.clone(),
            path: display_path(relative(root, &adr.path)),
            supersedes: ids(adr.supersedes_keys(exists)),
            superseded_by: ids(project
                .superseded_by
                .get(&adr.key())
                .cloned()
                .unwrap_or_default()),
        }
    }
}

impl AdrDetail {
    pub fn new(project: &Project, root: &Path, adr: &Adr) -> AdrDetail {
        AdrDetail {
            summary: AdrSummary::new(project, root, adr),
            body: adr.body.clone(),
        }
    }
}

/// The ADR files the load left out: the errors of files that are not among the loaded ADRs. An
/// error of a loaded ADR (e.g. `supersedes` an unknown ADR) does not leave it out.
pub fn skipped(project: &Project, root: &Path, diagnostics: &[Diagnostic]) -> Vec<Skipped> {
    diagnostics
        .iter()
        .filter(|d| d.is_adr_error())
        .filter(|d| {
            !project
                .adrs
                .iter()
                .any(|adr| relative(root, &adr.path) == d.path)
        })
        .map(|d| Skipped {
            path: display_path(&d.path),
            message: d.message.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn summary() -> AdrSummary {
        AdrSummary {
            id: "backend/20261201-use-postgres".into(),
            title: "Use Postgres".into(),
            status: "accepted".into(),
            date: "2026-12-01".into(),
            tags: vec!["db".into()],
            deciders: vec!["Ann".into()],
            package: Some("backend".into()),
            path: "packages/backend/docs/adr/20261201-use-postgres.md".into(),
            supersedes: vec!["backend/20261101-use-mysql".into()],
            superseded_by: vec![],
        }
    }

    #[test]
    fn list_serializes_with_every_field() {
        let list = AdrList {
            total: 3,
            adrs: vec![summary()],
            skipped: vec![Skipped {
                path: "docs/adr/x.md".into(),
                message: "bad".into(),
            }],
        };
        assert_eq!(
            serde_json::to_value(&list).unwrap(),
            json!({
                "total": 3,
                "adrs": [{
                    "id": "backend/20261201-use-postgres",
                    "title": "Use Postgres",
                    "status": "accepted",
                    "date": "2026-12-01",
                    "tags": ["db"],
                    "deciders": ["Ann"],
                    "package": "backend",
                    "path": "packages/backend/docs/adr/20261201-use-postgres.md",
                    "supersedes": ["backend/20261101-use-mysql"],
                    "superseded_by": [],
                }],
                "skipped": [{"path": "docs/adr/x.md", "message": "bad"}],
            })
        );
    }

    #[test]
    fn detail_is_flat_and_a_global_adr_has_null_package() {
        let mut summary = summary();
        summary.package = None;
        let value = serde_json::to_value(AdrDetail {
            summary,
            body: "# Use Postgres\n".into(),
        })
        .unwrap();
        assert_eq!(value["id"], "backend/20261201-use-postgres");
        assert_eq!(value["body"], "# Use Postgres\n");
        assert_eq!(value["package"], serde_json::Value::Null);
        assert!(value.get("summary").is_none(), "{value}");
    }
}

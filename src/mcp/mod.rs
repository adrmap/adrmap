//! `adrmap mcp`: a read-only MCP server over stdio that gives coding agents the project's ADRs.
//!
//! Every tool call loads the project from disk again ([`AdrServer::load`]), so ADRs written while
//! the server runs show up at the next call. A new tool is one more `#[tool]` method in the
//! `#[tool_router]` block: load with [`AdrServer::call`], answer with a [`Reply`].

pub mod model;

use std::path::PathBuf;

use anyhow::{anyhow, Result};
use rmcp::handler::server::common::schema_for_output;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{tool, tool_handler, tool_router, ServerHandler};
use serde::Serialize;

use crate::config::{find_root, CONFIG_FILE};
use crate::query::search;
use crate::repo::Project;
use crate::site::search::index_docs;
use model::{
    package_warning, AdrDetail, AdrHistory, AdrList, AdrSummary, GetAdrParams, ListAdrsParams,
    SearchAdrsParams, SearchHit, SearchResults, Skipped, DEFAULT_LIMIT, DEFAULT_SEARCH_LIMIT,
};

/// Shown to the agent at `initialize`.
const INSTRUCTIONS: &str = "The Architecture Decision Records (ADRs) of this repository: the \
architectural decisions the team has made, with their status (accepted ones are binding). Check \
them before an architectural decision (a new dependency, data storage, a communication pattern, \
an API style, infrastructure) and follow the accepted ones. search_adrs finds the relevant ones \
(fuzzy, in titles and texts), list_adrs lists them by status, tag, decider, package or date, \
get_adr reads one, get_history shows what superseded what. Read-only.";

/// Where the project is: the `--root` given, or found from the working directory upwards.
#[derive(Debug, Clone)]
pub enum RootSource {
    Given(PathBuf),
    Search(PathBuf),
}

impl RootSource {
    /// The project root, looked up again at every call: `adrmap init` while the server runs works.
    fn resolve(&self) -> Result<PathBuf> {
        match self {
            RootSource::Given(root) if root.join(CONFIG_FILE).is_file() => Ok(root.clone()),
            RootSource::Given(root) => Err(anyhow!(
                "no {CONFIG_FILE} found in {}; run adrmap init",
                root.display()
            )),
            RootSource::Search(start) => find_root(start).ok_or_else(|| {
                anyhow!(
                    "no {CONFIG_FILE} found from {} upwards; run adrmap init",
                    start.display()
                )
            }),
        }
    }
}

/// The project as a tool call sees it.
pub struct Loaded {
    pub root: PathBuf,
    pub project: Project,
    /// The invalid ADR files, left out of `project.adrs`.
    pub skipped: Vec<Skipped>,
}

/// What a tool answers: a structured result plus a one-line text for clients that only read the
/// text content.
pub struct Reply {
    text: String,
    value: serde_json::Value,
}

impl Reply {
    pub fn new(text: impl Into<String>, value: &impl Serialize) -> Result<Reply> {
        Ok(Reply {
            text: text.into(),
            value: serde_json::to_value(value)?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct AdrServer {
    source: RootSource,
}

impl AdrServer {
    pub fn new(source: RootSource) -> AdrServer {
        AdrServer { source }
    }

    /// Loads the project from disk: the shared first step of every tool.
    pub fn load(&self) -> Result<Loaded> {
        let root = self.source.resolve()?;
        let loaded = Project::load(&root)?;
        let skipped = model::skipped(&loaded.project, &root, &loaded.diagnostics);
        Ok(Loaded {
            root,
            project: loaded.project,
            skipped,
        })
    }

    /// Runs a tool on the loaded project. Any error, of the load or of the tool, becomes a tool
    /// error (`isError: true`) with the message, so the agent sees it and the server keeps running.
    fn call(&self, tool: impl FnOnce(&Loaded) -> Result<Reply>) -> CallToolResult {
        match self.load().and_then(|loaded| tool(&loaded)) {
            Ok(Reply { text, value }) => {
                let mut result = CallToolResult::structured(value);
                result.content = vec![ContentBlock::text(text)];
                result
            }
            Err(err) => CallToolResult::error(vec![ContentBlock::text(format!("{err:#}"))]),
        }
    }
}

#[tool_router]
impl AdrServer {
    #[tool(
        description = "List the team's architectural decisions (ADRs) of this repository, newest \
first: id, title, status, date, tags, deciders, package, path and the supersede links. Check them \
before an architectural decision and follow the accepted ones; superseded ADRs are no longer valid. \
Filters: `status`, `tag`, `decider`, `package` (lists: any of the values), `from`/`to` \
(YYYY-MM-DD, inclusive); all given filters must match. `skipped` lists the ADR files left out \
because they are invalid.",
        output_schema = schema_for_output::<AdrList>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn list_adrs(&self, Parameters(params): Parameters<ListAdrsParams>) -> CallToolResult {
        self.call(|loaded| {
            let Loaded {
                root,
                project,
                skipped,
            } = loaded;
            let filters = params.filters.filters()?;
            let limit = params.limit.unwrap_or(DEFAULT_LIMIT);
            let docs = index_docs(&project.adrs);
            let matching: Vec<_> = project
                .adrs
                .iter()
                .zip(&docs)
                .filter(|(_, doc)| filters.matches(doc))
                .map(|(adr, _)| adr)
                .collect();
            let list = AdrList {
                total: matching.len(),
                adrs: matching
                    .iter()
                    .take(limit)
                    .map(|adr| AdrSummary::new(project, root, adr))
                    .collect(),
                skipped: skipped.clone(),
                warning: package_warning(project, &filters),
            };
            let what = match (filters.is_empty(), list.total) {
                (true, n) => adrs(n),
                (false, 0) => "No ADRs match the filters".to_string(),
                (false, 1) => "1 ADR matches the filters".to_string(),
                (false, n) => format!("{n} ADRs match the filters"),
            };
            let shown = if list.adrs.len() < list.total {
                format!(", the newest {} shown", list.adrs.len())
            } else {
                String::new()
            };
            let text = format!(
                "{what}{shown}{}",
                notes(list.skipped.len(), list.warning.as_deref())
            );
            Reply::new(text, &list)
        })
    }

    #[tool(
        description = "Search the team's architectural decisions (ADRs) of this repository: \
before an architectural decision (a new dependency, data storage, a communication pattern, an API \
style, infrastructure), look for the ADRs about it and follow the accepted ones. Fuzzy search in \
titles and texts, like the ADR website: every word of `query` must match, typos and word \
beginnings match too, title matches rank first. The same filters as list_adrs. Each result has \
the ADR's metadata, a `score` and a `snippet`; read the whole ADR with get_adr.",
        output_schema = schema_for_output::<SearchResults>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn search_adrs(
        &self,
        Parameters(params): Parameters<SearchAdrsParams>,
    ) -> CallToolResult {
        self.call(|loaded| {
            let Loaded {
                root,
                project,
                skipped,
            } = loaded;
            let filters = params.filters.filters()?;
            let limit = params.limit.unwrap_or(DEFAULT_SEARCH_LIMIT);
            let docs = index_docs(&project.adrs);
            // Search every ADR, then filter, as the site does: the filters do not change scores.
            let hits: Vec<_> = search::search(&docs, &params.query)
                .into_iter()
                .filter(|hit| filters.matches(&docs[hit.doc]))
                .collect();
            let results = SearchResults {
                total: hits.len(),
                results: hits
                    .iter()
                    .take(limit)
                    .map(|hit| {
                        let doc = &docs[hit.doc];
                        SearchHit {
                            summary: AdrSummary::new(project, root, &project.adrs[hit.doc]),
                            score: (hit.score * 1000.0).round() / 1000.0,
                            snippet: if hit.text_terms.is_empty() {
                                doc.title.clone()
                            } else {
                                search::snippet(&doc.text, &hit.text_terms)
                            },
                        }
                    })
                    .collect(),
                skipped: skipped.clone(),
                warning: package_warning(project, &filters),
            };
            let query = params.query.trim();
            let what = match results.total {
                0 => format!("No ADRs match \"{query}\""),
                1 => format!("1 ADR matches \"{query}\""),
                n => format!("{n} ADRs match \"{query}\""),
            };
            let filtered = if filters.is_empty() {
                ""
            } else {
                " with these filters"
            };
            let shown = if results.results.len() < results.total {
                format!(", the best {} shown", results.results.len())
            } else {
                String::new()
            };
            let text = format!(
                "{what}{filtered}{shown}{}",
                notes(results.skipped.len(), results.warning.as_deref())
            );
            Reply::new(text, &results)
        })
    }

    #[tool(
        description = "Read one of the team's architectural decisions (ADR): its metadata and \
its full Markdown text (`body`) with the context, the decision and its consequences. `adr` is the \
id from list_adrs, the slug (`use-postgres`) or a unique part of the id.",
        output_schema = schema_for_output::<AdrDetail>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_adr(&self, Parameters(params): Parameters<GetAdrParams>) -> CallToolResult {
        self.call(|loaded| {
            let adr = loaded.project.resolve(&params.adr)?;
            let detail = AdrDetail::new(&loaded.project, &loaded.root, adr);
            let text = format!("{}: {} ({})", detail.summary.id, adr.title, adr.status);
            Reply::new(text, &detail)
        })
    }

    #[tool(
        description = "The supersede history of one of the team's architectural decisions (ADR): \
what it replaced and what replaced it, in both directions and transitively, oldest first. \
`current` lists the decisions in force (superseded by nothing): when an ADR is superseded or \
deprecated, follow those instead. `nodes` are the ADRs (`queried` marks the one asked for), `edges` \
the supersede links (`from` supersedes `to`). `adr` takes the same references as get_adr.",
        output_schema = schema_for_output::<AdrHistory>(),
        annotations(read_only_hint = true, open_world_hint = false)
    )]
    async fn get_history(&self, Parameters(params): Parameters<GetAdrParams>) -> CallToolResult {
        self.call(|loaded| {
            let adr = loaded.project.resolve(&params.adr)?;
            let history =
                AdrHistory::new(&loaded.project, &loaded.root, adr, loaded.skipped.clone());
            let text = match history.nodes.len() {
                1 => format!("{}: no supersede links", history.adr),
                n => format!(
                    "{}: {n} ADRs in its supersede history, in force: {}{}",
                    history.adr,
                    match history.current.as_slice() {
                        [] => "none".to_string(),
                        current => current.join(", "),
                    },
                    match &history.warning {
                        Some(warning) => format!(" (warning: {warning})"),
                        None => String::new(),
                    },
                ),
            };
            Reply::new(text, &history)
        })
    }
}

/// "1 ADR", "3 ADRs".
fn adrs(n: usize) -> String {
    if n == 1 {
        "1 ADR".to_string()
    } else {
        format!("{n} ADRs")
    }
}

/// The end of a tool's text: how many ADRs were skipped, and the warning.
fn notes(skipped: usize, warning: Option<&str>) -> String {
    let mut out = match skipped {
        0 => String::new(),
        n => format!(" ({n} skipped)"),
    };
    if let Some(warning) = warning {
        out.push_str(&format!(". Warning: {warning}"));
    }
    out
}

// The router of the `#[tool_router]` block above: its `#[tool]` methods are the tools.
#[tool_handler]
impl ServerHandler for AdrServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("adrmap", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }
}

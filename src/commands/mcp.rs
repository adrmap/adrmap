//! `adrmap mcp`: the read-only MCP server on stdin/stdout (see [`crate::mcp`]).

use std::path::PathBuf;

use anyhow::{Context, Result};
use rmcp::transport::stdio;
use rmcp::ServiceExt;

use crate::mcp::{AdrServer, RootSource};

/// Serves until the client closes stdin. stdout carries only MCP messages; everything else goes
/// to stderr.
pub fn run(root: Option<PathBuf>) -> Result<()> {
    let source = match root {
        Some(root) => RootSource::Given(root),
        None => RootSource::Search(
            std::env::current_dir().context("cannot read the working directory")?,
        ),
    };
    let server = AdrServer::new(source);
    match server.load() {
        Ok(loaded) => eprintln!(
            "adrmap mcp: serving {} on stdio ({})",
            loaded.root.display(),
            super::adr_count(&loaded.project)
        ),
        // Not fatal: the tools answer with the error until the project is fixed.
        Err(err) => eprintln!("adrmap mcp: warning: {err:#}"),
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("cannot start the async runtime")?;
    runtime.block_on(async {
        let service = server
            .serve(stdio())
            .await
            .context("MCP initialization failed")?;
        service.waiting().await.context("MCP server failed")?;
        Ok(())
    })
}

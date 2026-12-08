mod adr;
mod commands;
mod config;
mod editor;
mod frontmatter;
mod markdown;
mod mcp;
mod migrate;
mod prompt;
mod query;
mod repo;
mod site;
mod slug;
mod templates;
mod validate;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// `adrmap --version`: the crate version and the git commit it was built from.
const VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("ADRMAP_GIT_HASH"),
    ")"
);

/// Create, manage and publish Architecture Decision Records.
#[derive(Debug, Parser)]
#[command(name = "adrmap", version = VERSION, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Set up adrmap in the current directory: adrmap.toml, docs/adr/ and a first ADR
    Init {
        /// Template of new ADRs, saved in adrmap.toml: madr | nygard | path of a template file
        #[arg(long, value_name = "NAME|PATH")]
        template: Option<String>,
    },
    /// Build the static website from the ADRs
    Build {
        /// Output directory [default: build.out_dir from adrmap.toml, .adrmap/out]
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
    },
    /// Check the ADRs and adrmap.toml like build does, without writing the site
    Check,
    /// Serve the website locally and reload it when the ADRs change
    Preview {
        /// Port to listen on (0 picks a free one)
        #[arg(long, default_value_t = 4004)]
        port: u16,
        /// Open the preview in the default browser
        #[arg(long)]
        open: bool,
    },
    /// Create a new ADR and print its path
    New(commands::new::NewArgs),
    /// List the ADR templates: the built-in ones and the project's own
    Templates,
    /// Set the status of an ADR (draft | proposed | accepted | rejected | deprecated | superseded)
    Status {
        /// The ADR: its id, e.g. 20261201-use-postgres, or a unique part of it, e.g. use-postgres
        adr: String,
        /// The new status
        status: adr::Status,
    },
    /// Record that NEW supersedes OLD: OLD goes into the supersedes list of NEW and becomes superseded
    Supersede {
        /// The older ADR (id or unique part of it)
        old: String,
        /// The newer ADR (id or unique part of it)
        new: String,
    },
    /// Convert a log4brains or adr-tools project in place: frontmatter in the ADRs, adrmap.toml
    Migrate {
        /// Only print what would change; write nothing
        #[arg(long)]
        dry_run: bool,
        /// Migrate even if adrmap.toml already exists (it is overwritten)
        #[arg(long)]
        force: bool,
        /// The tool to migrate from [default: the one found: .log4brains.yml, .adr-dir or doc/adr]
        #[arg(long, value_enum)]
        from: Option<commands::migrate::MigrateFrom>,
    },
    /// Serve the ADRs to coding agents: a read-only MCP server on stdio (see docs/ai-agents.md)
    Mcp {
        /// The project root [default: the nearest directory with adrmap.toml, from the working
        /// directory upwards]
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = Path::new(".");
    let result = match cli.command {
        Command::Init { template } => commands::init::run(root, template),
        Command::Build { out } => commands::build::run(root, out),
        Command::Check => commands::check::run(root),
        Command::Preview { port, open } => commands::preview::run(root, port, open),
        Command::New(args) => commands::new::run(root, args),
        Command::Templates => commands::templates::run(root),
        Command::Status { adr, status } => commands::status::run(root, &adr, status),
        Command::Supersede { old, new } => commands::supersede::run(root, &old, &new),
        Command::Migrate {
            dry_run,
            force,
            from,
        } => commands::migrate::run(root, dry_run, force, from),
        Command::Mcp { root } => commands::mcp::run(root),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

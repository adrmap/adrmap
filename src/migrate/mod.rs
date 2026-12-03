//! `adrmap migrate`: what to change in a log4brains project, computed without touching the disk
//! (except for the link checks of validation). The command prints or applies the [`Plan`].

pub mod log4brains;

use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use crate::adr::{split_frontmatter, Adr, AdrKey, Status};
use crate::config::{Config, PackageConfig};
use crate::frontmatter;
use crate::validate::{validate, Diagnostic};
use log4brains::{parse_deciders, parse_l4b_adr, parse_status, parse_tags, L4bConfig, L4bStatus};

/// Files of a log4brains ADR folder that are not ADRs (lowercase).
const NOT_ADRS: [&str; 3] = ["index.md", "template.md", "readme.md"];

#[derive(Debug)]
pub struct Plan {
    pub config: Config,
    pub files: Vec<FilePlan>,
    /// Validation of the migrated ADRs, as they will be after the migration.
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub struct FilePlan {
    pub path: PathBuf,
    /// The package of the ADR folder, `None` for a global one.
    pub package: Option<String>,
    pub outcome: Outcome,
    pub warnings: Vec<String>,
}

#[derive(Debug)]
pub enum Outcome {
    /// The ADR as it will be, and the new file content.
    Migrated { adr: Box<Adr>, content: String },
    /// Left unchanged, to be fixed by hand.
    Skipped(String),
    /// Not an ADR (index.md, template.md): left unchanged.
    Ignored(String),
}

impl Plan {
    pub fn migrated(&self) -> impl Iterator<Item = (&FilePlan, &str)> {
        self.files.iter().filter_map(|f| match &f.outcome {
            Outcome::Migrated { content, .. } => Some((f, content.as_str())),
            _ => None,
        })
    }
}

/// The plan for a log4brains project: `files` are every `*.md` of its ADR folders as
/// (path, content, package of the folder).
pub fn plan(l4b: &L4bConfig, files: Vec<(PathBuf, String, Option<String>)>) -> Plan {
    let mut config = Config::new(&l4b.name);
    let global: Vec<String> = l4b
        .adr_dirs
        .iter()
        .filter(|d| l4b.package_of(d).is_none())
        .cloned()
        .collect();
    // Packages without a global folder need no `dirs`: `[[adr.packages]]` alone turns discovery off.
    config.adr.dirs = (!global.is_empty() || l4b.packages.is_empty()).then_some(global);
    config.adr.packages = l4b
        .packages
        .iter()
        .map(|(name, dir)| PackageConfig {
            name: name.clone(),
            dir: dir.clone(),
        })
        .collect();

    let mut plans = Vec::new();
    // (index in plans, id of the superseding ADR)
    let mut superseded_by: Vec<(usize, String)> = Vec::new();
    for (path, src, package) in files {
        let mut warnings = Vec::new();
        let outcome = match convert(&path, &src, &mut warnings) {
            Ok((adr, target)) => {
                if let Some(target) = target {
                    superseded_by.push((plans.len(), target));
                }
                let content = adr.to_markdown();
                Outcome::Migrated {
                    adr: Box::new(adr),
                    content,
                }
            }
            Err(outcome) => outcome,
        };
        plans.push(FilePlan {
            path,
            package,
            outcome,
            warnings,
        });
    }

    for (old, target) in superseded_by {
        let old_id = file_id(&plans[old].path);
        let old_key = AdrKey {
            package: plans[old].package.clone(),
            stem: old_id.clone(),
        };
        // The target in the same package first.
        let new = plans
            .iter()
            .position(|f| file_id(&f.path) == target && f.package == old_key.package)
            .or_else(|| plans.iter().position(|f| file_id(&f.path) == target));
        let reference = new.map(|i| old_key.reference_from(plans[i].package.as_deref()));
        let problem = match new.map(|i| (i, &mut plans[i].outcome)) {
            Some((_, Outcome::Migrated { content, .. })) => {
                let reference = reference.as_deref().unwrap_or(&old_id);
                match frontmatter::add_supersedes(content, reference) {
                    Ok(updated) => {
                        *content = updated;
                        None
                    }
                    Err(err) => Some(format!("{err:#}")),
                }
            }
            Some(_) => Some(format!("{target} is not migrated")),
            None => Some(format!("{target} not found")),
        };
        if let Some(problem) = problem {
            plans[old].warnings.push(format!(
                "superseded by {target}, but {problem}: add `{old_id}` to its `supersedes` by hand"
            ));
        }
    }

    // Read the new contents back, so the plan shows exactly what will be written.
    let mut diagnostics = Vec::new();
    let mut adrs = Vec::new();
    for file in &mut plans {
        if let Outcome::Migrated { adr, content } = &mut file.outcome {
            match Adr::parse(&file.path, content) {
                Ok(mut parsed) => {
                    parsed.package = file.package.clone();
                    **adr = parsed.clone();
                    adrs.push(parsed);
                }
                Err(errors) => diagnostics.extend(errors),
            }
        }
    }
    diagnostics.extend(validate(&adrs));
    Plan {
        config,
        files: plans,
        diagnostics,
    }
}

/// One log4brains ADR as an [`Adr`], plus the id of the ADR that supersedes it.
fn convert(
    path: &Path,
    src: &str,
    warnings: &mut Vec<String>,
) -> Result<(Adr, Option<String>), Outcome> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if NOT_ADRS.contains(&name.as_str()) {
        return Err(Outcome::Ignored(format!("{name} is not an ADR")));
    }
    if split_frontmatter(src).is_some() {
        return Err(Outcome::Skipped(
            "already has a YAML frontmatter (migrated before?)".into(),
        ));
    }
    let l4b = parse_l4b_adr(src);
    let id = file_id(path);

    let mut problems = Vec::new();
    let title = match l4b.title.as_deref() {
        Some(t) if !t.is_empty() => Some(t.to_string()),
        _ => {
            problems.push("no `# Title` heading at the top".to_string());
            None
        }
    };

    let mut target = None;
    let status = match l4b.get("status").map(parse_status) {
        None => {
            warnings.push("no `Status`, set to draft".into());
            Some(Status::Draft)
        }
        Some(L4bStatus::SupersededBy(t)) => {
            if t.is_none() {
                warnings.push("`superseded by` without a target ADR".into());
            }
            target = t;
            Some(Status::Superseded)
        }
        Some(L4bStatus::Plain(s)) => match s.parse::<Status>() {
            Ok(status) => Some(status),
            Err(_) => {
                problems.push(format!(
                    "unknown status `{s}` (allowed: {})",
                    Status::ALL.map(Status::as_str).join(", ")
                ));
                None
            }
        },
    };

    let file_date = id
        .get(..8)
        .filter(|d| {
            id.len() > 8 && id.as_bytes()[8] == b'-' && d.bytes().all(|b| b.is_ascii_digit())
        })
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y%m%d").ok());
    let date = match l4b.get("date").filter(|d| !d.is_empty()) {
        Some(d) => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
            Ok(date) => Some(date),
            Err(_) => match file_date {
                Some(date) => {
                    warnings.push(format!(
                        "invalid date `{d}`, using the date of the file name: {date}"
                    ));
                    Some(date)
                }
                None => {
                    problems.push(format!(
                        "invalid date `{d}` (expected YYYY-MM-DD), and the file name has no YYYYMMDD- prefix"
                    ));
                    None
                }
            },
        },
        None => match file_date {
            Some(date) => {
                warnings.push(format!(
                    "no `Date`, using the date of the file name: {date}"
                ));
                Some(date)
            }
            None => {
                problems.push("no `Date`, and the file name has no YYYYMMDD- prefix".into());
                None
            }
        },
    };

    let (Some(title), Some(status), Some(date)) = (title, status, date) else {
        return Err(Outcome::Skipped(problems.join("; ")));
    };
    let adr = Adr {
        id,
        package: None,
        path: path.to_path_buf(),
        title,
        status,
        date,
        tags: l4b.get("tags").map(parse_tags).unwrap_or_default(),
        deciders: l4b.get("deciders").map(parse_deciders).unwrap_or_default(),
        supersedes: Vec::new(),
        body: l4b.body_rest,
    };
    Ok((adr, target))
}

fn file_id(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l4b() -> L4bConfig {
        L4bConfig {
            name: "Demo".into(),
            adr_dirs: vec!["docs/adr".into()],
            packages: Vec::new(),
        }
    }

    fn file(name: &str, src: &str) -> (PathBuf, String, Option<String>) {
        (
            PathBuf::from(format!("docs/adr/{name}")),
            src.to_string(),
            None,
        )
    }

    fn outcome<'a>(plan: &'a Plan, name: &str) -> &'a FilePlan {
        plan.files.iter().find(|f| f.path.ends_with(name)).unwrap()
    }

    #[test]
    fn migrates_metadata_into_frontmatter() {
        let plan = plan(
            &l4b(),
            vec![file(
                "20200101-a.md",
                "# Use A\n\n- Status: accepted\n- Deciders: [Alice](https://x), Bob\n- Date: 2020-01-02\n- Tags: db, sql\n\n## Context\n\nText.\n",
            )],
        );
        assert_eq!(plan.config.project.name, "Demo");
        let (_, content) = plan.migrated().next().unwrap();
        assert_eq!(
            content,
            "---\ntitle: Use A\nstatus: accepted\ndate: 2020-01-02\ntags: [db, sql]\ndeciders: [Alice, Bob]\nsupersedes: []\n---\n\n## Context\n\nText.\n"
        );
        assert!(plan.diagnostics.is_empty(), "{:?}", plan.diagnostics);
    }

    #[test]
    fn superseded_by_links_both_adrs() {
        let plan = plan(
            &l4b(),
            vec![
                file(
                    "20200101-a.md",
                    "# A\n\n- Status: superseded by [20200105-b](20200105-b.md)\n- Date: 2020-01-01\n",
                ),
                file("20200105-b.md", "# B\n\n- Status: accepted\n- Date: 2020-01-05\n"),
            ],
        );
        let adr = |name| match &outcome(&plan, name).outcome {
            Outcome::Migrated { adr, .. } => adr.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!(adr("20200101-a.md").status, Status::Superseded);
        assert_eq!(adr("20200105-b.md").supersedes, ["20200101-a"]);
        assert!(plan.diagnostics.is_empty(), "{:?}", plan.diagnostics);
    }

    #[test]
    fn superseded_by_a_skipped_adr_is_a_warning() {
        let plan = plan(
            &l4b(),
            vec![
                file(
                    "20200101-a.md",
                    "# A\n\n- Status: superseded by [B](20200105-b.md)\n",
                ),
                file("20200105-b.md", "# B\n\n- Status: in progress\n"),
            ],
        );
        let a = outcome(&plan, "20200101-a.md");
        assert!(matches!(a.outcome, Outcome::Migrated { .. }));
        assert!(
            a.warnings
                .iter()
                .any(|w| w.contains("20200105-b is not migrated")),
            "{:?}",
            a.warnings
        );
    }

    #[test]
    fn missing_date_comes_from_the_file_name() {
        let plan = plan(
            &l4b(),
            vec![
                file("20200301-c.md", "# C\n\n- Status: proposed\n"),
                file("use-d.md", "# D\n\n- Status: proposed\n"),
            ],
        );
        let c = outcome(&plan, "20200301-c.md");
        match &c.outcome {
            Outcome::Migrated { adr, .. } => {
                assert_eq!(adr.date, NaiveDate::from_ymd_opt(2020, 3, 1).unwrap())
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            c.warnings,
            ["no `Date`, using the date of the file name: 2020-03-01"]
        );
        match &outcome(&plan, "use-d.md").outcome {
            Outcome::Skipped(reason) => assert!(reason.contains("no `Date`"), "{reason}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn unknown_status_is_skipped() {
        let plan = plan(
            &l4b(),
            vec![file(
                "20200101-a.md",
                "# A\n\n- Status: in progress\n- Date: 2020-01-01\n",
            )],
        );
        match &plan.files[0].outcome {
            Outcome::Skipped(reason) => {
                assert!(
                    reason.starts_with("unknown status `in progress`"),
                    "{reason}"
                )
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn index_template_and_migrated_files_are_left_alone() {
        let plan = plan(
            &l4b(),
            vec![
                file("index.md", "# Index\n"),
                file("template.md", "# Title\n\n- Status: draft\n"),
                file("20200101-a.md", "---\ntitle: A\n---\n"),
            ],
        );
        assert!(matches!(plan.files[0].outcome, Outcome::Ignored(_)));
        assert!(matches!(plan.files[1].outcome, Outcome::Ignored(_)));
        assert!(matches!(plan.files[2].outcome, Outcome::Skipped(_)));
    }
}

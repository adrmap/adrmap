//! `adrmap migrate`: what to change in a log4brains or an adr-tools project, computed without
//! touching the disk (except for the link checks of validation). The command prints or applies
//! the [`Plan`].

pub mod adr_tools;
pub mod log4brains;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use crate::adr::{split_frontmatter, Adr, AdrKey, Status};
use crate::config::{Config, PackageConfig};
use crate::frontmatter;
use crate::slug::candidates;
use crate::validate::{validate, Diagnostic};
use adr_tools::{parse_adr_tools_adr, rewrite_links, split_number, Relation};
use log4brains::{parse_deciders, parse_l4b_adr, parse_status, parse_tags, L4bConfig, L4bStatus};

/// Files of a log4brains ADR folder that are not ADRs (lowercase).
const NOT_ADRS: [&str; 3] = ["index.md", "template.md", "readme.md"];

#[derive(Debug)]
pub struct Plan {
    pub config: Config,
    pub files: Vec<FilePlan>,
    /// The renamed ADRs: old file stem → new file stem.
    pub renames: BTreeMap<String, String>,
    /// Validation of the migrated ADRs, as they will be after the migration.
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug)]
pub struct FilePlan {
    pub path: PathBuf,
    /// The new path of a renamed ADR: the old file is removed.
    pub new_path: Option<PathBuf>,
    /// The package of the ADR folder, `None` for a global one.
    pub package: Option<String>,
    pub outcome: Outcome,
    pub warnings: Vec<String>,
    /// How many links of the body were rewritten to the new names of renamed ADRs.
    pub links_rewritten: usize,
}

/// The date of an adr-tools ADR without a (valid) `Date:` line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackDate {
    /// The date the file was first committed.
    GitHistory(NaiveDate),
    /// Not committed, or no git: the day of the migration.
    Today(NaiveDate),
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

impl FilePlan {
    /// The path of the file after the migration.
    pub fn target(&self) -> &Path {
        self.new_path.as_deref().unwrap_or(&self.path)
    }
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
            new_path: None,
            package,
            outcome,
            warnings,
            links_rewritten: 0,
        });
    }
    finish(config, plans, superseded_by, BTreeMap::new())
}

/// The plan for an adr-tools project named `name` whose ADRs are in `dir`: `files` are every
/// `*.md` of that folder as (path, content). The ADRs are renamed from `NNNN-slug.md` to
/// `YYYYMMDD-slug.md`, and the links between them are rewritten to the new names.
/// `fallback_date` dates an ADR without a valid `Date:` line.
pub fn plan_adr_tools(
    name: &str,
    dir: &str,
    files: Vec<(PathBuf, String)>,
    fallback_date: &dyn Fn(&Path) -> FallbackDate,
) -> Plan {
    let mut config = Config::new(name);
    config.adr.dirs = Some(vec![dir.to_string()]);

    let mut plans = Vec::new();
    // (index in plans, the ADR links of its `## Status`)
    let mut links: Vec<(usize, Vec<(Relation, String)>)> = Vec::new();
    for (path, src) in files {
        let mut warnings = Vec::new();
        let outcome = match convert_adr_tools(&path, &src, fallback_date, &mut warnings) {
            Ok((adr, adr_links)) => {
                links.push((plans.len(), adr_links));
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
            new_path: None,
            package: None,
            outcome,
            warnings,
            links_rewritten: 0,
        });
    }

    // New names: `YYYYMMDD-slug`, with `-2`, `-3` on a clash. No new name may be the name of
    // another file of the folder, old or new.
    let mut taken: HashSet<String> = plans.iter().map(|f| file_id(&f.path)).collect();
    let mut renames = BTreeMap::new();
    for file in &mut plans {
        let Outcome::Migrated { adr, .. } = &mut file.outcome else {
            continue;
        };
        let old = file_id(&file.path);
        let slug = split_number(&old).map_or(old.as_str(), |(_, slug)| slug);
        let base = format!("{}-{slug}", adr.date.format("%Y%m%d"));
        if base == old {
            continue;
        }
        let Some(new) = candidates(&base).find(|c| !taken.contains(c)) else {
            continue;
        };
        taken.insert(new.clone());
        let new_path = file.path.with_file_name(format!("{new}.md"));
        adr.id = new.clone();
        adr.path = new_path.clone();
        file.new_path = Some(new_path);
        renames.insert(old, new);
    }

    // Links between ADRs in the bodies (the `Amends [..](..)` lines too) follow the new names.
    for file in &mut plans {
        if let Outcome::Migrated { adr, content } = &mut file.outcome {
            let (body, count) = rewrite_links(&adr.body, &renames);
            if count > 0 {
                adr.body = body;
                *content = adr.to_markdown();
                file.links_rewritten = count;
            }
        }
    }

    let mut superseded_by: Vec<(usize, String)> = Vec::new();
    for (i, adr_links) in links {
        for (relation, target) in adr_links {
            match relation {
                Relation::SupersededBy => superseded_by.push((i, target)),
                Relation::Supersedes => {
                    match plans.iter().position(|f| file_id(&f.path) == target) {
                        Some(old) => superseded_by.push((old, file_id(&plans[i].path))),
                        None => plans[i].warnings.push(format!(
                            "supersedes {target}, but {target} not found: add it to `supersedes` by hand"
                        )),
                    }
                }
            }
        }
    }
    finish(config, plans, superseded_by, renames)
}

/// The common end of a plan: every superseded ADR goes into the `supersedes` list of the ADR
/// that supersedes it (`superseded_by`: index of the old ADR in `plans`, old file stem of the new
/// one) and becomes `superseded`; then the migrated ADRs are validated.
fn finish(
    config: Config,
    mut plans: Vec<FilePlan>,
    superseded_by: Vec<(usize, String)>,
    renames: BTreeMap<String, String>,
) -> Plan {
    for (old, target) in superseded_by {
        if let Outcome::Migrated { adr, content } = &mut plans[old].outcome {
            if adr.status != Status::Superseded {
                match frontmatter::set_status(content, Status::Superseded) {
                    Ok(updated) => *content = updated,
                    Err(err) => plans[old].warnings.push(format!("{err:#}")),
                }
            }
        }
        let old_id = file_id(plans[old].target());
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
        let target = file.target().to_path_buf();
        if let Outcome::Migrated { adr, content } = &mut file.outcome {
            match Adr::parse(&target, content) {
                Ok(mut parsed) => {
                    parsed.package = file.package.clone();
                    **adr = parsed.clone();
                    adrs.push(parsed);
                }
                Err(errors) => diagnostics.extend(errors),
            }
        }
    }
    // The renamed ADRs are not on disk yet: links to them are not missing.
    let targets: HashSet<PathBuf> = plans.iter().map(|f| f.target().to_path_buf()).collect();
    diagnostics.extend(
        validate(&adrs)
            .into_iter()
            .filter(|d| !links_to_a_target(d, &targets)),
    );
    Plan {
        config,
        files: plans,
        renames,
        diagnostics,
    }
}

/// One adr-tools ADR as an [`Adr`] (still with its old id and path), plus the `Supersedes` /
/// `Superseded by` links of its `## Status` section.
fn convert_adr_tools(
    path: &Path,
    src: &str,
    fallback_date: &dyn Fn(&Path) -> FallbackDate,
    warnings: &mut Vec<String>,
) -> Result<(Adr, Vec<(Relation, String)>), Outcome> {
    let id = file_id(path);
    if split_number(&id).is_none() {
        return Err(Outcome::Ignored(
            "not a numbered adr-tools ADR (NNNN-title.md)".into(),
        ));
    }
    if split_frontmatter(src).is_some() {
        return Err(Outcome::Skipped(
            "already has a YAML frontmatter (migrated before?)".into(),
        ));
    }
    let parsed = parse_adr_tools_adr(src);

    let Some(title) = parsed.title.clone().filter(|t| !t.is_empty()) else {
        return Err(Outcome::Skipped(
            "no `# N. Title` heading at the top".into(),
        ));
    };
    let date = match (parsed.date(), parsed.date.as_deref()) {
        (Some(date), _) => date,
        (None, written) => {
            let problem = match written {
                None => "no `Date:` line".to_string(),
                Some(d) => format!("invalid date `{d}`"),
            };
            let (date, source) = match fallback_date(path) {
                FallbackDate::GitHistory(date) => (date, "date taken from git history"),
                FallbackDate::Today(date) => (date, "date missing, using today"),
            };
            warnings.push(format!("{problem}: {source} ({date})"));
            date
        }
    };

    let superseded = parsed
        .links
        .iter()
        .any(|(r, _)| *r == Relation::SupersededBy);
    let status = match parsed.status_text() {
        _ if superseded => Status::Superseded,
        None => {
            warnings.push("no status in `## Status`, set to draft".into());
            Status::Draft
        }
        Some(text) => adr_tools::parse_status(text).unwrap_or_else(|| {
            warnings.push(format!("unknown status `{text}`, set to draft"));
            Status::Draft
        }),
    };

    let adr = Adr {
        id,
        package: None,
        path: path.to_path_buf(),
        title,
        status,
        date,
        tags: Vec::new(),
        deciders: Vec::new(),
        supersedes: Vec::new(),
        body: parsed.body_rest,
    };
    Ok((adr, parsed.links))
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

/// A "link target not found" warning about a link to one of `targets`.
fn links_to_a_target(diagnostic: &Diagnostic, targets: &HashSet<PathBuf>) -> bool {
    let Some(url) = diagnostic.message.strip_prefix("link target not found: ") else {
        return false;
    };
    let path = url.split(['#', '?']).next().unwrap_or_default();
    let dir = diagnostic.path.parent().unwrap_or(Path::new(""));
    targets.contains(&dir.join(path))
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

    /// Without a `Date:` line: committed on 2016-01-09, or not at all (`0009-*`).
    fn plan_at(name: &str, dir: &str, files: Vec<(PathBuf, String)>) -> Plan {
        plan_adr_tools(name, dir, files, &|path| {
            if path.ends_with("0009-z.md") {
                FallbackDate::Today(NaiveDate::from_ymd_opt(2026, 12, 6).unwrap())
            } else {
                FallbackDate::GitHistory(NaiveDate::from_ymd_opt(2016, 1, 9).unwrap())
            }
        })
    }

    fn at(name: &str, src: &str) -> (PathBuf, String) {
        (PathBuf::from(format!("doc/adr/{name}")), src.to_string())
    }

    fn adr_at(n: u32, title: &str, date: &str, status: &str) -> String {
        format!("# {n}. {title}\n\nDate: {date}\n\n## Status\n\n{status}\n\n## Context\n\nWhy {title}.\n")
    }

    fn migrated<'a>(plan: &'a Plan, name: &str) -> &'a Adr {
        match &outcome(plan, name).outcome {
            Outcome::Migrated { adr, .. } => adr,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn adr_tools_adrs_are_renamed_by_date() {
        let plan = plan_at(
            "demo",
            "doc/adr",
            vec![at(
                "0001-use-a.md",
                &adr_at(1, "Use A", "2016-02-12", "Accepted"),
            )],
        );
        assert_eq!(plan.config.adr.dirs, Some(vec!["doc/adr".to_string()]));
        let file = &plan.files[0];
        assert_eq!(
            file.new_path.as_deref(),
            Some(Path::new("doc/adr/20160212-use-a.md"))
        );
        assert_eq!(plan.renames["0001-use-a"], "20160212-use-a");
        let (_, content) = plan.migrated().next().unwrap();
        assert_eq!(
            content,
            "---\ntitle: Use A\nstatus: accepted\ndate: 2016-02-12\ntags: []\ndeciders: []\nsupersedes: []\n---\n\n## Context\n\nWhy Use A.\n"
        );
        assert_eq!(migrated(&plan, "0001-use-a.md").id, "20160212-use-a");
        assert!(plan.diagnostics.is_empty(), "{:?}", plan.diagnostics);
    }

    #[test]
    fn adr_tools_name_clashes_get_a_number() {
        let plan = plan_at(
            "demo",
            "doc/adr",
            vec![
                at(
                    "0001-use-a.md",
                    &adr_at(1, "Use A", "2016-02-12", "Accepted"),
                ),
                at(
                    "0002-use-a.md",
                    &adr_at(2, "Use A", "2016-02-12", "Rejected"),
                ),
                // A file that is not migrated keeps its name, and nothing may take it.
                at("20160301-use-b.md", "---\ntitle: B\n---\n"),
                at(
                    "0003-use-b.md",
                    &adr_at(3, "Use B", "2016-03-01", "Accepted"),
                ),
            ],
        );
        let new = |name: &str| outcome(&plan, name).new_path.clone().unwrap();
        assert_eq!(new("0001-use-a.md"), Path::new("doc/adr/20160212-use-a.md"));
        assert_eq!(
            new("0002-use-a.md"),
            Path::new("doc/adr/20160212-use-a-2.md")
        );
        assert_eq!(
            new("0003-use-b.md"),
            Path::new("doc/adr/20160301-use-b-2.md")
        );
        assert!(outcome(&plan, "20160301-use-b.md").new_path.is_none());
    }

    #[test]
    fn adr_tools_supersede_links_use_the_new_ids() {
        let plan = plan_at(
            "demo",
            "doc/adr",
            vec![
                at(
                    "0001-a.md",
                    &adr_at(1, "A", "2016-01-01", "Superseded by [3. C](0003-c.md)"),
                ),
                at("0002-b.md", &adr_at(2, "B", "2016-01-02", "Accepted")),
                at(
                    "0003-c.md",
                    &adr_at(
                        3,
                        "C",
                        "2016-01-03",
                        "Accepted\n\nSupersedes [1. A](0001-a.md)",
                    ),
                ),
                // Only the new ADR says so: the old one still becomes superseded.
                at(
                    "0004-d.md",
                    &adr_at(
                        4,
                        "D",
                        "2016-01-04",
                        "Accepted\n\nSupersedes [2. B](0002-b.md)\n\nSupersedes [9. X](0009-x.md)",
                    ),
                ),
            ],
        );
        assert_eq!(migrated(&plan, "0001-a.md").status, Status::Superseded);
        assert_eq!(migrated(&plan, "0003-c.md").supersedes, ["20160101-a"]);
        assert_eq!(migrated(&plan, "0002-b.md").status, Status::Superseded);
        assert_eq!(migrated(&plan, "0004-d.md").supersedes, ["20160102-b"]);
        assert_eq!(
            outcome(&plan, "0004-d.md").warnings,
            ["supersedes 0009-x, but 0009-x not found: add it to `supersedes` by hand"]
        );
        assert!(plan.diagnostics.is_empty(), "{:?}", plan.diagnostics);
    }

    #[test]
    fn adr_tools_statuses() {
        let plan = plan_at(
            "demo",
            "doc/adr",
            vec![
                at("0001-a.md", &adr_at(1, "A", "2016-01-01", "Proposed")),
                at("0002-b.md", &adr_at(2, "B", "2016-01-02", "In discussion")),
                at(
                    "0003-c.md",
                    "# 3. C\n\nDate: 2016-01-03\n\n## Context\n\nX\n",
                ),
            ],
        );
        assert_eq!(migrated(&plan, "0001-a.md").status, Status::Proposed);
        assert_eq!(migrated(&plan, "0002-b.md").status, Status::Draft);
        assert_eq!(
            outcome(&plan, "0002-b.md").warnings,
            ["unknown status `In discussion`, set to draft"]
        );
        assert_eq!(migrated(&plan, "0003-c.md").status, Status::Draft);
        assert_eq!(
            outcome(&plan, "0003-c.md").warnings,
            ["no status in `## Status`, set to draft"]
        );
    }

    #[test]
    fn adr_tools_without_a_date_take_it_from_git_or_today() {
        let plan = plan_at(
            "demo",
            "doc/adr",
            vec![
                at("0001-a.md", "# 1. A\n\n## Status\n\nAccepted\n"),
                at("0002-b.md", &adr_at(2, "B", "12/02/2016", "Accepted")),
                at("0009-z.md", "# 9. Z\n\n## Status\n\nAccepted\n"),
                at("README.md", "# ADRs\n"),
                at("0003-c.md", "## Status\n\nAccepted\n"),
            ],
        );
        assert_eq!(
            outcome(&plan, "0001-a.md").warnings,
            ["no `Date:` line: date taken from git history (2016-01-09)"]
        );
        assert_eq!(
            outcome(&plan, "0001-a.md").new_path.as_deref(),
            Some(Path::new("doc/adr/20160109-a.md"))
        );
        assert_eq!(
            outcome(&plan, "0002-b.md").warnings,
            ["invalid date `12/02/2016`: date taken from git history (2016-01-09)"]
        );
        assert_eq!(
            outcome(&plan, "0009-z.md").warnings,
            ["no `Date:` line: date missing, using today (2026-12-06)"]
        );
        assert_eq!(
            migrated(&plan, "0009-z.md").date,
            NaiveDate::from_ymd_opt(2026, 12, 6).unwrap()
        );
        assert!(matches!(
            outcome(&plan, "README.md").outcome,
            Outcome::Ignored(_)
        ));
        match &outcome(&plan, "0003-c.md").outcome {
            Outcome::Skipped(reason) => assert_eq!(reason, "no `# N. Title` heading at the top"),
            other => panic!("{other:?}"),
        }
        assert_eq!(plan.renames.len(), 3);
    }

    #[test]
    fn adr_tools_links_follow_the_new_names() {
        let plan = plan_at(
            "demo",
            "doc/adr",
            vec![
                at(
                    "0001-a.md",
                    "# 1. A\n\nDate: 2016-01-01\n\n## Status\n\nAccepted\n\nAmended by [2. B](0002-b.md)\n\n## Context\n\nX\n",
                ),
                at(
                    "0002-b.md",
                    "# 2. B\n\nDate: 2016-01-02\n\n## Status\n\nAccepted\n\nAmends [1. A](0001-a.md)\n\n## Context\n\nsee [ADR 1](./0001-a.md#context) and [the web](https://x.org/0001-a.md)\n",
                ),
            ],
        );
        let (_, a) = plan.migrated().next().unwrap();
        assert!(
            a.ends_with("---\n\nAmended by [2. B](20160102-b.md)\n\n## Context\n\nX\n"),
            "{a}"
        );
        let b = plan.migrated().nth(1).unwrap();
        assert!(
            b.1.ends_with("---\n\nAmends [1. A](20160101-a.md)\n\n## Context\n\nsee [ADR 1](./20160101-a.md#context) and [the web](https://x.org/0001-a.md)\n"),
            "{}",
            b.1
        );
        assert_eq!(b.0.links_rewritten, 2);
        assert_eq!(outcome(&plan, "0001-a.md").links_rewritten, 1);
        assert!(migrated(&plan, "0002-b.md").supersedes.is_empty());
    }
}

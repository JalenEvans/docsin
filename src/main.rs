mod atomic;
mod baseline;
mod changed;
mod check;
mod config;
mod diff;
mod discover;
mod doctor;
mod format;
mod frontmatter;
mod init;
mod lang;
mod lock;
mod markdown;
mod paths;
mod report;
mod slug;
mod status;
mod structure;
mod templates;
mod types;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Parser, Subcommand, ValueEnum};

use check::{Checker, Finding};
use format::{DocumentPath, Formatter};
use templates::Templates;
use types::TypeMap;

/// No findings.
const EXIT_CLEAN: u8 = 0;
/// Checks ran and reported findings.
const EXIT_FINDINGS: u8 = 1;
/// Usage, configuration, or tool error.
const EXIT_ERROR: u8 = 2;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check documentation files
    Check {
        #[command(flatten)]
        inputs: Inputs,

        /// Report every finding, ignoring docsin.baseline.json
        #[arg(long)]
        no_baseline: bool,

        /// Only check docs affected by changes since the merge base of REF
        /// and HEAD
        ///
        /// A doc is checked when it changed (committed, staged, unstaged or
        /// untracked) or links to a file that changed, including deleted and
        /// renamed files. Needs a git repository; in a shallow clone, fetch
        /// enough history for the merge base.
        #[arg(long, value_name = "REF")]
        changed: Option<String>,

        /// Output format
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
    /// Record the current findings in docsin.baseline.json so `check`
    /// suppresses them
    ///
    /// Runs the same checks as `check` and writes every finding (without its
    /// line and column) to docsin.baseline.json at the repository root, or the
    /// current directory outside a repository. The whole file is replaced with
    /// the findings from the selected paths only; entries for other paths are
    /// dropped. Each baseline entry then suppresses one matching finding in
    /// `check`.
    Baseline {
        #[command(flatten)]
        inputs: Inputs,

        /// Write nothing; print the change to docsin.baseline.json as a diff
        #[arg(long)]
        dry_run: bool,
    },
    /// Record the code that docs reference in docsin.lock
    ///
    /// Fingerprints every resolvable code reference (such as
    /// `[x](Svc.cs#Svc.Submit)`) in the selected docs and writes them to
    /// docsin.lock at the repository root, or the current directory outside a
    /// repository. Entries for the selected docs are replaced; entries for
    /// other docs are kept. Once docsin.lock exists, `check` reports
    /// references whose code changed since they were accepted, and references
    /// that were never accepted.
    Accept {
        #[command(flatten)]
        inputs: Inputs,

        /// Write nothing; print the change to docsin.lock as a diff
        #[arg(long)]
        dry_run: bool,
    },
    /// Format Markdown files in place
    ///
    /// Applies rumdl's fixable rules to the same files `check` would check.
    /// Only `.rumdl.toml` at the repository root (or the current directory
    /// outside a repository) is read for rumdl settings; without it rumdl's
    /// defaults apply. Front matter is kept as written.
    Fmt {
        #[command(flatten)]
        inputs: Inputs,

        /// Write nothing; list the files that would change and exit 1 if any
        #[arg(long)]
        check: bool,
    },
    /// Create a doc from the template for a type
    ///
    /// Writes the template for TYPE (built-in, or from .docsin/templates at
    /// the repository root) to PATH, with template markers removed and
    /// `{{name}}` placeholders filled in from --set. Parent directories are
    /// created; an existing file is never replaced.
    New {
        /// Doc type: a built-in (tutorial, how-to, reference, explanation,
        /// readme, adr, architecture, contributing) or a project template type
        #[arg(value_name = "TYPE")]
        doc_type: String,

        /// File to create
        path: PathBuf,

        /// Fill in a placeholder (repeatable); unset ones stay as `{{name}}`
        #[arg(long, value_name = "KEY=VALUE", value_parser = key_value)]
        set: Vec<(String, String)>,

        /// Write nothing; print the new file as a diff
        #[arg(long)]
        dry_run: bool,
    },
    /// Write a starter docsin.toml and report what docsin finds
    ///
    /// Writes docsin.toml at the repository root (or the current directory
    /// outside a repository) with every setting at its default and
    /// explained, then reports the Markdown files found, the files typed by
    /// convention, the number of findings, and what to do next. An existing
    /// docsin.toml is never replaced.
    Init {
        /// Write nothing; print the report as it would be
        #[arg(long)]
        dry_run: bool,
    },
    /// Summarize the docs: files, types, findings, baseline and code references
    ///
    /// Runs the same checks as `check` (including staleness and the baseline)
    /// and reports counts instead of findings. Read-only; exits 0 unless a
    /// tool error occurs.
    Status {
        #[command(flatten)]
        inputs: Inputs,

        /// Output format
        #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
        format: StatusFormat,
    },
    /// Diagnose the docsin setup: git, repository, history, config,
    /// templates, baseline, lock and rumdl
    ///
    /// Each check reports ok, warn or error with a hint. Read-only; exits 1
    /// if any check reports an error, otherwise 0.
    Doctor {
        /// Output format
        #[arg(long, value_enum, default_value_t = StatusFormat::Human)]
        format: StatusFormat,
    },
}

/// Output format for `status` and `doctor`.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum StatusFormat {
    /// Human-readable lines
    Human,
    /// JSON
    Json,
}

/// What to check; shared by `check` and `baseline`.
#[derive(Args)]
struct Inputs {
    /// Files or directories to check [default: the current directory,
    /// unless it is itself ignored]
    paths: Vec<PathBuf>,

    /// Skip paths below the current directory that match a
    /// .gitignore-syntax pattern relative to it (repeatable; see also
    /// `exclude` in docsin.toml)
    ///
    /// Patterns use .gitignore syntax, are matched relative to the current
    /// directory, and only apply below it: `check ../other --exclude
    /// drafts/` excludes nothing under ../other. An excluded directory
    /// skips everything inside it. Explicitly passed files and directories
    /// are always checked; the contents of a passed directory still follow
    /// excludes.
    ///
    /// A `docsin.toml` at the repository root (or the current directory
    /// outside a repository) can also list patterns, matched relative to
    /// that file, as `exclude = ["pattern", ...]`; both lists apply.
    #[arg(long, value_name = "PATTERN")]
    exclude: Vec<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    /// `path:line:col: rule message` lines
    Human,
    /// A JSON array of findings
    Json,
    /// GitHub Actions `::error` workflow commands
    Github,
    /// Azure Pipelines `##vso[task.logissue]` logging commands
    Azure,
    /// A SARIF 2.1.0 log
    Sarif,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            // `--help` and `--version` arrive here too; they print to stdout.
            let code = if err.use_stderr() {
                EXIT_ERROR
            } else {
                EXIT_CLEAN
            };
            return match err.print() {
                Ok(()) => ExitCode::from(code),
                Err(_) => ExitCode::from(EXIT_ERROR),
            };
        }
    };

    match run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(EXIT_ERROR)
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<u8> {
    match cli.command {
        Command::Check {
            inputs,
            no_baseline,
            changed,
            format,
        } => {
            let Run {
                boundary,
                mut findings,
                ..
            } = find(&inputs, true, changed.as_deref())?;
            if !no_baseline {
                findings = baseline::suppress(&boundary, findings)?;
            }

            let out = match format {
                Format::Human => report::human(&findings),
                Format::Json => report::json(&findings),
                Format::Github => report::github(&findings),
                Format::Azure => report::azure(&findings),
                Format::Sarif => report::sarif(&findings),
            };
            let mut stdout = std::io::stdout().lock();
            stdout
                .write_all(out.as_bytes())
                .and_then(|()| stdout.flush())
                .context("cannot write output")?;

            Ok(if findings.is_empty() {
                EXIT_CLEAN
            } else {
                EXIT_FINDINGS
            })
        }
        Command::Baseline { inputs, dry_run } => {
            let run = find(&inputs, true, None)?;
            let text = baseline::render(&run.findings)?;
            if dry_run {
                let path = run.boundary.join(baseline::FILE_NAME);
                print(&diff::against_file(&current_dir()?, &path, &text)?)?;
            } else {
                baseline::write(&run.boundary, &text)?;
            }
            Ok(EXIT_CLEAN)
        }
        Command::Accept { inputs, dry_run } => {
            let (boundary, text) = accept(&inputs)?;
            if dry_run {
                let path = boundary.join(lock::FILE_NAME);
                print(&diff::against_file(&current_dir()?, &path, &text)?)?;
            } else {
                lock::write(&boundary, &text)?;
            }
            Ok(EXIT_CLEAN)
        }
        Command::Fmt { inputs, check } => format_files(&inputs, check),
        Command::Status { inputs, format } => {
            print(&status::run(&inputs, format == StatusFormat::Json)?)?;
            Ok(EXIT_CLEAN)
        }
        Command::Doctor { format } => {
            let checks = doctor::run(&current_dir()?);
            print(&match format {
                StatusFormat::Human => doctor::human(&checks),
                StatusFormat::Json => doctor::json(&checks),
            })?;
            Ok(if doctor::failed(&checks) {
                EXIT_FINDINGS
            } else {
                EXIT_CLEAN
            })
        }
        Command::Init { dry_run } => {
            print(&init::run(dry_run)?)?;
            Ok(EXIT_CLEAN)
        }
        Command::New {
            doc_type,
            path,
            set,
            dry_run,
        } => {
            new_doc(&doc_type, &path, set, dry_run)?;
            Ok(EXIT_CLEAN)
        }
    }
}

/// Writes `text` to stdout.
fn print(text: &str) -> anyhow::Result<()> {
    let mut stdout = std::io::stdout().lock();
    stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
        .context("cannot write output")
}

/// The outcome of checking the selected docs.
struct Run {
    boundary: PathBuf,
    /// Fully ordered by printed path, line, column, rule and message.
    findings: Vec<Finding>,
    /// The checked docs, relative to the boundary.
    docs: HashSet<String>,
    /// Every resolved code reference in the checked docs.
    references: Vec<lock::Entry>,
    /// The typed checked docs: boundary-relative path, type and its source.
    typed: Vec<(String, String, types::Source)>,
}

/// Discovers and checks the files `inputs` select. With `staleness`, code
/// references are also checked against docsin.lock if it exists. With
/// `changed`, only docs affected by changes since that git ref's merge base
/// are checked.
fn find(inputs: &Inputs, staleness: bool, changed: Option<&str>) -> anyhow::Result<Run> {
    let cwd = current_dir()?;
    let boundary = discover::boundary(&cwd);
    let templates = Templates::load(&boundary)?;
    // Validated against the templates, so a type without one fails the run.
    let config = config::load(&boundary)?;
    let types = TypeMap::new(&config, &templates)?;
    let lock = if staleness {
        lock::load(&boundary)?
    } else {
        None
    };
    let mut files =
        discover::markdown_files(&cwd, &boundary, &config, &inputs.paths, &inputs.exclude)?;
    let doc_path = |path: &Path| paths::display(&paths::normalize(&boundary, &cwd.join(path)));
    let mut checker = Checker::new(cwd.clone(), boundary.clone(), templates, types, lock);
    let changed = match changed {
        Some(reference) => Some(changed::files(&boundary, reference)?),
        None => None,
    };
    // A change to docsin's configuration can affect any doc: check them all.
    // A changed lock selects the docs whose entries changed, unless the old
    // lock cannot be read.
    let selection = match changed.filter(|changes| !changed::affects_every_doc(changes)) {
        Some(changes) => changed::lock_docs(&boundary, &changes)?.map(|docs| (changes, docs)),
        None => None,
    };
    if let Some((changes, lock_docs)) = selection {
        let changed = &changes.files;
        let mut affected = BTreeMap::new();
        for (shown, path) in files {
            let doc = doc_path(&path);
            let selected = changed.contains(&doc)
                || lock_docs.contains(&doc)
                || checker
                    .link_targets(&path)?
                    .iter()
                    .any(|target| changed.contains(target));
            if selected {
                affected.insert(shown, path);
            }
        }
        files = affected;
    }
    let docs = files.values().map(|path| doc_path(path)).collect();
    let mut findings = Vec::new();
    for (shown, path) in &files {
        findings.extend(checker.check_file(shown, path)?);
    }
    findings.sort_by(|a, b| {
        (
            a.path.as_bytes(),
            a.line,
            a.column,
            a.rule,
            a.message.as_bytes(),
        )
            .cmp(&(
                b.path.as_bytes(),
                b.line,
                b.column,
                b.rule,
                b.message.as_bytes(),
            ))
    });
    let (references, typed) = checker.into_results();
    Ok(Run {
        boundary,
        findings,
        docs,
        references,
        typed,
    })
}

/// The new content of docsin.lock, and the boundary it belongs in: the
/// selected docs' entries are replaced by their current resolvable code
/// references; other docs' entries are kept. With no PATHS, entries for docs
/// that no longer exist are dropped too. Writes nothing.
fn accept(inputs: &Inputs) -> anyhow::Result<(PathBuf, String)> {
    let run = find(inputs, false, None)?;
    let existing = lock::load(&run.boundary)?.unwrap_or_default();
    let prune_missing = inputs.paths.is_empty();
    let mut entries: Vec<lock::Entry> = existing
        .into_iter()
        .filter(|entry| !run.docs.contains(&entry.doc))
        .filter(|entry| !prune_missing || run.boundary.join(&entry.doc).is_file())
        .collect();
    entries.extend(run.references);
    Ok((run.boundary, lock::render(entries)?))
}

/// Formats the files `inputs` select. Every file is read and formatted before
/// any is written, so a tool error writes nothing. With `check`, lists the
/// files that would change (sorted, relative to the working directory) instead
/// of writing them.
fn format_files(inputs: &Inputs, check: bool) -> anyhow::Result<u8> {
    let cwd = current_dir()?;
    let boundary = discover::boundary(&cwd);
    let mut formatter = Formatter::load(&boundary)?;
    let config = config::load(&boundary)?;
    let files = discover::markdown_files(&cwd, &boundary, &config, &inputs.paths, &inputs.exclude)?;
    let mut changed = Vec::new();
    for (shown, path) in &files {
        let absolute = paths::lexical(&cwd.join(path));
        // rumdl matches per-file globs such as `docs/*.md` against this, so
        // it uses `/` separators on every platform.
        let relative = PathBuf::from(paths::display(&paths::normalize(&boundary, &absolute)));
        let path = paths::fs_path(path);
        let bytes = fs::read(path).with_context(|| format!("cannot read `{shown}`"))?;
        let source =
            String::from_utf8(bytes).with_context(|| format!("`{shown}` is not valid UTF-8"))?;
        let document = DocumentPath {
            relative: &relative,
            absolute: &absolute,
        };
        let formatted = formatter
            .format(&source, &document)
            .with_context(|| format!("cannot format `{shown}`"))?;
        if formatted != source {
            changed.push((shown, path, formatted));
        }
    }

    if check {
        let list: String = changed
            .iter()
            .map(|(shown, _, _)| format!("{shown}\n"))
            .collect();
        let mut stdout = std::io::stdout().lock();
        stdout
            .write_all(list.as_bytes())
            .and_then(|()| stdout.flush())
            .context("cannot write output")?;
        return Ok(if changed.is_empty() {
            EXIT_CLEAN
        } else {
            EXIT_FINDINGS
        });
    }
    for (shown, path, formatted) in changed {
        atomic::write(path, formatted.as_bytes())
            .with_context(|| format!("cannot write `{shown}`"))?;
    }
    Ok(EXIT_CLEAN)
}

/// The working directory, canonical so absolute inputs (also canonicalized)
/// compare equal, and without a Windows verbatim (`\\?\`) prefix.
fn current_dir() -> anyhow::Result<PathBuf> {
    std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .map(paths::simplify)
        .context("cannot read the working directory")
}

/// Writes a new doc at `path` from the template for `doc_type`, refusing to
/// replace an existing file. With `dry_run`, prints the new file as a diff
/// and writes nothing (no directories either).
fn new_doc(
    doc_type: &str,
    path: &Path,
    set: Vec<(String, String)>,
    dry_run: bool,
) -> anyhow::Result<()> {
    let cwd = current_dir()?;
    let boundary = discover::boundary(&cwd);
    let templates = Templates::load(&boundary)?;
    let template = templates
        .get(doc_type)
        .ok_or_else(|| anyhow!("no template for type `{doc_type}`"))?;
    let content = template.render(&set.into_iter().collect());
    let exists = || {
        anyhow!(
            "`{}` already exists; docsin new never replaces files",
            path.display()
        )
    };
    if dry_run {
        if fs::symlink_metadata(path).is_ok() {
            return Err(exists());
        }
        return print(&diff::against_file(&cwd, path, &content)?);
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create `{}`", parent.display()))?;
    }
    atomic::create_new(path, content.as_bytes()).map_err(|err| match err.kind() {
        std::io::ErrorKind::AlreadyExists => exists(),
        _ => anyhow::Error::new(err).context(format!("cannot create `{}`", path.display())),
    })
}

/// Parses a `--set` value of the form `key=value`.
fn key_value(arg: &str) -> Result<(String, String), String> {
    let (key, value) = arg
        .split_once('=')
        .ok_or_else(|| format!("expected KEY=VALUE, got `{arg}`"))?;
    if key.is_empty() {
        return Err(format!("expected KEY=VALUE, got `{arg}`"));
    }
    Ok((key.to_owned(), value.to_owned()))
}

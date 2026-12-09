mod baseline;
mod check;
mod config;
mod discover;
mod frontmatter;
mod markdown;
mod paths;
mod report;
mod slug;
mod structure;
mod templates;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, anyhow};
use clap::{Args, Parser, Subcommand, ValueEnum};

use check::{Checker, Finding};
use templates::Templates;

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
    },
    /// Create a doc from the template for a type
    ///
    /// Writes the template for TYPE (built-in, or from .docsin/templates at
    /// the repository root) to PATH, with template markers removed and
    /// `{{name}}` placeholders filled in from --set. Parent directories are
    /// created; an existing file is never replaced.
    New {
        /// Doc type, such as how-to, tutorial, reference, explanation, readme
        /// or adr
        #[arg(value_name = "TYPE")]
        doc_type: String,

        /// File to create
        path: PathBuf,

        /// Fill in a placeholder (repeatable); unset ones stay as `{{name}}`
        #[arg(long, value_name = "KEY=VALUE", value_parser = key_value)]
        set: Vec<(String, String)>,
    },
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
            format,
        } => {
            let (boundary, mut findings) = find(&inputs)?;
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
        Command::Baseline { inputs } => {
            let (boundary, findings) = find(&inputs)?;
            baseline::write(&boundary, &findings)?;
            Ok(EXIT_CLEAN)
        }
        Command::New {
            doc_type,
            path,
            set,
        } => {
            new_doc(&doc_type, &path, set)?;
            Ok(EXIT_CLEAN)
        }
    }
}

/// Discovers and checks the files `inputs` select. Returns the boundary and
/// the findings, fully ordered by printed path, line, column, rule and
/// message.
fn find(inputs: &Inputs) -> anyhow::Result<(PathBuf, Vec<Finding>)> {
    let cwd = current_dir()?;
    let boundary = discover::boundary(&cwd);
    let templates = Templates::load(&boundary)?;
    let files = discover::markdown_files(&cwd, &boundary, &inputs.paths, &inputs.exclude)?;
    let mut checker = Checker::new(cwd, boundary.clone(), templates);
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
    Ok((boundary, findings))
}

/// The working directory, canonical so absolute inputs (also canonicalized)
/// compare equal.
fn current_dir() -> anyhow::Result<PathBuf> {
    std::env::current_dir()
        .and_then(std::fs::canonicalize)
        .context("cannot read the working directory")
}

/// Writes a new doc at `path` from the template for `doc_type`, refusing to
/// replace an existing file.
fn new_doc(doc_type: &str, path: &Path, set: Vec<(String, String)>) -> anyhow::Result<()> {
    let boundary = discover::boundary(&current_dir()?);
    let templates = Templates::load(&boundary)?;
    let template = templates
        .get(doc_type)
        .ok_or_else(|| anyhow!("no template for type `{doc_type}`"))?;
    let content = template.render(&set.into_iter().collect());
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .with_context(|| format!("cannot create `{}`", parent.display()))?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("cannot create `{}`", path.display()))?;
    let written = file.write_all(content.as_bytes());
    drop(file);
    if written.is_err() {
        // Do not leave a partial doc behind.
        let _ = fs::remove_file(path);
    }
    written.with_context(|| format!("cannot write `{}`", path.display()))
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

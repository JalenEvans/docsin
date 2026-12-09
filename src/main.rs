mod check;
mod config;
mod discover;
mod markdown;
mod paths;
mod report;
mod slug;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand, ValueEnum};

use check::Checker;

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

        /// Output format
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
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
            paths,
            exclude,
            format,
        } => {
            // Canonical so absolute inputs (also canonicalized) compare equal.
            let cwd = std::env::current_dir()
                .and_then(std::fs::canonicalize)
                .context("cannot read the working directory")?;
            let files = discover::markdown_files(&cwd, &paths, &exclude)?;
            let mut checker = Checker::new(cwd);
            let mut findings = Vec::new();
            for (shown, path) in &files {
                findings.extend(checker.check_file(shown, path)?);
            }
            findings.sort_by(|a, b| {
                (a.path.as_bytes(), a.line, a.column).cmp(&(b.path.as_bytes(), b.line, b.column))
            });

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
    }
}

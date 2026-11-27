mod git;
mod graph;
mod lang;
mod render_cli;
mod render_html;
mod render_svg;
mod render_tui;
mod slop;

use clap::Parser;
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

#[derive(Parser, Debug)]
#[command(
    name = "vibelens",
    version,
    about = "Polyglot Blast-Radius, PR Triage & Anti-Slop analyzer for AI-generated diffs"
)]
struct Cli {
    /// Git diff range (e.g. main..HEAD, HEAD~1..HEAD). Auto-detects working tree or branch diff if omitted.
    #[arg(value_name = "RANGE")]
    range: Option<String>,

    /// Repository path (defaults to current directory)
    #[arg(short, long, default_value = ".")]
    path: PathBuf,

    /// Inspect staged changes only (--cached)
    #[arg(long)]
    staged: bool,

    /// Exclude untracked files from working-tree scan
    #[arg(long)]
    no_untracked: bool,

    /// Launch interactive monochrome TUI
    #[arg(long)]
    tui: bool,

    /// Write self-contained Glassmorphism HTML blast-radius dashboard
    #[arg(long, value_name = "FILE")]
    html: Option<PathBuf>,

    /// Generate and immediately open HTML dashboard in default browser
    #[arg(long)]
    open: bool,

    /// Write monochrome glassmorphism SVG summary card (for README / PRs)
    #[arg(long, value_name = "FILE")]
    svg: Option<PathBuf>,

    /// Print GitHub PR Markdown summary
    #[arg(long)]
    md: bool,

    /// Print machine-readable JSON output
    #[arg(long)]
    json: bool,

    /// Exit with code 2 if slop_score exceeds threshold (for CI gates)
    #[arg(long, value_name = "SCORE")]
    fail_above: Option<u8>,
}

#[derive(Serialize)]
struct JsonReport<'a> {
    branch: &'a str,
    scope: &'a str,
    blast: &'a graph::BlastAnalysis,
    slop: &'a slop::SlopReport,
}

fn main() {
    let cli = Cli::parse();

    let root = match git::find_repo_root(&cli.path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("vibelens error: {e}");
            std::process::exit(1);
        }
    };

    let ctx = match git::collect_diff(&root, cli.range.as_deref(), cli.staged, !cli.no_untracked) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("vibelens error: {e}");
            std::process::exit(1);
        }
    };

    let blast = graph::analyze_blast_radius(&ctx.root, &ctx.files);
    let slop_report = slop::analyze_slop(&ctx.files);

    if let Some(svg_path) = &cli.svg {
        let svg_content = render_svg::render_svg_card(&ctx, &blast, &slop_report);
        if let Err(e) = std::fs::write(svg_path, svg_content) {
            eprintln!("Failed to write SVG {}: {e}", svg_path.display());
            std::process::exit(1);
        }
        eprintln!("Wrote SVG card -> {}", svg_path.display());
    }

    let html_target = cli.html.clone().or_else(|| {
        if cli.open {
            Some(std::env::temp_dir().join("vibelens-report.html"))
        } else {
            None
        }
    });

    if let Some(html_path) = &html_target {
        let html_content = render_html::render_html_report(&ctx, &blast, &slop_report);
        if let Err(e) = std::fs::write(html_path, html_content) {
            eprintln!("Failed to write HTML {}: {e}", html_path.display());
            std::process::exit(1);
        }
        eprintln!("Wrote HTML dashboard -> {}", html_path.display());
        if cli.open {
            open_in_browser(html_path);
        }
    }

    if cli.tui {
        if let Err(e) = render_tui::run_tui(&ctx, &blast, &slop_report) {
            eprintln!("TUI error: {e}");
            std::process::exit(1);
        }
    } else if cli.json {
        let payload = JsonReport {
            branch: &ctx.branch,
            scope: &ctx.target_label,
            blast: &blast,
            slop: &slop_report,
        };
        println!("{}", serde_json::to_string_pretty(&payload).unwrap_or_default());
    } else if cli.md {
        println!("{}", render_cli::render_markdown_report(&ctx, &blast, &slop_report));
    } else {
        render_cli::print_cli_report(&ctx, &blast, &slop_report);
    }

    if let Some(threshold) = cli.fail_above
        && slop_report.slop_score > threshold
    {
        std::process::exit(2);
    }
}

fn open_in_browser(path: &PathBuf) {
    let target = path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", &target]).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&target).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(&target).spawn();
    }
}

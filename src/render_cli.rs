use crate::git::GitContext;
use crate::graph::BlastAnalysis;
use crate::slop::{Severity, SlopReport};
use owo_colors::OwoColorize;

pub fn print_cli_report(ctx: &GitContext, blast: &BlastAnalysis, slop: &SlopReport) {
    println!();
    println!(
        "  {} {}{}  {}  {} {}  {} {}",
        "●".truecolor(255, 255, 255),
        "vibe".truecolor(255, 255, 255).bold(),
        ".lens".truecolor(142, 142, 142),
        "·".truecolor(90, 90, 90),
        "branch:".truecolor(142, 142, 142),
        ctx.branch.truecolor(228, 228, 228).bold(),
        "scope:".truecolor(142, 142, 142),
        ctx.target_label.truecolor(228, 228, 228),
    );
    println!(
        "  {}",
        "──────────────────────────────────────────────────────────────────────────────"
            .truecolor(45, 45, 45)
    );

    // Summary KPI strip
    let blast_bar = render_bar(blast.overall_blast_score, 12);
    let slop_bar = render_bar(slop.slop_score, 12);
    println!(
        "  {} {:>3}% {}   {} {:>3}% {}   {} {}   {} {}",
        "BLAST".truecolor(142, 142, 142),
        blast.overall_blast_score.truecolor(255, 255, 255).bold(),
        colorize_score_bar(&blast_bar, blast.overall_blast_score),
        "SLOP".truecolor(142, 142, 142),
        slop.slop_score.truecolor(255, 255, 255).bold(),
        colorize_score_bar(&slop_bar, slop.slop_score),
        "VERDICT".truecolor(142, 142, 142),
        colorize_verdict(&slop.verdict),
        "SCANNED".truecolor(142, 142, 142),
        format!("{} files / {} syms", blast.scanned_files, blast.total_symbols).truecolor(180, 180, 180),
    );
    println!(
        "  {} {} changed syms  {} {} impacted files  {} {} entrypoints  {} {} tests",
        "·".truecolor(90, 90, 90),
        blast.changed_symbols_count.truecolor(255, 255, 255).bold(),
        "·".truecolor(90, 90, 90),
        blast.impacted_files_count.truecolor(255, 255, 255).bold(),
        "·".truecolor(90, 90, 90),
        blast.impacted_entrypoints_count.truecolor(255, 255, 255).bold(),
        "·".truecolor(90, 90, 90),
        blast.impacted_tests_count.truecolor(255, 255, 255).bold(),
    );
    println!();

    // Review Priority Table
    println!("  {}", "REVIEW ORDER (HIGHEST BLAST RADIUS FIRST)".truecolor(142, 142, 142).bold());
    if blast.file_impacts.is_empty() {
        println!("  {}", "No changed files detected in this scope.".truecolor(110, 110, 110));
    } else {
        for (i, fi) in blast.file_impacts.iter().take(15).enumerate() {
            let badge = score_badge(fi.blast_score);
            let crit_tag = if fi.is_critical_path {
                " [CRIT-PATH]".truecolor(251, 113, 133).to_string()
            } else if fi.is_test {
                " [TEST]".truecolor(110, 231, 183).to_string()
            } else {
                String::new()
            };
            let syms_preview = if fi.changed_symbols.is_empty() {
                String::from("file-level")
            } else {
                fi.changed_symbols.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
            };
            println!(
                "  {:>2}. {} {:<38} {:>5}/{:<5} -> {} callers ({}){}",
                (i + 1).truecolor(90, 90, 90),
                badge,
                truncate(&fi.path, 38).truecolor(244, 244, 245),
                format!("+{}", fi.additions).truecolor(110, 231, 183),
                format!("-{}", fi.deletions).truecolor(251, 113, 133),
                fi.impacted_callers.len().truecolor(255, 255, 255).bold(),
                truncate(&syms_preview, 28).truecolor(142, 142, 142),
                crit_tag
            );
            if !fi.impacted_callers.is_empty() {
                let preview: Vec<String> = fi
                    .impacted_callers
                    .iter()
                    .take(4)
                    .map(|c| format!("{}@d{}", c.symbol_name, c.depth))
                    .collect();
                println!(
                    "       {} {}",
                    "↳ impacts:".truecolor(90, 90, 90),
                    preview.join(" · ").truecolor(161, 161, 170)
                );
            }
        }
        if blast.file_impacts.len() > 15 {
            println!(
                "  {}",
                format!("  ... and {} more files", blast.file_impacts.len() - 15).truecolor(90, 90, 90)
            );
        }
    }

    println!();
    println!("  {}", "ANTI-SLOP & SECURITY AUDIT".truecolor(142, 142, 142).bold());
    if slop.findings.is_empty() {
        println!(
            "  {} {}",
            "✓".truecolor(110, 231, 183),
            "No AI slop, swallowed errors, or leaked secret patterns detected.".truecolor(228, 228, 228)
        );
    } else {
        for f in slop.findings.iter().take(12) {
            let sev = match f.severity {
                Severity::Critical => format!("[{}]", f.severity.label()).truecolor(251, 113, 133).bold().to_string(),
                Severity::High => format!("[{}]", f.severity.label()).truecolor(251, 146, 60).bold().to_string(),
                Severity::Medium => format!("[{}]", f.severity.label()).truecolor(251, 191, 36).to_string(),
            };
            println!(
                "  {} {} {}:{} — {}",
                sev,
                f.rule.truecolor(228, 228, 228).bold(),
                f.file.truecolor(161, 161, 170),
                f.line.truecolor(110, 110, 110),
                f.message.truecolor(212, 212, 216)
            );
        }
        if slop.findings.len() > 12 {
            println!(
                "  {}",
                format!("  ... and {} more findings (use --json or --html)", slop.findings.len() - 12)
                    .truecolor(90, 90, 90)
            );
        }
    }
    println!();
}

pub fn render_markdown_report(ctx: &GitContext, blast: &BlastAnalysis, slop: &SlopReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "### `vibe.lens` PR Blast-Radius & Anti-Slop Report\n\n"
    ));
    out.push_str(&format!(
        "- **Branch / Scope:** `{}` (`{}`)\n- **Blast Score:** `{}/100` (`{}` impacted files, `{}` entrypoints, `{}` tests)\n- **Slop Score:** `{}/100` — **{}**\n\n",
        ctx.branch,
        ctx.target_label,
        blast.overall_blast_score,
        blast.impacted_files_count,
        blast.impacted_entrypoints_count,
        blast.impacted_tests_count,
        slop.slop_score,
        slop.verdict
    ));

    out.push_str("#### Recommended Review Order\n\n| Priority | File | Diff | Callers | Blast |\n|---:|---|---|---:|---:|\n");
    for (i, fi) in blast.file_impacts.iter().take(12).enumerate() {
        let tag = if fi.is_critical_path { " `CRIT`" } else { "" };
        out.push_str(&format!(
            "| {} | `{}`{} | `+{}/-{}` | {} | `{}/100` |\n",
            i + 1,
            fi.path,
            tag,
            fi.additions,
            fi.deletions,
            fi.impacted_callers.len(),
            fi.blast_score
        ));
    }

    if !slop.findings.is_empty() {
        out.push_str("\n#### Anti-Slop & Security Findings\n\n");
        for f in slop.findings.iter().take(10) {
            out.push_str(&format!(
                "- **[{}]** `{}` at `{}:{}` — {}\n",
                f.severity.label(),
                f.rule,
                f.file,
                f.line,
                f.message
            ));
        }
    }
    out
}

fn render_bar(score: u8, width: usize) -> String {
    let filled = ((score as usize * width) + 50) / 100;
    let filled = filled.min(width);
    format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
}

fn colorize_score_bar(bar: &str, score: u8) -> String {
    if score >= 60 {
        bar.truecolor(251, 113, 133).to_string()
    } else if score >= 30 {
        bar.truecolor(251, 191, 36).to_string()
    } else {
        bar.truecolor(110, 231, 183).to_string()
    }
}

fn colorize_verdict(v: &str) -> String {
    if v.contains("ALERT") {
        v.truecolor(251, 113, 133).bold().to_string()
    } else if v.contains("REVIEW") {
        v.truecolor(251, 191, 36).bold().to_string()
    } else {
        v.truecolor(110, 231, 183).bold().to_string()
    }
}

fn score_badge(score: u8) -> String {
    let label = format!("[{:>3}]", score);
    if score >= 60 {
        label.truecolor(251, 113, 133).bold().to_string()
    } else if score >= 30 {
        label.truecolor(251, 191, 36).bold().to_string()
    } else {
        label.truecolor(110, 231, 183).to_string()
    }
}

fn truncate(s: &str, max_len: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_len {
        s.to_string()
    } else {
        let prefix: String = chars.iter().take(max_len.saturating_sub(1)).collect();
        format!("{prefix}…")
    }
}

use crate::git::GitContext;
use crate::graph::BlastAnalysis;
use crate::slop::{Severity, SlopReport};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use crossterm::ExecutableCommand;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Tabs, Wrap};
use ratatui::Terminal;
use std::io;

pub fn run_tui(ctx: &GitContext, blast: &BlastAnalysis, slop: &SlopReport) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut selected_file = 0usize;
    let mut tab_idx = 0usize; // 0 = Impact Graph, 1 = Diff, 2 = Anti-Slop
    let mut list_state = ListState::default();
    if !blast.file_impacts.is_empty() {
        list_state.select(Some(0));
    }

    loop {
        terminal.draw(|f| {
            let bg = Color::Rgb(10, 10, 10);
            let card = Color::Rgb(18, 18, 18);
            let border = Color::Rgb(54, 54, 58);
            let fg = Color::Rgb(244, 244, 245);
            let muted = Color::Rgb(142, 142, 142);

            let root_area = f.area();
            f.render_widget(Block::default().style(Style::default().bg(bg)), root_area);

            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Min(8),
                    Constraint::Length(2),
                ])
                .split(root_area);

            // Header bar
            let header = Paragraph::new(Line::from(vec![
                Span::styled(" ● ", Style::default().fg(Color::White)),
                Span::styled("vibe", Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                Span::styled(".lens", Style::default().fg(muted)),
                Span::styled(
                    format!("   branch: {}  ·  scope: {}   ", ctx.branch, ctx.target_label),
                    Style::default().fg(muted),
                ),
                Span::styled(
                    format!("BLAST {}%  ", blast.overall_blast_score),
                    Style::default().fg(score_rgb(blast.overall_blast_score)).add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("SLOP {}% [{}]", slop.slop_score, slop.verdict),
                    Style::default().fg(score_rgb(slop.slop_score)).add_modifier(Modifier::BOLD),
                ),
            ]))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(border))
                    .style(Style::default().bg(card)),
            );
            f.render_widget(header, chunks[0]);

            // Main split: left review queue, right inspector
            let body = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
                .split(chunks[1]);

            let items: Vec<ListItem> = blast
                .file_impacts
                .iter()
                .map(|fi| {
                    let badge = format!("[{:>3}] ", fi.blast_score);
                    let crit = if fi.is_critical_path { " !" } else { "" };
                    ListItem::new(Line::from(vec![
                        Span::styled(badge, Style::default().fg(score_rgb(fi.blast_score)).add_modifier(Modifier::BOLD)),
                        Span::styled(fi.path.clone(), Style::default().fg(fg)),
                        Span::styled(crit, Style::default().fg(Color::Rgb(251, 113, 133))),
                    ]))
                })
                .collect();

            let file_list = List::new(items)
                .block(
                    Block::default()
                        .title(Span::styled(" PRIORITY REVIEW QUEUE ", Style::default().fg(muted)))
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(border))
                        .style(Style::default().bg(card)),
                )
                .highlight_style(
                    Style::default()
                        .bg(Color::Rgb(39, 39, 42))
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                );
            f.render_stateful_widget(file_list, body[0], &mut list_state);

            // Right side: Tabs + Content
            let right_split = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(5)])
                .split(body[1]);

            let tabs = Tabs::new(vec![" Blast Radius ", " Diff Hunks ", " Anti-Slop Audit "])
                .select(tab_idx)
                .style(Style::default().fg(muted).bg(card))
                .highlight_style(Style::default().fg(Color::White).add_modifier(Modifier::BOLD))
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(border))
                        .style(Style::default().bg(card)),
                );
            f.render_widget(tabs, right_split[0]);

            let detail_lines = build_detail_lines(ctx, blast, slop, selected_file, tab_idx, fg, muted);
            let detail = Paragraph::new(detail_lines)
                .wrap(Wrap { trim: false })
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(border))
                        .style(Style::default().bg(card)),
                );
            f.render_widget(detail, right_split[1]);

            // Footer
            let footer = Paragraph::new(Line::from(vec![
                Span::styled(" ↑/↓ or j/k ", Style::default().fg(Color::White)),
                Span::styled("select file   ", Style::default().fg(muted)),
                Span::styled("Tab / 1-3 ", Style::default().fg(Color::White)),
                Span::styled("switch view   ", Style::default().fg(muted)),
                Span::styled("q ", Style::default().fg(Color::White)),
                Span::styled("quit", Style::default().fg(muted)),
            ]));
            f.render_widget(footer, chunks[2]);
        })?;

        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
                continue;
            }
            match key.code {
                KeyCode::Char('q') | KeyCode::Esc => break,
                KeyCode::Down | KeyCode::Char('j') => {
                    if !blast.file_impacts.is_empty() {
                        selected_file = (selected_file + 1) % blast.file_impacts.len();
                        list_state.select(Some(selected_file));
                    }
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if !blast.file_impacts.is_empty() {
                        selected_file = if selected_file == 0 {
                            blast.file_impacts.len() - 1
                        } else {
                            selected_file - 1
                        };
                        list_state.select(Some(selected_file));
                    }
                }
                KeyCode::Tab => tab_idx = (tab_idx + 1) % 3,
                KeyCode::Char('1') => tab_idx = 0,
                KeyCode::Char('2') => tab_idx = 1,
                KeyCode::Char('3') => tab_idx = 2,
                _ => {}
            }
        }
    }

    disable_raw_mode()?;
    terminal.backend_mut().execute(LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    Ok(())
}

fn build_detail_lines<'a>(
    ctx: &GitContext,
    blast: &BlastAnalysis,
    slop: &SlopReport,
    selected_file: usize,
    tab_idx: usize,
    fg: Color,
    muted: Color,
) -> Vec<Line<'a>> {
    let mut lines = Vec::new();

    if tab_idx == 2 {
        if slop.findings.is_empty() {
            lines.push(Line::from(Span::styled(
                " ✓ Clean — no AI slop or security issues found.",
                Style::default().fg(Color::Rgb(110, 231, 183)),
            )));
            return lines;
        }
        for f in &slop.findings {
            let sev_color = match f.severity {
                Severity::Critical => Color::Rgb(251, 113, 133),
                Severity::High => Color::Rgb(251, 146, 60),
                Severity::Medium => Color::Rgb(251, 191, 36),
            };
            lines.push(Line::from(vec![
                Span::styled(format!(" [{}] ", f.severity.label()), Style::default().fg(sev_color).add_modifier(Modifier::BOLD)),
                Span::styled(format!("{} ", f.rule), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
                Span::styled(format!("{}:{}", f.file, f.line), Style::default().fg(muted)),
            ]));
            lines.push(Line::from(Span::styled(
                format!("     {}", f.message),
                Style::default().fg(fg),
            )));
        }
        return lines;
    }

    let Some(fi) = blast.file_impacts.get(selected_file) else {
        lines.push(Line::from(Span::styled(" No changed files.", Style::default().fg(muted))));
        return lines;
    };

    if tab_idx == 0 {
        lines.push(Line::from(vec![
            Span::styled(" File: ", Style::default().fg(muted)),
            Span::styled(fi.path.clone(), Style::default().fg(Color::White).add_modifier(Modifier::BOLD)),
            Span::styled(format!("  (+{}/-{})", fi.additions, fi.deletions), Style::default().fg(muted)),
        ]));
        lines.push(Line::from(vec![
            Span::styled(" Changed Symbols: ", Style::default().fg(muted)),
            Span::styled(
                if fi.changed_symbols.is_empty() {
                    "none (top-level / config)".to_string()
                } else {
                    fi.changed_symbols.join(", ")
                },
                Style::default().fg(fg),
            ),
        ]));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            " Downstream Callers & Blast Wave:",
            Style::default().fg(muted).add_modifier(Modifier::BOLD),
        )));

        if fi.impacted_callers.is_empty() {
            lines.push(Line::from(Span::styled(
                "   No external callers detected across repository.",
                Style::default().fg(muted),
            )));
        } else {
            for c in fi.impacted_callers.iter().take(25) {
                let indent = "  ".repeat(c.depth);
                lines.push(Line::from(vec![
                    Span::styled(format!(" {indent}↳ d{} ", c.depth), Style::default().fg(score_rgb(if c.depth == 1 { 70 } else { 35 }))),
                    Span::styled(c.symbol_name.clone(), Style::default().fg(Color::White)),
                    Span::styled(format!("  ({}:{})", c.file, c.line), Style::default().fg(muted)),
                ]));
            }
        }
    } else if let Some(cf) = ctx.files.iter().find(|f| f.path == fi.path) {
        for h in &cf.hunks {
            lines.push(Line::from(Span::styled(
                format!(" @@ -{},{} +{},{} @@ {}", h.old_start, h.old_count, h.new_start, h.new_count, h.header),
                Style::default().fg(muted),
            )));
            for raw in h.raw_lines.iter().take(40) {
                let col = if raw.starts_with('+') {
                    Color::Rgb(110, 231, 183)
                } else if raw.starts_with('-') {
                    Color::Rgb(251, 113, 133)
                } else {
                    Color::Rgb(161, 161, 170)
                };
                lines.push(Line::from(Span::styled(format!(" {raw}"), Style::default().fg(col))));
            }
        }
    }

    lines
}

fn score_rgb(score: u8) -> Color {
    if score >= 60 {
        Color::Rgb(251, 113, 133)
    } else if score >= 30 {
        Color::Rgb(251, 191, 36)
    } else {
        Color::Rgb(110, 231, 183)
    }
}

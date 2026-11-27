use crate::git::GitContext;
use crate::graph::BlastAnalysis;
use crate::slop::SlopReport;

pub fn render_svg_card(ctx: &GitContext, blast: &BlastAnalysis, slop: &SlopReport) -> String {
    let blast_circ = 251.33_f64;
    let blast_offset = blast_circ * (1.0 - (blast.overall_blast_score as f64 / 100.0));
    let slop_offset = blast_circ * (1.0 - (slop.slop_score as f64 / 100.0));

    let blast_stroke = score_color(blast.overall_blast_score);
    let slop_stroke = score_color(slop.slop_score);

    let verdict_fill = if slop.slop_score >= 60 {
        "#fb7185"
    } else if slop.slop_score >= 30 {
        "#fbbf24"
    } else {
        "#6ee7b7"
    };

    let mut rows = String::new();
    for (idx, fi) in blast.file_impacts.iter().take(5).enumerate() {
        let y = 294 + idx * 38;
        let badge_col = score_color(fi.blast_score);
        let path_esc = escape_xml(&truncate(&fi.path, 42));
        let syms = if fi.changed_symbols.is_empty() {
            "file-level".to_string()
        } else {
            fi.changed_symbols.iter().take(2).cloned().collect::<Vec<_>>().join(", ")
        };
        let syms_esc = escape_xml(&truncate(&syms, 22));
        rows.push_str(&format!(
            r##"  <rect x="38" y="{y}" width="804" height="30" rx="8" fill="#ffffff" fill-opacity="0.03" stroke="#ffffff" stroke-opacity="0.06"/>
  <rect x="46" y="{by}" width="38" height="18" rx="5" fill="{badge_col}" fill-opacity="0.14" stroke="{badge_col}" stroke-opacity="0.35"/>
  <text x="65" y="{ty}" text-anchor="middle" fill="{badge_col}" font-size="10" font-weight="700" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{score}</text>
  <text x="96" y="{ty}" fill="#e4e4e4" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{path_esc}</text>
  <text x="530" y="{ty}" fill="#8e8e8e" font-size="10.5" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{syms_esc}</text>
  <text x="728" y="{ty}" text-anchor="end" fill="#6ee7b7" font-size="10.5" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">+{adds}</text>
  <text x="768" y="{ty}" text-anchor="end" fill="#fb7185" font-size="10.5" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">-{dels}</text>
  <text x="830" y="{ty}" text-anchor="end" fill="#ffffff" font-size="10.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{callers} refs</text>
"##,
            y = y,
            by = y + 6,
            ty = y + 19,
            badge_col = badge_col,
            score = fi.blast_score,
            path_esc = path_esc,
            syms_esc = syms_esc,
            adds = fi.additions,
            dels = fi.deletions,
            callers = fi.impacted_callers.len(),
        ));
    }

    if blast.file_impacts.is_empty() {
        rows.push_str(
            r##"  <text x="440" y="340" text-anchor="middle" fill="#8e8e8e" font-size="12" font-family="Space Grotesk, Segoe UI Variable, system-ui, sans-serif">Clean working tree — no diff hunks in current scope</text>"##,
        );
    }

    let branch_esc = escape_xml(&truncate(&ctx.branch, 22));
    let scope_esc = escape_xml(&truncate(&ctx.target_label, 24));
    let verdict_esc = escape_xml(&slop.verdict);

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="880" height="520" viewBox="0 0 880 520">
  <defs>
    <pattern id="dotGrid" width="22" height="22" patternUnits="userSpaceOnUse">
      <circle cx="1" cy="1" r="0.8" fill="#ffffff" fill-opacity="0.06"/>
    </pattern>
    <radialGradient id="glassGlow1" cx="18%" cy="6%" r="55%">
      <stop offset="0%" stop-color="#ffffff" stop-opacity="0.09"/>
      <stop offset="100%" stop-color="#080809" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="glassGlow2" cx="85%" cy="94%" r="50%">
      <stop offset="0%" stop-color="#ffffff" stop-opacity="0.05"/>
      <stop offset="100%" stop-color="#080809" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="glassCard" x1="0%" y1="0%" x2="0%" y2="100%">
      <stop offset="0%" stop-color="#ffffff" stop-opacity="0.075"/>
      <stop offset="100%" stop-color="#ffffff" stop-opacity="0.022"/>
    </linearGradient>
  </defs>

  <rect width="880" height="520" rx="16" fill="#080809"/>
  <rect width="880" height="520" rx="16" fill="url(#dotGrid)"/>
  <rect width="880" height="520" rx="16" fill="url(#glassGlow1)"/>
  <rect width="880" height="520" rx="16" fill="url(#glassGlow2)"/>
  <rect x="8" y="8" width="864" height="504" rx="14" fill="#101012" fill-opacity="0.86" stroke="#ffffff" stroke-opacity="0.1"/>
  <rect x="8" y="8" width="864" height="42" rx="14" fill="#141416" fill-opacity="0.9"/>
  <line x1="8" y1="50" x2="872" y2="50" stroke="#ffffff" stroke-opacity="0.08"/>

  <circle cx="28" cy="29" r="3.5" fill="#ffffff">
    <animate attributeName="opacity" values="1;0.45;1" dur="2.8s" repeatCount="indefinite"/>
  </circle>
  <text x="41" y="34" fill="#ffffff" font-size="15" font-weight="700" letter-spacing="-0.5" font-family="Space Grotesk, Segoe UI Variable, system-ui, sans-serif">vibe<tspan fill="#84848c">.lens</tspan></text>
  <text x="116" y="34" fill="#5a5a5a" font-size="11" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{branch_esc} · {scope_esc}</text>

  <rect x="688" y="17" width="166" height="24" rx="12" fill="{verdict_fill}" fill-opacity="0.12" stroke="{verdict_fill}" stroke-opacity="0.32"/>
  <text x="771" y="33" text-anchor="middle" fill="{verdict_fill}" font-size="10" font-weight="700" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{verdict_esc}</text>

  <!-- Left Glass Card: Blast Radius -->
  <rect x="22" y="64" width="412" height="182" rx="14" fill="url(#glassCard)" stroke="#ffffff" stroke-opacity="0.09"/>
  <line x1="34" y1="65" x2="422" y2="65" stroke="#ffffff" stroke-opacity="0.18"/>
  <text x="38" y="86" fill="#84848c" font-size="10" font-weight="700" letter-spacing="1.2" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">BLAST RADIUS</text>
  <rect x="292" y="71" width="128" height="22" rx="11" fill="#ffffff" fill-opacity="0.055" stroke="#ffffff" stroke-opacity="0.1"/>
  <text x="356" y="86" text-anchor="middle" fill="#e4e4e4" font-size="10" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{scanned} files scanned</text>

  <circle cx="88" cy="152" r="40" fill="none" stroke="#ffffff" stroke-opacity="0.08" stroke-width="9"/>
  <circle cx="88" cy="152" r="40" fill="none" stroke="{blast_stroke}" stroke-width="9" stroke-linecap="round" stroke-dasharray="251.33" stroke-dashoffset="{blast_offset:.1}" transform="rotate(-90 88 152)">
    <animate attributeName="stroke-dashoffset" from="251.33" to="{blast_offset:.1}" dur="0.9s" fill="freeze"/>
  </circle>
  <text x="88" y="156" text-anchor="middle" fill="#ffffff" font-size="18" font-weight="700" font-family="Space Grotesk, Segoe UI Variable, system-ui, sans-serif">{blast_score}%</text>
  <text x="88" y="170" text-anchor="middle" fill="#84848c" font-size="8.5" letter-spacing="1.2" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">BLAST</text>

  <rect x="148" y="108" width="272" height="26" rx="8" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.06"/>
  <text x="158" y="125" fill="#84848c" font-size="9.5" font-weight="600" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">CHANGED SYMS</text>
  <text x="410" y="125" text-anchor="end" fill="#ffffff" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{changed_syms} / {total_syms}</text>

  <rect x="148" y="140" width="272" height="26" rx="8" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.06"/>
  <text x="158" y="157" fill="#84848c" font-size="9.5" font-weight="600" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">IMPACTED FILES</text>
  <text x="410" y="157" text-anchor="end" fill="#ffffff" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{impacted_files} (depth {max_depth})</text>

  <rect x="148" y="172" width="272" height="26" rx="8" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.06"/>
  <text x="158" y="189" fill="#84848c" font-size="9.5" font-weight="600" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">SURFACE AREA</text>
  <text x="410" y="189" text-anchor="end" fill="#e4e4e4" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{entrypoints} routes · {tests} tests</text>

  <!-- Right Glass Card: Anti-Slop Score -->
  <rect x="446" y="64" width="412" height="182" rx="14" fill="url(#glassCard)" stroke="#ffffff" stroke-opacity="0.09"/>
  <line x1="458" y1="65" x2="846" y2="65" stroke="#ffffff" stroke-opacity="0.18"/>
  <text x="462" y="86" fill="#84848c" font-size="10" font-weight="700" letter-spacing="1.2" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">ANTI-SLOP &amp; SECURITY</text>
  <rect x="706" y="71" width="136" height="22" rx="11" fill="#ffffff" fill-opacity="0.055" stroke="#ffffff" stroke-opacity="0.1"/>
  <text x="774" y="86" text-anchor="middle" fill="#e4e4e4" font-size="10" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{total_findings} findings</text>

  <circle cx="512" cy="152" r="40" fill="none" stroke="#ffffff" stroke-opacity="0.08" stroke-width="9"/>
  <circle cx="512" cy="152" r="40" fill="none" stroke="{slop_stroke}" stroke-width="9" stroke-linecap="round" stroke-dasharray="251.33" stroke-dashoffset="{slop_offset:.1}" transform="rotate(-90 512 152)">
    <animate attributeName="stroke-dashoffset" from="251.33" to="{slop_offset:.1}" dur="0.9s" fill="freeze"/>
  </circle>
  <text x="512" y="156" text-anchor="middle" fill="#ffffff" font-size="18" font-weight="700" font-family="Space Grotesk, Segoe UI Variable, system-ui, sans-serif">{slop_score}%</text>
  <text x="512" y="170" text-anchor="middle" fill="#84848c" font-size="8.5" letter-spacing="1.2" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">SLOP</text>

  <rect x="572" y="108" width="272" height="26" rx="8" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.06"/>
  <text x="582" y="125" fill="#84848c" font-size="9.5" font-weight="600" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">CRITICAL / HIGH</text>
  <text x="834" y="125" text-anchor="end" fill="#fb7185" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{crit} crit · {high} high</text>

  <rect x="572" y="140" width="272" height="26" rx="8" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.06"/>
  <text x="582" y="157" fill="#84848c" font-size="9.5" font-weight="600" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">MEDIUM / NOISE</text>
  <text x="834" y="157" text-anchor="end" fill="#fbbf24" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{med} med · {dups} dup blocks</text>

  <rect x="572" y="172" width="272" height="26" rx="8" fill="#ffffff" fill-opacity="0.035" stroke="#ffffff" stroke-opacity="0.06"/>
  <text x="582" y="189" fill="#84848c" font-size="9.5" font-weight="600" letter-spacing="0.6" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">GRAPH NODES</text>
  <text x="834" y="189" text-anchor="end" fill="#e4e4e4" font-size="11.5" font-weight="600" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">{nodes} nodes · {edges} edges</text>

  <!-- Bottom Glass Card: Priority Review Queue -->
  <rect x="22" y="258" width="836" height="240" rx="14" fill="url(#glassCard)" stroke="#ffffff" stroke-opacity="0.09"/>
  <line x1="34" y1="259" x2="846" y2="259" stroke="#ffffff" stroke-opacity="0.18"/>
  <text x="38" y="280" fill="#84848c" font-size="10" font-weight="700" letter-spacing="1.2" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">PRIORITY REVIEW QUEUE</text>
  <text x="842" y="280" text-anchor="end" fill="#5a5a5a" font-size="10" font-family="JetBrains Mono, Cascadia Code, Consolas, monospace">sorted by blast radius</text>

{rows}
</svg>
"##,
        branch_esc = branch_esc,
        scope_esc = scope_esc,
        verdict_fill = verdict_fill,
        verdict_esc = verdict_esc,
        scanned = blast.scanned_files,
        blast_stroke = blast_stroke,
        blast_offset = blast_offset,
        blast_score = blast.overall_blast_score,
        changed_syms = blast.changed_symbols_count,
        total_syms = blast.total_symbols,
        impacted_files = blast.impacted_files_count,
        max_depth = blast.max_depth,
        entrypoints = blast.impacted_entrypoints_count,
        tests = blast.impacted_tests_count,
        total_findings = slop.findings.len(),
        slop_stroke = slop_stroke,
        slop_offset = slop_offset,
        slop_score = slop.slop_score,
        crit = slop.critical_count,
        high = slop.high_count,
        med = slop.medium_count,
        dups = slop.duplicate_blocks,
        nodes = blast.nodes.len(),
        edges = blast.edges.len(),
        rows = rows,
    )
}

fn score_color(score: u8) -> &'static str {
    if score >= 60 {
        "#fb7185"
    } else if score >= 30 {
        "#fbbf24"
    } else {
        "#ffffff"
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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

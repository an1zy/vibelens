use crate::git::GitContext;
use crate::graph::BlastAnalysis;
use crate::slop::SlopReport;
use serde::Serialize;

#[derive(Serialize)]
struct HtmlPayload<'a> {
    branch: &'a str,
    scope: &'a str,
    blast: &'a BlastAnalysis,
    slop: &'a SlopReport,
    files: &'a [crate::git::ChangedFile],
}

pub fn render_html_report(ctx: &GitContext, blast: &BlastAnalysis, slop: &SlopReport) -> String {
    let payload = HtmlPayload {
        branch: &ctx.branch,
        scope: &ctx.target_label,
        blast,
        slop,
        files: &ctx.files,
    };

    let json_raw = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string());
    let json_safe = json_raw.replace("</", "<\\/");

    HTML_TEMPLATE.replace("__VIBELENS_DATA__", &json_safe)
}

const HTML_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>vibe.lens — Blast Radius & Anti-Slop HUD</title>
<link rel="preconnect" href="https://fonts.googleapis.com" />
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin />
<link href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;500;600;700&family=Space+Grotesk:wght@400;500;600;700&display=swap" rel="stylesheet" />
<style>
  :root {
    --bg: #070708;
    --card: linear-gradient(165deg, rgba(255,255,255,0.072) 0%, rgba(255,255,255,0.018) 100%);
    --border: rgba(255, 255, 255, 0.085);
    --border-bright: rgba(255, 255, 255, 0.22);
    --text: #fafafa;
    --text-2: #d4d4d8;
    --muted: #84848c;
    --dim: #46464d;
    --emerald: #6ee7b7;
    --amber: #fbbf24;
    --rose: #fb7185;
    --mono: "JetBrains Mono", "Cascadia Code", "SF Mono", Consolas, monospace;
    --display: "Space Grotesk", "Segoe UI Variable", system-ui, sans-serif;
    --ease-out-expo: cubic-bezier(0.16, 1, 0.3, 1);
  }

  * { box-sizing: border-box; margin: 0; padding: 0; }

  body {
    background: var(--bg);
    color: var(--text);
    font-family: var(--display);
    min-height: 100vh;
    overflow-x: hidden;
    font-variant-numeric: tabular-nums;
    background-image:
      radial-gradient(ellipse 60% 42% at 14% 4%, rgba(255,255,255,0.085), transparent 64%),
      radial-gradient(ellipse 48% 42% at 88% 94%, rgba(255,255,255,0.05), transparent 64%),
      radial-gradient(rgba(255,255,255,0.055) 1px, transparent 1px);
    background-size: 100% 100%, 100% 100%, 26px 26px;
  }

  /* Physical frosted grain overlay */
  body::before {
    content: "";
    position: fixed;
    inset: 0;
    pointer-events: none;
    z-index: 999;
    opacity: 0.032;
    background-image: url("data:image/svg+xml,%3Csvg viewBox='0 0 200 200' xmlns='http://www.w3.org/2000/svg'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.85' numOctaves='3' stitchTiles='stitch'/%3E%3C/filter%3E%3Crect width='100%25' height='100%25' filter='url(%23n)'/%3E%3C/svg%3E");
  }

  /* Ambient slow drift */
  @keyframes ambientShift {
    0%, 100% { opacity: 0.7; transform: translate3d(0,0,0) scale(1); }
    50% { opacity: 1; transform: translate3d(2%, -1.5%, 0) scale(1.04); }
  }
  .ambient-orb {
    position: fixed;
    width: 520px; height: 520px;
    top: -180px; left: -120px;
    border-radius: 50%;
    background: radial-gradient(circle, rgba(255,255,255,0.065), transparent 68%);
    filter: blur(40px);
    pointer-events: none;
    animation: ambientShift 12s ease-in-out infinite;
  }

  @keyframes cardEnter {
    0% {
      opacity: 0;
      transform: translate3d(0, 14px, 0) scale(0.988);
      filter: blur(8px);
    }
    100% {
      opacity: 1;
      transform: translate3d(0, 0, 0) scale(1);
      filter: blur(0);
    }
  }

  @keyframes pulseDot {
    0%, 100% { box-shadow: 0 0 10px rgba(255,255,255,0.85), 0 0 0 0 rgba(255,255,255,0.45); }
    50% { box-shadow: 0 0 18px rgba(255,255,255,1), 0 0 0 6px rgba(255,255,255,0); }
  }

  @keyframes dashFlow {
    from { stroke-dashoffset: 32; }
    to { stroke-dashoffset: 0; }
  }

  @keyframes blastRipple {
    0% { transform: scale(1); opacity: 0.65; }
    100% { transform: scale(2.6); opacity: 0; }
  }

  @keyframes nodeIn {
    0% { opacity: 0; transform: translateX(-8px); }
    100% { opacity: 1; transform: translateX(0); }
  }

  .shell {
    max-width: 1460px;
    margin: 20px auto;
    padding: 0 20px 36px;
    display: flex;
    flex-direction: column;
    gap: 16px;
    position: relative;
    z-index: 1;
  }

  .glass {
    position: relative;
    background: var(--card);
    backdrop-filter: blur(26px) saturate(140%);
    -webkit-backdrop-filter: blur(26px) saturate(140%);
    border: 1px solid var(--border);
    border-radius: 16px;
    box-shadow:
      inset 0 1px 0 rgba(255,255,255,0.16),
      inset 0 -1px 0 rgba(255,255,255,0.03),
      0 22px 54px rgba(0,0,0,0.62);
    overflow: hidden;
    animation: cardEnter 0.65s var(--ease-out-expo) both;
  }

  /* Mouse-tracked specular glass reflection */
  .glass::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: radial-gradient(
      380px circle at var(--mx, -400px) var(--my, -400px),
      rgba(255,255,255,0.07),
      transparent 55%
    );
    transition: opacity 0.25s ease;
    opacity: 0;
  }
  .glass:hover::after { opacity: 1; }

  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 20px;
    background: rgba(16, 16, 18, 0.78);
    animation-delay: 0.02s;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 11px;
    font-size: 17px;
    font-weight: 700;
    letter-spacing: -0.04em;
  }
  .brand-dot {
    width: 8px; height: 8px; border-radius: 50%;
    background: #fff;
    animation: pulseDot 2.8s ease-in-out infinite;
  }
  .brand span.sub { color: var(--muted); font-weight: 500; }

  .meta-pill {
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--muted);
    background: rgba(255,255,255,0.04);
    border: 1px solid var(--border);
    padding: 5px 12px;
    border-radius: 999px;
  }
  .verdict-pill {
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 700;
    padding: 6px 14px;
    border-radius: 999px;
    border: 1px solid;
    letter-spacing: 0.06em;
  }

  .kpi-grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 14px;
  }
  .kpi {
    padding: 18px 20px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    transition: transform 0.25s var(--ease-out-expo), border-color 0.25s ease;
  }
  .kpi:hover {
    transform: translateY(-2px);
    border-color: var(--border-bright);
  }
  .kpi:nth-child(1) { animation-delay: 0.06s; }
  .kpi:nth-child(2) { animation-delay: 0.11s; }
  .kpi:nth-child(3) { animation-delay: 0.16s; }
  .kpi:nth-child(4) { animation-delay: 0.21s; }

  .kpi-label {
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.12em;
    color: var(--muted);
    text-transform: uppercase;
    margin-bottom: 6px;
  }
  .kpi-value {
    font-family: var(--display);
    font-size: 30px;
    font-weight: 700;
    letter-spacing: -0.04em;
    line-height: 1.05;
  }
  .kpi-sub {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--muted);
    margin-top: 6px;
  }

  .ring-wrap { width: 66px; height: 66px; position: relative; flex-shrink: 0; }
  .ring-wrap svg { transform: rotate(-90deg); width: 66px; height: 66px; }
  .ring-arc {
    transition: stroke-dashoffset 1.05s var(--ease-out-expo);
  }
  .ring-center {
    position: absolute; inset: 0;
    display: flex; align-items: center; justify-content: center;
    font-family: var(--mono); font-size: 13px; font-weight: 700;
  }

  .main-grid {
    display: grid;
    grid-template-columns: 365px 1fr;
    gap: 16px;
    min-height: 540px;
  }
  .main-grid > .panel:nth-child(1) { animation-delay: 0.25s; }
  .main-grid > .panel:nth-child(2) { animation-delay: 0.30s; }

  .panel { display: flex; flex-direction: column; overflow: hidden; }
  .panel-head {
    padding: 14px 18px;
    border-bottom: 1px solid var(--border);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: rgba(255,255,255,0.015);
  }
  .panel-title {
    font-family: var(--mono);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.13em;
    color: var(--muted);
    text-transform: uppercase;
  }

  .file-list {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    overflow-y: auto;
    max-height: 500px;
  }
  .file-item {
    padding: 11px 13px;
    border-radius: 11px;
    border: 1px solid rgba(255,255,255,0.055);
    background: rgba(255,255,255,0.024);
    cursor: pointer;
    transition: all 0.2s var(--ease-out-expo);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .file-item:hover {
    background: rgba(255,255,255,0.065);
    border-color: rgba(255,255,255,0.16);
    transform: translateX(3px);
  }
  .file-item.active {
    background: rgba(255,255,255,0.105);
    border-color: rgba(255,255,255,0.32);
    box-shadow: inset 0 1px 0 rgba(255,255,255,0.18);
  }
  .file-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .file-name {
    font-family: var(--mono);
    font-size: 12px;
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    font-family: var(--mono);
    font-size: 10px;
    font-weight: 700;
    padding: 2px 8px;
    border-radius: 6px;
    border: 1px solid;
    flex-shrink: 0;
  }
  .file-meta {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--muted);
    display: flex;
    justify-content: space-between;
  }

  .graph-stage {
    position: relative;
    flex: 1;
    min-height: 460px;
    background: rgba(5, 5, 6, 0.58);
    overflow: hidden;
  }
  #graph-svg { width: 100%; height: 100%; min-height: 460px; cursor: grab; display: block; }
  #graph-svg:active { cursor: grabbing; }

  .edge-flow {
    stroke-dasharray: 6 10;
    animation: dashFlow 1.35s linear infinite;
  }
  .ripple-ring {
    transform-box: fill-box;
    transform-origin: center;
    animation: blastRipple 2.4s cubic-bezier(0.16, 1, 0.3, 1) infinite;
  }
  .gnode {
    animation: nodeIn 0.45s var(--ease-out-expo) both;
  }
  .gnode:hover circle.core {
    filter: drop-shadow(0 0 8px rgba(255,255,255,0.65));
  }

  .toolbar { display: flex; gap: 6px; align-items: center; }
  .btn {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--text-2);
    background: rgba(255,255,255,0.045);
    border: 1px solid var(--border);
    padding: 5px 11px;
    border-radius: 8px;
    cursor: pointer;
    transition: all 0.18s var(--ease-out-expo);
  }
  .btn:hover { background: rgba(255,255,255,0.12); border-color: var(--border-bright); }
  .btn.active { background: #fff; color: #070708; font-weight: 700; border-color: #fff; }

  .bottom-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  .bottom-grid > .panel:nth-child(1) { animation-delay: 0.35s; }
  .bottom-grid > .panel:nth-child(2) { animation-delay: 0.40s; }

  .findings-list, .diff-view {
    padding: 14px 18px;
    max-height: 320px;
    overflow-y: auto;
    font-family: var(--mono);
    font-size: 12px;
  }
  .finding-row {
    padding: 10px 13px;
    border-radius: 10px;
    background: rgba(255,255,255,0.028);
    border: 1px solid rgba(255,255,255,0.065);
    margin-bottom: 8px;
    transition: border-color 0.2s ease, background 0.2s ease;
  }
  .finding-row:hover {
    background: rgba(255,255,255,0.055);
    border-color: rgba(255,255,255,0.15);
  }
  .finding-head { display: flex; align-items: center; gap: 8px; margin-bottom: 5px; }

  @keyframes diffFade {
    from { opacity: 0; transform: translateY(4px); }
    to { opacity: 1; transform: translateY(0); }
  }
  .diff-animate { animation: diffFade 0.25s var(--ease-out-expo); }
  .diff-line { white-space: pre-wrap; word-break: break-all; line-height: 1.55; padding: 0 7px; border-radius: 3px; }
  .diff-add { background: rgba(110, 231, 183, 0.11); color: #a7f3d0; }
  .diff-del { background: rgba(251, 113, 133, 0.12); color: #fecdd3; }
  .diff-ctx { color: #84848c; }
  .diff-hdr { color: #e4e4e7; background: rgba(255,255,255,0.05); margin: 8px 0 4px; padding: 4px 8px; border-radius: 6px; }

  .node-tip {
    position: absolute;
    bottom: 14px;
    left: 14px;
    padding: 9px 14px;
    border-radius: 12px;
    background: rgba(12,12,14,0.84);
    backdrop-filter: blur(18px);
    border: 1px solid var(--border-bright);
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--text-2);
    pointer-events: none;
    max-width: 480px;
    box-shadow: 0 10px 30px rgba(0,0,0,0.5);
  }

  ::-webkit-scrollbar { width: 6px; height: 6px; }
  ::-webkit-scrollbar-track { background: transparent; }
  ::-webkit-scrollbar-thumb { background: rgba(255,255,255,0.12); border-radius: 99px; }
  ::-webkit-scrollbar-thumb:hover { background: rgba(255,255,255,0.24); }

  @media (max-width: 1020px) {
    .kpi-grid { grid-template-columns: repeat(2, 1fr); }
    .main-grid, .bottom-grid { grid-template-columns: 1fr; }
  }
</style>
</head>
<body>
<div class="ambient-orb"></div>
<div class="shell">
  <header class="glass topbar">
    <div class="brand">
      <div class="brand-dot"></div>
      <div>vibe<span class="sub">.lens</span></div>
      <span class="meta-pill" id="scope-pill"></span>
    </div>
    <div style="display:flex;align-items:center;gap:10px;">
      <span class="meta-pill" id="scan-pill"></span>
      <span class="verdict-pill" id="verdict-pill"></span>
    </div>
  </header>

  <section class="kpi-grid" id="kpi-grid"></section>

  <section class="main-grid">
    <aside class="glass panel">
      <div class="panel-head">
        <span class="panel-title">Review Priority Queue</span>
        <span class="meta-pill" id="files-count"></span>
      </div>
      <div class="file-list" id="file-list"></div>
    </aside>

    <main class="glass panel">
      <div class="panel-head">
        <span class="panel-title">Blast-Radius Graph</span>
        <div class="toolbar">
          <button class="btn active" data-depth="3">All Depths</button>
          <button class="btn" data-depth="1">Direct (d1)</button>
          <button class="btn" data-depth="2">d1 + d2</button>
          <button class="btn" id="reset-view">Reset View</button>
        </div>
      </div>
      <div class="graph-stage">
        <svg id="graph-svg" viewBox="0 0 980 480"></svg>
        <div class="node-tip" id="node-tip">Click or hover any node to inspect blast wave · Drag to pan · Scroll to zoom</div>
      </div>
    </main>
  </section>

  <section class="bottom-grid">
    <div class="glass panel">
      <div class="panel-head">
        <span class="panel-title">Anti-Slop &amp; Security Audit</span>
        <span class="meta-pill" id="slop-count"></span>
      </div>
      <div class="findings-list" id="findings-list"></div>
    </div>

    <div class="glass panel">
      <div class="panel-head">
        <span class="panel-title" id="diff-title">Selected File Diff</span>
        <span class="meta-pill" id="diff-stats"></span>
      </div>
      <div class="diff-view" id="diff-view"></div>
    </div>
  </section>
</div>

<script id="vibelens-json" type="application/json">__VIBELENS_DATA__</script>
<script>
const DATA = JSON.parse(document.getElementById('vibelens-json').textContent);

function scoreColor(s) {
  if (s >= 60) return '#fb7185';
  if (s >= 30) return '#fbbf24';
  return '#6ee7b7';
}
function esc(s) {
  return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;');
}

// Mouse-tracked glass reflection
document.querySelectorAll('.glass').forEach(card => {
  card.addEventListener('mousemove', e => {
    const r = card.getBoundingClientRect();
    card.style.setProperty('--mx', `${e.clientX - r.left}px`);
    card.style.setProperty('--my', `${e.clientY - r.top}px`);
  });
});

document.getElementById('scope-pill').textContent = `${DATA.branch} · ${DATA.scope}`;
document.getElementById('scan-pill').textContent = `${DATA.blast.scanned_files} files · ${DATA.blast.total_symbols} syms`;

const vp = document.getElementById('verdict-pill');
const vc = scoreColor(DATA.slop.slop_score);
vp.textContent = DATA.slop.verdict;
vp.style.color = vc;
vp.style.borderColor = vc + '55';
vp.style.background = vc + '1a';

function makeRing(id, score, color) {
  const r = 26, c = 2 * Math.PI * r;
  return `<div class="ring-wrap">
    <svg viewBox="0 0 66 66">
      <circle cx="33" cy="33" r="${r}" fill="none" stroke="rgba(255,255,255,0.08)" stroke-width="6"/>
      <circle id="${id}" class="ring-arc" cx="33" cy="33" r="${r}" fill="none" stroke="${color}" stroke-width="6" stroke-linecap="round"
        stroke-dasharray="${c.toFixed(1)}" stroke-dashoffset="${c.toFixed(1)}" data-target="${(c * (1 - score / 100)).toFixed(1)}"/>
    </svg>
    <div class="ring-center" style="color:${color}"><span class="countup" data-val="${score}">0</span>%</div>
  </div>`;
}

document.getElementById('kpi-grid').innerHTML = `
  <div class="glass kpi">
    <div>
      <div class="kpi-label">Blast Radius</div>
      <div class="kpi-value"><span class="countup" data-val="${DATA.blast.overall_blast_score}">0</span><span style="font-size:14px;color:var(--muted)">/100</span></div>
      <div class="kpi-sub">max depth ${DATA.blast.max_depth} hops</div>
    </div>
    ${makeRing('ring-blast', DATA.blast.overall_blast_score, scoreColor(DATA.blast.overall_blast_score))}
  </div>
  <div class="glass kpi">
    <div>
      <div class="kpi-label">AI Slop Score</div>
      <div class="kpi-value"><span class="countup" data-val="${DATA.slop.slop_score}">0</span><span style="font-size:14px;color:var(--muted)">/100</span></div>
      <div class="kpi-sub">${DATA.slop.critical_count} crit · ${DATA.slop.high_count} high</div>
    </div>
    ${makeRing('ring-slop', DATA.slop.slop_score, scoreColor(DATA.slop.slop_score))}
  </div>
  <div class="glass kpi">
    <div>
      <div class="kpi-label">Impacted Files</div>
      <div class="kpi-value"><span class="countup" data-val="${DATA.blast.impacted_files_count}">0</span></div>
      <div class="kpi-sub">${DATA.blast.changed_symbols_count} changed symbols</div>
    </div>
  </div>
  <div class="glass kpi">
    <div>
      <div class="kpi-label">Surface Area</div>
      <div class="kpi-value"><span class="countup" data-val="${DATA.blast.impacted_entrypoints_count}">0</span> <span style="font-size:14px;color:var(--muted)">routes</span></div>
      <div class="kpi-sub">${DATA.blast.impacted_tests_count} test files touched</div>
    </div>
  </div>
`;

// Re-bind hover on newly created KPI glass cards
document.querySelectorAll('.kpi.glass').forEach(card => {
  card.addEventListener('mousemove', e => {
    const r = card.getBoundingClientRect();
    card.style.setProperty('--mx', `${e.clientX - r.left}px`);
    card.style.setProperty('--my', `${e.clientY - r.top}px`);
  });
});

// Animate rings & number count-up on load
requestAnimationFrame(() => {
  setTimeout(() => {
    document.querySelectorAll('.ring-arc').forEach(arc => {
      arc.setAttribute('stroke-dashoffset', arc.getAttribute('data-target'));
    });
  }, 80);

  const start = performance.now();
  const dur = 750;
  function tick(now) {
    const t = Math.min(1, (now - start) / dur);
    const ease = 1 - Math.pow(1 - t, 4);
    document.querySelectorAll('.countup').forEach(el => {
      const target = Number(el.getAttribute('data-val'));
      el.textContent = Math.round(target * ease);
    });
    if (t < 1) requestAnimationFrame(tick);
  }
  requestAnimationFrame(tick);
});

// Review Queue
const fileListEl = document.getElementById('file-list');
document.getElementById('files-count').textContent = `${DATA.blast.file_impacts.length} files`;
let selectedPath = DATA.blast.file_impacts[0]?.path || null;

function renderFileList() {
  fileListEl.innerHTML = '';
  if (!DATA.blast.file_impacts.length) {
    fileListEl.innerHTML = '<div style="color:var(--muted);font-size:12px;padding:12px;">No changes detected.</div>';
    return;
  }
  for (const fi of DATA.blast.file_impacts) {
    const col = scoreColor(fi.blast_score);
    const div = document.createElement('div');
    div.className = 'file-item' + (fi.path === selectedPath ? ' active' : '');
    div.innerHTML = `
      <div class="file-top">
        <span class="file-name" title="${esc(fi.path)}">${esc(fi.path)}</span>
        <span class="badge" style="color:${col};border-color:${col}55;background:${col}16">${fi.blast_score}</span>
      </div>
      <div class="file-meta">
        <span>+${fi.additions} / -${fi.deletions}${fi.is_critical_path ? ' · CRIT-PATH' : ''}</span>
        <span>${fi.impacted_callers.length} callers</span>
      </div>
    `;
    div.onclick = () => {
      selectedPath = fi.path;
      renderFileList();
      renderDiff();
      drawGraph(fi.path);
    };
    fileListEl.appendChild(div);
  }
}

function renderDiff() {
  const diffEl = document.getElementById('diff-view');
  const titleEl = document.getElementById('diff-title');
  const statsEl = document.getElementById('diff-stats');
  const cf = DATA.files.find(f => f.path === selectedPath);
  if (!cf) {
    diffEl.innerHTML = '<div style="color:var(--muted)">Select a file to inspect diff hunks.</div>';
    return;
  }
  titleEl.textContent = cf.path;
  statsEl.textContent = `+${cf.additions} / -${cf.deletions}`;
  if (cf.is_binary) {
    diffEl.innerHTML = '<div style="color:var(--muted)">Binary file modified.</div>';
    return;
  }
  let html = '<div class="diff-animate">';
  for (const h of cf.hunks) {
    html += `<div class="diff-hdr">@@ -${h.old_start},${h.old_count} +${h.new_start},${h.new_count} @@ ${esc(h.header)}</div>`;
    for (const line of h.raw_lines) {
      const cls = line.startsWith('+') ? 'diff-add' : line.startsWith('-') ? 'diff-del' : 'diff-ctx';
      html += `<div class="diff-line ${cls}">${esc(line)}</div>`;
    }
  }
  html += '</div>';
  diffEl.innerHTML = html;
}

// Findings
const findingsEl = document.getElementById('findings-list');
document.getElementById('slop-count').textContent = `${DATA.slop.findings.length} issues`;
if (!DATA.slop.findings.length) {
  findingsEl.innerHTML = '<div style="color:var(--emerald);padding:8px;">✓ Clean — no AI slop or leaked secrets detected.</div>';
} else {
  findingsEl.innerHTML = DATA.slop.findings.map(f => {
    const col = f.severity === 'Critical' ? '#fb7185' : f.severity === 'High' ? '#fb923c' : '#fbbf24';
    return `<div class="finding-row">
      <div class="finding-head">
        <span class="badge" style="color:${col};border-color:${col}55;background:${col}18">${esc(f.severity)}</span>
        <strong style="color:#fff">${esc(f.rule)}</strong>
        <span style="color:var(--muted)">${esc(f.file)}:${f.line}</span>
      </div>
      <div style="color:var(--text-2);font-family:var(--display);font-size:12.5px;">${esc(f.message)}</div>
    </div>`;
  }).join('');
}

// Interactive Layered Blast Graph with animated flow pulses
const svg = document.getElementById('graph-svg');
const tip = document.getElementById('node-tip');
let maxDepthFilter = 3;
let panX = 0, panY = 0, zoom = 1;
let isPanning = false, startX = 0, startY = 0;

function drawGraph(highlightFile = null) {
  const nodes = DATA.blast.nodes.filter(n => n.depth <= maxDepthFilter);
  const nodeIds = new Set(nodes.map(n => n.id));
  const edges = DATA.blast.edges.filter(e => nodeIds.has(e.from) && nodeIds.has(e.to));

  const byDepth = new Map();
  for (const n of nodes) {
    if (!byDepth.has(n.depth)) byDepth.set(n.depth, []);
    byDepth.get(n.depth).push(n);
  }

  const H = 480;
  const colX = [135, 380, 640, 860];
  const pos = new Map();

  for (const [d, list] of byDepth.entries()) {
    const x = colX[Math.min(d, colX.length - 1)];
    const gap = Math.min(58, Math.max(30, (H - 76) / Math.max(list.length, 1)));
    const startY = (H - (list.length - 1) * gap) / 2;
    list.forEach((n, i) => {
      pos.set(n.id, { x, y: startY + i * gap, node: n });
    });
  }

  let inner = `<g id="viewport" transform="translate(${panX},${panY}) scale(${zoom})">`;
  for (let d = 0; d <= Math.min(maxDepthFilter, 3); d++) {
    const label = d === 0 ? 'CHANGED (d0)' : `IMPACT d${d}`;
    inner += `<text x="${colX[d]}" y="26" text-anchor="middle" fill="#46464d" font-size="10" font-weight="700" letter-spacing="1.2" font-family="JetBrains Mono, Consolas, monospace">${label}</text>`;
    inner += `<line x1="${colX[d]}" y1="36" x2="${colX[d]}" y2="${H - 16}" stroke="rgba(255,255,255,0.04)" stroke-dasharray="4 5"/>`;
  }

  // Base edges + animated flow overlay for active / blast paths
  for (const e of edges) {
    const a = pos.get(e.from), b = pos.get(e.to);
    if (!a || !b) continue;
    const active = highlightFile && (a.node.file === highlightFile || b.node.file === highlightFile);
    const mx = (a.x + b.x) / 2;
    const pathD = `M ${a.x} ${a.y} C ${mx} ${a.y}, ${mx} ${b.y}, ${b.x} ${b.y}`;
    inner += `<path d="${pathD}" fill="none" stroke="rgba(255,255,255,${active ? '0.26' : '0.11'})" stroke-width="${active ? 1.8 : 1.1}"/>`;
    if (active || e.kind === 'impacts') {
      inner += `<path class="edge-flow" d="${pathD}" fill="none" stroke="${active ? '#ffffff' : 'rgba(255,255,255,0.45)'}" stroke-width="${active ? 1.7 : 1.1}" stroke-linecap="round"/>`;
    }
  }

  let idx = 0;
  for (const [id, p] of pos.entries()) {
    const n = p.node;
    const isSel = highlightFile && n.file === highlightFile;
    const stroke = n.is_critical_path ? '#fb7185' : n.is_changed ? '#ffffff' : (n.depth === 1 ? '#fbbf24' : '#84848c');
    const fill = n.is_changed ? 'rgba(255,255,255,0.16)' : 'rgba(18,18,20,0.92)';
    const lbl = n.label.length > 26 ? n.label.slice(0, 25) + '…' : n.label;
    const r = n.kind === 'changed_file' ? 9 : 6;
    const delay = (n.depth * 90 + (idx % 6) * 35);
    idx++;

    inner += `<g class="gnode" data-id="${esc(id)}" style="cursor:pointer;animation-delay:${delay}ms">`;
    if (n.is_changed || isSel) {
      inner += `<circle class="ripple-ring" cx="${p.x}" cy="${p.y}" r="${r + 2}" fill="none" stroke="${stroke}" stroke-width="1.2"/>`;
    }
    inner += `
      <circle class="core" cx="${p.x}" cy="${p.y}" r="${isSel ? r + 3 : r}" fill="${fill}" stroke="${stroke}" stroke-width="${isSel ? 2.4 : 1.6}"/>
      <rect x="${p.x + 12}" y="${p.y - 11}" width="${lbl.length * 6.6 + 16}" height="22" rx="7" fill="rgba(16,16,18,0.88)" stroke="rgba(255,255,255,${isSel ? '0.36' : '0.09'})"/>
      <text x="${p.x + 20}" y="${p.y + 4}" fill="${n.is_changed ? '#ffffff' : '#d4d4d8'}" font-size="10.5" font-family="JetBrains Mono, Consolas, monospace">${esc(lbl)}</text>
    </g>`;
  }
  inner += '</g>';
  svg.innerHTML = inner;

  svg.querySelectorAll('.gnode').forEach(el => {
    el.addEventListener('mouseenter', () => {
      const id = el.getAttribute('data-id');
      const p = pos.get(id);
      if (p) {
        const n = p.node;
        tip.textContent = `${n.kind.toUpperCase()} · ${n.label} · ${n.file} (depth ${n.depth})`;
      }
    });
    el.addEventListener('click', () => {
      const id = el.getAttribute('data-id');
      const p = pos.get(id);
      if (p && DATA.files.some(f => f.path === p.node.file)) {
        selectedPath = p.node.file;
        renderFileList();
        renderDiff();
        drawGraph(selectedPath);
      }
    });
  });
}

document.querySelectorAll('.toolbar .btn[data-depth]').forEach(btn => {
  btn.onclick = () => {
    document.querySelectorAll('.toolbar .btn[data-depth]').forEach(b => b.classList.remove('active'));
    btn.classList.add('active');
    maxDepthFilter = Number(btn.getAttribute('data-depth'));
    drawGraph(selectedPath);
  };
});

document.getElementById('reset-view').onclick = () => {
  panX = 0; panY = 0; zoom = 1;
  drawGraph(selectedPath);
};

svg.addEventListener('mousedown', e => {
  if (e.target.closest('.gnode')) return;
  isPanning = true; startX = e.clientX - panX; startY = e.clientY - panY;
});
window.addEventListener('mousemove', e => {
  if (!isPanning) return;
  panX = e.clientX - startX; panY = e.clientY - startY;
  const vpEl = document.getElementById('viewport');
  if (vpEl) vpEl.setAttribute('transform', `translate(${panX},${panY}) scale(${zoom})`);
});
window.addEventListener('mouseup', () => isPanning = false);
svg.addEventListener('wheel', e => {
  e.preventDefault();
  zoom = Math.max(0.45, Math.min(2.4, zoom * (e.deltaY < 0 ? 1.08 : 0.92)));
  const vpEl = document.getElementById('viewport');
  if (vpEl) vpEl.setAttribute('transform', `translate(${panX},${panY}) scale(${zoom})`);
}, { passive: false });

renderFileList();
renderDiff();
drawGraph(selectedPath);
</script>
</body>
</html>
"##;

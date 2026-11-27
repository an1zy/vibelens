<div align="center">

# ● vibe.lens
### *Blast-Radius Graph, PR Triage & Static Slop Audit for Git Diffs*

[![CI](https://github.com/an1zy/vibelens/actions/workflows/ci.yml/badge.svg?style=for-the-badge)](https://github.com/an1zy/vibelens/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/rust-pure_rust-18181b.svg?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Binary Size](https://img.shields.io/badge/binary-~2.8_MB-18181b.svg?style=for-the-badge)](https://github.com/an1zy/vibelens/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-18181b.svg?style=for-the-badge)](LICENSE)

**English** · [Русский](README.ru.md)

<br/>

<img src="assets/demo.gif" alt="vibelens blast-radius HUD" width="880" />

</div>

---

Standalone Rust CLI (~2.8 MB binary, no C build dependencies, no external API calls). Parses your repository in parallel, maps `git diff` hunks onto functions, types, routes, and tests, traces downstream callers up to 3 hops, and flags common code-generation shortcuts before merge.

## How It Works

- **Diff Extraction (`git.rs`)**: Reads working-tree, staged (`--cached`), untracked files, or explicit git ranges (`main..HEAD`, `HEAD~1..HEAD`). Auto-detects branch diff against `main`/`master` when the working tree is clean.
- **Polyglot Symbol Index (`lang.rs`)**: Parallel `.gitignore`-aware repository scan (`ignore` + `rayon`) extracting declarations, line ranges, and outgoing identifier references across **Rust, TypeScript/JavaScript, Python, Go, C#, Java, and C/C++**.
- **3-Hop Blast Radius (`graph.rs`)**: Maps modified hunks to touched symbols, runs reverse BFS up to depth 3 to find impacted callers, entrypoints, and tests, and sorts changed files by blast score for review order.
- **Static Audit (`slop.rs`)**: Scans added lines for swallowed exceptions (`except: pass`, `catch {}`, ignored async `Result`), unfinished stubs (`todo!()`, `unimplemented!()`, `NotImplementedError`, `TODO: implement`), weakened or assertionless tests, shortcuts (`verify=False`, `shell=True`, `eval(`, `unsafe`), 4-line copy-paste blocks, `.unwrap()` in non-test Rust, and hardcoded key patterns.
- **Outputs**:
  - Default terminal report (`render_cli.rs`)
  - Self-contained frosted-glass HTML graph & diff viewer (`--open` / `--html`)
  - Interactive `ratatui` TUI (`--tui`)
  - Monochrome SVG PR card (`--svg`) & Markdown table (`--md`)
  - JSON output (`--json`) & CI exit gate (`--fail-above <SCORE>`)

<div align="center">
<img src="assets/preview.svg" alt="vibelens SVG summary card" width="840" />
</div>

## Usage

```bash
# Install from source
cargo install --path .

# Inspect working tree or current branch vs main
vibelens

# Open interactive HTML blast-radius graph in browser
vibelens main..HEAD --open

# Launch terminal UI
vibelens --tui

# Generate SVG summary card and Markdown PR block
vibelens main..HEAD --svg card.svg --md

# Fail CI if slop score exceeds threshold
vibelens origin/main..HEAD --fail-above 45
```

## Build from Source

Requires Rust (`stable`). Cross-platform (Linux, macOS, Windows).

```bash
git clone https://github.com/an1zy/vibelens.git
cd vibelens
cargo test
cargo build --release
```

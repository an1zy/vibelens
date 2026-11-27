use crate::git::{ChangedFile, FileStatus, normalize_path};
use crate::lang::{CodeSymbol, Language, ParsedFile, SymbolKind, is_test_path, parse_source_file};
use ignore::WalkBuilder;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub file: String,
    pub kind: String,
    pub depth: usize,
    pub is_changed: bool,
    pub is_critical_path: bool,
    pub risk_hint: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpactedCaller {
    pub symbol_name: String,
    pub file: String,
    pub line: usize,
    pub depth: usize,
    pub kind: SymbolKind,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileImpact {
    pub path: String,
    pub language: String,
    pub status: FileStatus,
    pub additions: usize,
    pub deletions: usize,
    pub is_critical_path: bool,
    pub is_test: bool,
    pub changed_symbols: Vec<String>,
    pub impacted_callers: Vec<ImpactedCaller>,
    pub impacted_files: Vec<String>,
    pub blast_score: u8,
}

#[derive(Debug, Clone, Serialize)]
pub struct BlastAnalysis {
    pub scanned_files: usize,
    pub total_symbols: usize,
    pub changed_symbols_count: usize,
    pub impacted_files_count: usize,
    pub impacted_entrypoints_count: usize,
    pub impacted_tests_count: usize,
    pub max_depth: usize,
    pub overall_blast_score: u8,
    pub file_impacts: Vec<FileImpact>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

pub fn is_critical_file(path: &str) -> bool {
    let lower = path.to_lowercase();
    let needles = [
        "auth", "login", "session", "jwt", "token", "oauth", "crypto", "secret", "vault",
        "security", "permission", "rbac", "acl", "middleware", "payment", "billing", "stripe",
        "checkout", "migration", "schema.sql", "cargo.toml", "package.json", ".github/workflows",
        "dockerfile", "docker-compose", ".env",
    ];
    needles.iter().any(|n| lower.contains(n))
}

pub fn analyze_blast_radius(root: &Path, changed_files: &[ChangedFile]) -> BlastAnalysis {
    // 1. Collect all source files in repo respecting .gitignore
    let mut candidate_paths = Vec::new();
    let walker = WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git" && name != "target" && name != "node_modules" && name != ".venv" && name != "dist"
        })
        .build();

    for entry in walker.flatten() {
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .to_string();
            let norm = normalize_path(&rel);
            if Language::from_path(&norm) != Language::Unknown {
                candidate_paths.push((norm, entry.path().to_path_buf()));
            }
        }
    }

    // 2. Parse repo in parallel
    let parsed_files: Vec<ParsedFile> = candidate_paths
        .par_iter()
        .filter_map(|(rel, abs)| {
            let bytes = std::fs::read(abs).ok()?;
            if bytes.len() > 768 * 1024 || bytes.contains(&0) {
                return None;
            }
            let content = String::from_utf8_lossy(&bytes);
            Some(parse_source_file(rel, &content))
        })
        .collect();

    let scanned_files = parsed_files.len();
    let mut file_map: HashMap<String, ParsedFile> = HashMap::with_capacity(scanned_files);
    let mut all_symbols: Vec<CodeSymbol> = Vec::new();
    let mut name_to_symbol_ids: HashMap<String, Vec<String>> = HashMap::new();
    let mut symbol_by_id: HashMap<String, CodeSymbol> = HashMap::new();

    for pf in parsed_files {
        for sym in &pf.symbols {
            all_symbols.push(sym.clone());
            name_to_symbol_ids
                .entry(sym.name.clone())
                .or_default()
                .push(sym.id.clone());
            symbol_by_id.insert(sym.id.clone(), sym.clone());
        }
        file_map.insert(pf.path.clone(), pf);
    }

    let total_symbols = all_symbols.len();

    // 3. Build reverse call/reference map: target_symbol_id -> Vec<caller_symbol_id>
    // Also file-level reference fallback when symbol doesn't live inside a named function
    let mut reverse_edges: HashMap<String, Vec<String>> = HashMap::new();
    let mut file_mentions: HashMap<String, Vec<String>> = HashMap::new();

    for sym in &all_symbols {
        for ref_name in &sym.references {
            if let Some(target_ids) = name_to_symbol_ids.get(ref_name) {
                for tid in target_ids {
                    if tid != &sym.id {
                        reverse_edges.entry(tid.clone()).or_default().push(sym.id.clone());
                    }
                }
            }
        }
    }

    for (path, pf) in &file_map {
        for id_name in &pf.all_identifiers {
            file_mentions
                .entry(id_name.clone())
                .or_default()
                .push(path.clone());
        }
    }

    // 4. Map changed hunks to touched symbols and run BFS up to depth 3
    let mut changed_sym_ids_all: HashSet<String> = HashSet::new();
    let mut file_impacts = Vec::new();
    let mut graph_nodes: HashMap<String, GraphNode> = HashMap::new();
    let mut graph_edges: Vec<GraphEdge> = Vec::new();
    let mut edge_dedup: HashSet<(String, String)> = HashSet::new();
    let mut all_impacted_files: BTreeSet<String> = BTreeSet::new();
    let mut impacted_entrypoints: BTreeSet<String> = BTreeSet::new();
    let mut impacted_tests: BTreeSet<String> = BTreeSet::new();
    let mut global_max_depth = 0usize;

    for cf in changed_files {
        let lang = Language::from_path(&cf.path);
        let crit = is_critical_file(&cf.path);
        let is_test = is_test_path(&cf.path);
        let mut changed_syms: Vec<CodeSymbol> = Vec::new();

        if let Some(pf) = file_map.get(&cf.path) {
            for sym in &pf.symbols {
                let touched = if cf.status == FileStatus::Added {
                    true
                } else {
                    cf.hunks.iter().any(|h| {
                        let h_start = h.new_start;
                        let h_end = h.new_start + h.new_count.max(1);
                        sym.start_line <= h_end && sym.end_line >= h_start
                    })
                };
                if touched {
                    changed_syms.push(sym.clone());
                    changed_sym_ids_all.insert(sym.id.clone());
                }
            }
        }

        // File node in graph (root at depth 0)
        let file_node_id = format!("file:{}", cf.path);
        graph_nodes.entry(file_node_id.clone()).or_insert_with(|| GraphNode {
            id: file_node_id.clone(),
            label: short_name(&cf.path),
            file: cf.path.clone(),
            kind: "changed_file".to_string(),
            depth: 0,
            is_changed: true,
            is_critical_path: crit,
            risk_hint: if crit { 80 } else { 40 },
        });

        let mut impacted_callers = Vec::new();
        let mut per_file_impacted: BTreeSet<String> = BTreeSet::new();
        let mut visited: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<(String, usize, String)> = VecDeque::new();

        for sym in &changed_syms {
            visited.insert(sym.id.clone());
            let sym_node_id = format!("sym:{}", sym.id);
            graph_nodes.entry(sym_node_id.clone()).or_insert_with(|| GraphNode {
                id: sym_node_id.clone(),
                label: sym.name.clone(),
                file: sym.file.clone(),
                kind: sym.kind.label().to_string(),
                depth: 0,
                is_changed: true,
                is_critical_path: crit,
                risk_hint: if sym.is_exported { 70 } else { 45 },
            });
            push_edge(
                &mut graph_edges,
                &mut edge_dedup,
                &file_node_id,
                &sym_node_id,
                "defines",
            );
            queue.push_back((sym.id.clone(), 0, sym_node_id));
        }

        // Also seed file-level mentions for changed files that export a filename/module or symbols
        for sym in &changed_syms {
            if let Some(mention_files) = file_mentions.get(&sym.name) {
                for mf in mention_files {
                    if mf != &cf.path {
                        per_file_impacted.insert(mf.clone());
                        all_impacted_files.insert(mf.clone());
                        if is_test_path(mf) {
                            impacted_tests.insert(mf.clone());
                        }
                    }
                }
            }
        }

        while let Some((curr_id, depth, curr_node_id)) = queue.pop_front() {
            if depth >= 3 {
                continue;
            }
            if let Some(callers) = reverse_edges.get(&curr_id) {
                for caller_id in callers {
                    if visited.contains(caller_id) {
                        continue;
                    }
                    visited.insert(caller_id.clone());
                    let Some(caller_sym) = symbol_by_id.get(caller_id) else {
                        continue;
                    };
                    let next_depth = depth + 1;
                    global_max_depth = global_max_depth.max(next_depth);

                    if caller_sym.file != cf.path {
                        per_file_impacted.insert(caller_sym.file.clone());
                        all_impacted_files.insert(caller_sym.file.clone());
                    }
                    if caller_sym.kind == SymbolKind::Endpoint {
                        impacted_entrypoints.insert(caller_sym.id.clone());
                    }
                    if caller_sym.kind == SymbolKind::Test || is_test_path(&caller_sym.file) {
                        impacted_tests.insert(caller_sym.file.clone());
                    }

                    impacted_callers.push(ImpactedCaller {
                        symbol_name: caller_sym.name.clone(),
                        file: caller_sym.file.clone(),
                        line: caller_sym.start_line,
                        depth: next_depth,
                        kind: caller_sym.kind,
                    });

                    let caller_node_id = format!("sym:{}", caller_sym.id);
                    let caller_crit = is_critical_file(&caller_sym.file);
                    graph_nodes
                        .entry(caller_node_id.clone())
                        .or_insert_with(|| GraphNode {
                            id: caller_node_id.clone(),
                            label: format!("{} ({})", caller_sym.name, short_name(&caller_sym.file)),
                            file: caller_sym.file.clone(),
                            kind: caller_sym.kind.label().to_string(),
                            depth: next_depth,
                            is_changed: false,
                            is_critical_path: caller_crit,
                            risk_hint: match next_depth {
                                1 => 65,
                                2 => 45,
                                _ => 25,
                            },
                        });
                    push_edge(
                        &mut graph_edges,
                        &mut edge_dedup,
                        &curr_node_id,
                        &caller_node_id,
                        "impacts",
                    );

                    // Cap fanout per node so graph stays readable
                    if impacted_callers.len() < 40 {
                        queue.push_back((caller_id.clone(), next_depth, caller_node_id));
                    }
                }
            }
        }

        // Compute file blast score 0..=100
        let churn = cf.additions + cf.deletions;
        let mut score: u32 = 0;
        score += (per_file_impacted.len() as u32 * 8).min(36);
        score += (impacted_callers.len() as u32 * 4).min(24);
        score += (churn as u32 / 15).min(18);
        if crit {
            score += 22;
        }
        if is_test && score > 15 {
            score = score.saturating_sub(15);
        }
        let blast_score = score.min(100) as u8;

        file_impacts.push(FileImpact {
            path: cf.path.clone(),
            language: lang.label().to_string(),
            status: cf.status,
            additions: cf.additions,
            deletions: cf.deletions,
            is_critical_path: crit,
            is_test,
            changed_symbols: changed_syms.into_iter().map(|s| s.name).collect(),
            impacted_callers,
            impacted_files: per_file_impacted.into_iter().collect(),
            blast_score,
        });
    }

    // Sort files by blast_score descending for smart PR review order
    file_impacts.sort_by(|a, b| b.blast_score.cmp(&a.blast_score).then_with(|| a.path.cmp(&b.path)));

    let max_file_blast = file_impacts.iter().map(|f| f.blast_score as u32).max().unwrap_or(0);
    let avg_file_blast = if file_impacts.is_empty() {
        0
    } else {
        file_impacts.iter().map(|f| f.blast_score as u32).sum::<u32>() / file_impacts.len() as u32
    };
    let overall_blast_score = ((max_file_blast * 6 + avg_file_blast * 4) / 10).min(100) as u8;

    let mut nodes: Vec<GraphNode> = graph_nodes.into_values().collect();
    nodes.sort_by(|a, b| a.depth.cmp(&b.depth).then_with(|| a.label.cmp(&b.label)));

    BlastAnalysis {
        scanned_files,
        total_symbols,
        changed_symbols_count: changed_sym_ids_all.len(),
        impacted_files_count: all_impacted_files.len(),
        impacted_entrypoints_count: impacted_entrypoints.len(),
        impacted_tests_count: impacted_tests.len(),
        max_depth: global_max_depth,
        overall_blast_score,
        file_impacts,
        nodes,
        edges: graph_edges,
    }
}

fn push_edge(
    edges: &mut Vec<GraphEdge>,
    dedup: &mut HashSet<(String, String)>,
    from: &str,
    to: &str,
    kind: &str,
) {
    let key = (from.to_string(), to.to_string());
    if dedup.insert(key) {
        edges.push(GraphEdge {
            from: from.to_string(),
            to: to.to_string(),
            kind: kind.to_string(),
        });
    }
}

fn short_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::DiffHunk;

    #[test]
    fn traces_multi_hop_blast_radius() {
        let tmp = std::env::temp_dir().join("vibelens_test_graph");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src")).unwrap();

        std::fs::write(
            tmp.join("src/core.rs"),
            "pub fn hash_pass(p: &str) -> String {\n    p.to_string()\n}\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src/auth.rs"),
            "pub fn login(p: &str) -> bool {\n    !hash_pass(p).is_empty()\n}\n",
        )
        .unwrap();
        std::fs::write(
            tmp.join("src/routes.rs"),
            "pub fn handle_login() -> bool {\n    login(\"x\")\n}\n",
        )
        .unwrap();

        let cf = ChangedFile {
            path: "src/core.rs".to_string(),
            old_path: None,
            status: FileStatus::Modified,
            additions: 1,
            deletions: 1,
            is_binary: false,
            hunks: vec![DiffHunk {
                old_start: 1,
                old_count: 3,
                new_start: 1,
                new_count: 3,
                header: "hash_pass".to_string(),
                added_lines: vec![(2, "    p.to_string()".to_string())],
                removed_lines: vec![],
                raw_lines: vec![],
            }],
        };

        let analysis = analyze_blast_radius(&tmp, &[cf]);
        let _ = std::fs::remove_dir_all(&tmp);

        assert_eq!(analysis.scanned_files, 3);
        assert!(analysis.impacted_files_count >= 2);
        assert_eq!(analysis.max_depth, 2);
        assert!(analysis.file_impacts[0]
            .impacted_callers
            .iter()
            .any(|c| c.symbol_name == "login" && c.depth == 1));
        assert!(analysis.file_impacts[0]
            .impacted_callers
            .iter()
            .any(|c| c.symbol_name == "handle_login" && c.depth == 2));
    }
}

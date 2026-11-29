use crate::git::ChangedFile;
use crate::graph::is_critical_file;
use crate::lang::is_test_path;
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Severity {
    Medium,
    High,
    Critical,
}

impl Severity {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Critical => "CRIT",
            Self::High => "HIGH",
            Self::Medium => "MED",
        }
    }

    pub fn weight(&self) -> u32 {
        match self {
            Self::Critical => 25,
            Self::High => 14,
            Self::Medium => 6,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SlopFinding {
    pub rule: String,
    pub severity: Severity,
    pub file: String,
    pub line: usize,
    pub message: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SlopReport {
    pub slop_score: u8,
    pub findings: Vec<SlopFinding>,
    pub critical_count: usize,
    pub high_count: usize,
    pub medium_count: usize,
    pub duplicate_blocks: usize,
    pub verdict: String,
}

pub fn analyze_slop(changed_files: &[ChangedFile]) -> SlopReport {
    let mut findings = Vec::new();
    let mut seen_added_chunks: HashMap<String, (String, usize)> = HashMap::new();
    let mut duplicate_blocks = 0usize;

    let mut non_test_code_additions = 0usize;
    let mut test_additions = 0usize;

    for cf in changed_files {
        if cf.is_binary {
            continue;
        }
        let is_test = is_test_path(&cf.path);
        if is_test {
            test_additions += cf.additions;
        } else if !cf.path.ends_with(".md") && !cf.path.ends_with(".lock") {
            non_test_code_additions += cf.additions;
        }

        if is_critical_file(&cf.path) {
            findings.push(SlopFinding {
                rule: "critical-path-touch".to_string(),
                severity: Severity::Medium,
                file: cf.path.clone(),
                line: 1,
                message: "Modified security/infra-critical file — prioritize manual review".to_string(),
                snippet: cf.path.clone(),
            });
        }

        // Check weakened assertions in tests
        if is_test {
            let removed_asserts = cf
                .hunks
                .iter()
                .flat_map(|h| &h.removed_lines)
                .filter(|(_, l)| looks_like_assertion(l))
                .count();
            let added_asserts = cf
                .hunks
                .iter()
                .flat_map(|h| &h.added_lines)
                .filter(|(_, l)| looks_like_assertion(l))
                .count();

            if removed_asserts > added_asserts {
                findings.push(SlopFinding {
                    rule: "test-weakening".to_string(),
                    severity: Severity::High,
                    file: cf.path.clone(),
                    line: cf.hunks.first().map(|h| h.new_start).unwrap_or(1),
                    message: format!(
                        "Removed {removed_asserts} assertion(s) while adding only {added_asserts}"
                    ),
                    snippet: "test assertions reduced".to_string(),
                });
            } else if cf.additions >= 15 && added_asserts == 0 {
                findings.push(SlopFinding {
                    rule: "assertionless-test".to_string(),
                    severity: Severity::Medium,
                    file: cf.path.clone(),
                    line: cf.hunks.first().map(|h| h.new_start).unwrap_or(1),
                    message: "Added test code without any visible assertion".to_string(),
                    snippet: format!("+{} lines in test file", cf.additions),
                });
            }
        }

        for hunk in &cf.hunks {
            for (ln, line) in &hunk.added_lines {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                scan_line_rules(&cf.path, *ln, trimmed, is_test, &mut findings);
            }

            // Detect 2-line Python swallowed exceptions: `except ...:` followed by `pass` or `...`
            for win in hunk.added_lines.windows(2) {
                let first = win[0].1.trim();
                let second = win[1].1.trim();
                if first.starts_with("except")
                    && first.ends_with(':')
                    && (second == "pass" || second == "...")
                {
                    findings.push(SlopFinding {
                        rule: "swallowed-error".to_string(),
                        severity: Severity::High,
                        file: cf.path.clone(),
                        line: win[0].0,
                        message: "Python except block silently swallows exceptions with pass".to_string(),
                        snippet: format!("{first} {second}"),
                    });
                }
            }

            // Detect copy-pasted 4-line windows across diff additions
            if hunk.added_lines.len() >= 4 {
                for win in hunk.added_lines.windows(4) {
                    let norm: Vec<String> = win
                        .iter()
                        .map(|(_, l)| l.trim().to_string())
                        .filter(|s| s.len() > 6 && !s.starts_with("import ") && !s.starts_with("use "))
                        .collect();
                    if norm.len() == 4 {
                        let sig = norm.join("\n");
                        if let Some((prev_file, prev_ln)) = seen_added_chunks.get(&sig) {
                            if prev_file != &cf.path || prev_ln.abs_diff(win[0].0) > 6 {
                                duplicate_blocks += 1;
                                if duplicate_blocks <= 5 {
                                    findings.push(SlopFinding {
                                        rule: "duplicate-slop".to_string(),
                                        severity: Severity::Medium,
                                        file: cf.path.clone(),
                                        line: win[0].0,
                                        message: format!(
                                            "Copy-pasted 4-line block also added in {prev_file}:{prev_ln}"
                                        ),
                                        snippet: norm[0].chars().take(72).collect(),
                                    });
                                }
                            }
                        } else {
                            seen_added_chunks.insert(sig, (cf.path.clone(), win[0].0));
                        }
                    }
                }
            }
        }
    }

    if non_test_code_additions > 250 && test_additions == 0 {
        findings.push(SlopFinding {
            rule: "untested-bloat".to_string(),
            severity: Severity::Medium,
            file: "PR-wide".to_string(),
            line: 0,
            message: format!(
                "+{non_test_code_additions} lines of production code added with 0 test changes"
            ),
            snippet: "add targeted unit or integration tests".to_string(),
        });
    }

    findings.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.file.cmp(&b.file))
            .then_with(|| a.line.cmp(&b.line))
    });

    let critical_count = findings.iter().filter(|f| f.severity == Severity::Critical).count();
    let high_count = findings.iter().filter(|f| f.severity == Severity::High).count();
    let medium_count = findings.iter().filter(|f| f.severity == Severity::Medium).count();

    let raw_score: u32 = findings.iter().map(|f| f.severity.weight()).sum();
    let slop_score = raw_score.min(100) as u8;

    let verdict = if critical_count > 0 || slop_score >= 60 {
        "SLOP / RISK ALERT"
    } else if high_count > 0 || slop_score >= 30 {
        "NEEDS CAREFUL REVIEW"
    } else if slop_score > 0 {
        "LOW NOISE"
    } else {
        "CLEAN"
    }
    .to_string();

    SlopReport {
        slop_score,
        findings,
        critical_count,
        high_count,
        medium_count,
        duplicate_blocks,
        verdict,
    }
}

fn looks_like_assertion(line: &str) -> bool {
    let l = line.trim();
    l.contains("assert")
        || l.contains("expect(")
        || l.contains("should.")
        || l.contains("t.Error")
        || l.contains("t.Fatal")
}

fn scan_line_rules(
    file: &str,
    line_no: usize,
    trimmed: &str,
    is_test: bool,
    out: &mut Vec<SlopFinding>,
) {
    static SECRET_RE: OnceLock<Regex> = OnceLock::new();
    static SWALLOW_RE: OnceLock<Regex> = OnceLock::new();
    static STUB_RE: OnceLock<Regex> = OnceLock::new();
    static SHORTCUT_RE: OnceLock<Regex> = OnceLock::new();

    // 1. Secret / credential leak in added lines
    let secret_re = SECRET_RE.get_or_init(|| {
        Regex::new(r"(sk-[A-Za-z0-9_-]{20,}|ghp_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z\-_]{30,}|-----BEGIN (?:RSA |OPENSSH |EC )?PRIVATE KEY-----)").unwrap()
    });
    if secret_re.is_match(trimmed) && !file.ends_with(".md") {
        out.push(SlopFinding {
            rule: "hardcoded-secret".to_string(),
            severity: Severity::Critical,
            file: file.to_string(),
            line: line_no,
            message: "Potential API key or private key literal added in diff".to_string(),
            snippet: mask_snippet(trimmed),
        });
    }

    // 2. Swallowed errors
    let swallow_re = SWALLOW_RE.get_or_init(|| {
        Regex::new(r"(except\s*(?:Exception(?:\s+as\s+\w+)?)?:\s*(?:pass|\.\.\.)\s*$|catch\s*\([^)]*\)\s*\{\s*\}|let\s+_\s*=.*\.await)").unwrap()
    });
    if swallow_re.is_match(trimmed) {
        out.push(SlopFinding {
            rule: "swallowed-error".to_string(),
            severity: Severity::High,
            file: file.to_string(),
            line: line_no,
            message: "Empty catch/except or ignored async Result hides failures".to_string(),
            snippet: trimmed.chars().take(72).collect(),
        });
    }

    // 3. Unfinished stubs and macros
    let stub_re = STUB_RE.get_or_init(|| {
        Regex::new(r"(?i)(todo!\(|unimplemented!\(|NotImplementedError|TODO:\s*(implement|fix|add|replace)|FIXME:\s*|placeholder|mock\s+implementation)").unwrap()
    });
    if stub_re.is_match(trimmed) && !file.ends_with(".md") && !is_test {
        out.push(SlopFinding {
            rule: "placeholder-stub".to_string(),
            severity: Severity::High,
            file: file.to_string(),
            line: line_no,
            message: "Unfinished LLM placeholder or stub macro left in code".to_string(),
            snippet: trimmed.chars().take(72).collect(),
        });
    }

    // 4. Security / reliability shortcuts
    let shortcut_re = SHORTCUT_RE.get_or_init(|| {
        Regex::new(r"(verify\s*=\s*False|rejectUnauthorized\s*:\s*false|shell\s*=\s*True|dangerouslySetInnerHTML|eval\s*\(|unsafe\s*\{)").unwrap()
    });
    if shortcut_re.is_match(trimmed) && !is_test && !file.ends_with(".md") {
        out.push(SlopFinding {
            rule: "insecure-shortcut".to_string(),
            severity: Severity::High,
            file: file.to_string(),
            line: line_no,
            message: "Unsafe shortcut (TLS bypass, shell=True, eval, or unsafe block)".to_string(),
            snippet: trimmed.chars().take(72).collect(),
        });
    }

    // 5. Non-test panic unwraps in Rust
    if file.ends_with(".rs") && !is_test && trimmed.contains(".unwrap()") && !trimmed.starts_with("//") {
        out.push(SlopFinding {
            rule: "panic-unwrap".to_string(),
            severity: Severity::Medium,
            file: file.to_string(),
            line: line_no,
            message: "Added .unwrap() in non-test Rust code — consider propagating error".to_string(),
            snippet: trimmed.chars().take(72).collect(),
        });
    }
}

fn mask_snippet(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 24 {
        return "[REDACTED]".to_string();
    }
    let prefix: String = chars.iter().take(18).collect();
    format!("{prefix}***REDACTED***")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{DiffHunk, FileStatus};

    #[test]
    fn detects_slop_and_secret() {
        let cf = ChangedFile {
            path: "src/api.py".to_string(),
            old_path: None,
            status: FileStatus::Modified,
            additions: 4,
            deletions: 0,
            is_binary: false,
            hunks: vec![DiffHunk {
                old_start: 1,
                old_count: 1,
                new_start: 1,
                new_count: 4,
                header: "def call()".to_string(),
                added_lines: vec![
                    (10, "    requests.get(url, verify=False)".to_string()),
                    (11, "    except Exception: pass".to_string()),
                    (12, "    # TODO: implement auth".to_string()),
                ],
                removed_lines: vec![],
                raw_lines: vec![],
            }],
        };

        let rep = analyze_slop(&[cf]);
        assert!(rep.slop_score >= 30);
        assert_eq!(rep.high_count, 3);
    }
}

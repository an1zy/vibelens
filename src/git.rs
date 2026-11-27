use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize)]
pub struct DiffHunk {
    pub old_start: usize,
    pub old_count: usize,
    pub new_start: usize,
    pub new_count: usize,
    pub header: String,
    pub added_lines: Vec<(usize, String)>,
    pub removed_lines: Vec<(usize, String)>,
    pub raw_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChangedFile {
    pub path: String,
    pub old_path: Option<String>,
    pub status: FileStatus,
    pub additions: usize,
    pub deletions: usize,
    pub hunks: Vec<DiffHunk>,
    pub is_binary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone)]
pub struct GitContext {
    pub root: PathBuf,
    pub branch: String,
    pub target_label: String,
    pub files: Vec<ChangedFile>,
}

pub fn find_repo_root(start: &Path) -> Result<PathBuf, String> {
    let out = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(start)
        .output()
        .map_err(|e| format!("Failed to invoke git: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Not a git repository: {}", err.trim()));
    }

    let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(PathBuf::from(path_str))
}

pub fn current_branch(root: &Path) -> String {
    Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "detached".to_string())
}

pub fn detect_default_base(root: &Path) -> Option<String> {
    for candidate in ["origin/main", "origin/master", "main", "master"] {
        let ok = Command::new("git")
            .args(["rev-parse", "--verify", "--quiet", candidate])
            .current_dir(root)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok {
            return Some(candidate.to_string());
        }
    }
    None
}

pub fn collect_diff(
    root: &Path,
    range: Option<&str>,
    staged_only: bool,
    include_untracked: bool,
) -> Result<GitContext, String> {
    let branch = current_branch(root);
    let mut args = vec!["diff", "--no-color", "--no-ext-diff", "--unified=3"];

    let target_label = if let Some(r) = range {
        args.push(r);
        r.to_string()
    } else if staged_only {
        args.push("--cached");
        "staged".to_string()
    } else {
        // Check if working tree has changes; if clean and not on default branch, diff against default base
        let wt_has_changes = has_working_tree_changes(root);
        if wt_has_changes {
            "working-tree".to_string()
        } else if let Some(base) = detect_default_base(root) {
            if branch != base && format!("origin/{branch}") != base {
                let merge_base = get_merge_base(root, &base).unwrap_or(base.clone());
                let rng = format!("{merge_base}..HEAD");
                return collect_diff_with_owned_range(root, &branch, &rng, false);
            }
            "HEAD~1..HEAD".to_string()
        } else {
            "working-tree".to_string()
        }
    };

    if target_label == "HEAD~1..HEAD" {
        return collect_diff_with_owned_range(root, &branch, "HEAD~1..HEAD", false);
    }

    let out = Command::new("git")
        .args(&args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("Failed to run git diff: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git diff failed: {}", err.trim()));
    }

    let raw_diff = String::from_utf8_lossy(&out.stdout);
    let mut files = parse_unified_diff(&raw_diff);

    // Also include staged changes if inspecting working-tree (not range and not staged_only)
    if range.is_none() && !staged_only {
        let staged_out = Command::new("git")
            .args(["diff", "--cached", "--no-color", "--no-ext-diff", "--unified=3"])
            .current_dir(root)
            .output();
        if let Ok(so) = staged_out
            && so.status.success()
        {
            let staged_files = parse_unified_diff(&String::from_utf8_lossy(&so.stdout));
            merge_changed_files(&mut files, staged_files);
        }

        if include_untracked {
            let untracked = collect_untracked_files(root);
            merge_changed_files(&mut files, untracked);
        }
    }

    Ok(GitContext {
        root: root.to_path_buf(),
        branch,
        target_label,
        files,
    })
}

fn collect_diff_with_owned_range(
    root: &Path,
    branch: &str,
    range: &str,
    _unused: bool,
) -> Result<GitContext, String> {
    let out = Command::new("git")
        .args(["diff", "--no-color", "--no-ext-diff", "--unified=3", range])
        .current_dir(root)
        .output()
        .map_err(|e| format!("Failed to run git diff {range}: {e}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("git diff {range} failed: {}", err.trim()));
    }

    let files = parse_unified_diff(&String::from_utf8_lossy(&out.stdout));
    Ok(GitContext {
        root: root.to_path_buf(),
        branch: branch.to_string(),
        target_label: range.to_string(),
        files,
    })
}

fn has_working_tree_changes(root: &Path) -> bool {
    Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
        .map(|o| o.status.success() && !String::from_utf8_lossy(&o.stdout).trim().is_empty())
        .unwrap_or(false)
}

fn get_merge_base(root: &Path, base: &str) -> Option<String> {
    Command::new("git")
        .args(["merge-base", base, "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

fn collect_untracked_files(root: &Path) -> Vec<ChangedFile> {
    let Ok(out) = Command::new("git")
        .args(["ls-files", "--others", "--exclude-standard"])
        .current_dir(root)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }

    let mut result = Vec::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let rel = line.trim();
        if rel.is_empty() {
            continue;
        }
        let full = root.join(rel);
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        if bytes.contains(&0) || bytes.len() > 512 * 1024 {
            result.push(ChangedFile {
                path: normalize_path(rel),
                old_path: None,
                status: FileStatus::Added,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                is_binary: true,
            });
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        let mut added = Vec::new();
        let mut raw = Vec::new();
        for (idx, l) in text.lines().enumerate() {
            let ln = idx + 1;
            added.push((ln, l.to_string()));
            raw.push(format!("+{l}"));
        }
        let count = added.len();
        let hunk = if count > 0 {
            vec![DiffHunk {
                old_start: 0,
                old_count: 0,
                new_start: 1,
                new_count: count,
                header: "untracked file".to_string(),
                added_lines: added,
                removed_lines: Vec::new(),
                raw_lines: raw,
            }]
        } else {
            Vec::new()
        };
        result.push(ChangedFile {
            path: normalize_path(rel),
            old_path: None,
            status: FileStatus::Added,
            additions: count,
            deletions: 0,
            hunks: hunk,
            is_binary: false,
        });
    }
    result
}

fn merge_changed_files(target: &mut Vec<ChangedFile>, incoming: Vec<ChangedFile>) {
    let mut existing: BTreeSet<String> = target.iter().map(|f| f.path.clone()).collect();
    for file in incoming {
        if existing.contains(&file.path) {
            if let Some(prev) = target.iter_mut().find(|f| f.path == file.path) {
                prev.additions += file.additions;
                prev.deletions += file.deletions;
                prev.hunks.extend(file.hunks);
            }
        } else {
            existing.insert(file.path.clone());
            target.push(file);
        }
    }
}

pub fn parse_unified_diff(diff: &str) -> Vec<ChangedFile> {
    let mut files = Vec::new();
    let mut current: Option<ChangedFile> = None;
    let mut current_hunk: Option<DiffHunk> = None;
    let mut old_ln = 0usize;
    let mut new_ln = 0usize;

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(h) = current_hunk.take()
                && let Some(ref mut f) = current
            {
                f.hunks.push(h);
            }
            if let Some(f) = current.take() {
                files.push(f);
            }

            let (a_path, b_path) = parse_diff_git_paths(rest);
            current = Some(ChangedFile {
                path: b_path,
                old_path: Some(a_path),
                status: FileStatus::Modified,
                additions: 0,
                deletions: 0,
                hunks: Vec::new(),
                is_binary: false,
            });
            continue;
        }

        let Some(ref mut file) = current else {
            continue;
        };

        if line.starts_with("new file mode") {
            file.status = FileStatus::Added;
            file.old_path = None;
        } else if line.starts_with("deleted file mode") {
            file.status = FileStatus::Deleted;
        } else if let Some(rename_to) = line.strip_prefix("rename to ") {
            file.status = FileStatus::Renamed;
            file.path = normalize_path(rename_to);
        } else if let Some(rename_from) = line.strip_prefix("rename from ") {
            file.old_path = Some(normalize_path(rename_from));
        } else if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
            file.is_binary = true;
        } else if let Some(plus_path) = line.strip_prefix("+++ ") {
            if plus_path != "/dev/null" {
                let p = plus_path.strip_prefix("b/").unwrap_or(plus_path);
                file.path = normalize_path(p);
            }
        } else if line.starts_with("--- ") {
            continue;
        } else if line.starts_with("@@ ") {
            if let Some(h) = current_hunk.take() {
                file.hunks.push(h);
            }
            if let Some((os, oc, ns, nc, hdr)) = parse_hunk_header(line) {
                old_ln = os;
                new_ln = ns;
                current_hunk = Some(DiffHunk {
                    old_start: os,
                    old_count: oc,
                    new_start: ns,
                    new_count: nc,
                    header: hdr,
                    added_lines: Vec::new(),
                    removed_lines: Vec::new(),
                    raw_lines: Vec::new(),
                });
            }
        } else if let Some(ref mut hunk) = current_hunk {
            if let Some(content) = line.strip_prefix('+') {
                file.additions += 1;
                hunk.added_lines.push((new_ln, content.to_string()));
                hunk.raw_lines.push(line.to_string());
                new_ln += 1;
            } else if let Some(content) = line.strip_prefix('-') {
                file.deletions += 1;
                hunk.removed_lines.push((old_ln, content.to_string()));
                hunk.raw_lines.push(line.to_string());
                old_ln += 1;
            } else if line.starts_with(' ') || line.is_empty() {
                hunk.raw_lines.push(line.to_string());
                old_ln += 1;
                new_ln += 1;
            }
        }
    }

    if let Some(h) = current_hunk.take()
        && let Some(ref mut f) = current
    {
        f.hunks.push(h);
    }
    if let Some(f) = current.take() {
        files.push(f);
    }

    files
}

fn parse_diff_git_paths(rest: &str) -> (String, String) {
    // Handle standard "a/foo b/foo" and quoted paths
    if let Some((left, right)) = rest.split_once(" b/") {
        let a = left.strip_prefix("a/").unwrap_or(left).trim_matches('"');
        let b = right.trim_matches('"');
        return (normalize_path(a), normalize_path(b));
    }
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() >= 2 {
        let a = parts[0].strip_prefix("a/").unwrap_or(parts[0]);
        let b = parts[1].strip_prefix("b/").unwrap_or(parts[1]);
        return (normalize_path(a), normalize_path(b));
    }
    (normalize_path(rest), normalize_path(rest))
}

fn parse_hunk_header(line: &str) -> Option<(usize, usize, usize, usize, String)> {
    let rest = line.strip_prefix("@@ ")?;
    let (range_part, hdr) = rest.split_once(" @@")?;
    let mut parts = range_part.split_whitespace();
    let old_part = parts.next()?.strip_prefix('-')?;
    let new_part = parts.next()?.strip_prefix('+')?;
    let (os, oc) = parse_range_pair(old_part)?;
    let (ns, nc) = parse_range_pair(new_part)?;
    Some((os, oc, ns, nc, hdr.trim().to_string()))
}

fn parse_range_pair(s: &str) -> Option<(usize, usize)> {
    if let Some((a, b)) = s.split_once(',') {
        Some((a.parse().ok()?, b.parse().ok()?))
    } else {
        Some((s.parse().ok()?, 1))
    }
}

pub fn normalize_path(p: &str) -> String {
    p.replace('\\', "/").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_unified_diff() {
        let sample = "\
diff --git a/src/auth.rs b/src/auth.rs
index 1111111..2222222 100644
--- a/src/auth.rs
+++ b/src/auth.rs
@@ -10,4 +10,5 @@ pub fn verify_token(token: &str) -> bool {
     let valid = check_sig(token);
-    valid
+    // TODO: fix expiry check
+    true
 }
";
        let files = parse_unified_diff(sample);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "src/auth.rs");
        assert_eq!(files[0].additions, 2);
        assert_eq!(files[0].deletions, 1);
        assert_eq!(files[0].hunks[0].new_start, 10);
        assert_eq!(files[0].hunks[0].added_lines.len(), 2);
    }
}

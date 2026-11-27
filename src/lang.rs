use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Language {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
    CSharp,
    Java,
    CCpp,
    Unknown,
}

impl Language {
    pub fn from_path(path: &str) -> Self {
        let lower = path.to_lowercase();
        if lower.ends_with(".rs") {
            Self::Rust
        } else if lower.ends_with(".ts") || lower.ends_with(".tsx") || lower.ends_with(".mts") {
            Self::TypeScript
        } else if lower.ends_with(".js") || lower.ends_with(".jsx") || lower.ends_with(".mjs") || lower.ends_with(".cjs") {
            Self::JavaScript
        } else if lower.ends_with(".py") || lower.ends_with(".pyi") {
            Self::Python
        } else if lower.ends_with(".go") {
            Self::Go
        } else if lower.ends_with(".cs") {
            Self::CSharp
        } else if lower.ends_with(".java") {
            Self::Java
        } else if lower.ends_with(".c") || lower.ends_with(".h") || lower.ends_with(".cpp") || lower.ends_with(".hpp") || lower.ends_with(".cc") {
            Self::CCpp
        } else {
            Self::Unknown
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::TypeScript => "TypeScript",
            Self::JavaScript => "JavaScript",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::CSharp => "C#",
            Self::Java => "Java",
            Self::CCpp => "C/C++",
            Self::Unknown => "Other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum SymbolKind {
    Function,
    TypeOrClass,
    Endpoint,
    Test,
}

impl SymbolKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Function => "fn",
            Self::TypeOrClass => "type",
            Self::Endpoint => "route",
            Self::Test => "test",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CodeSymbol {
    pub id: String,
    pub name: String,
    pub file: String,
    pub kind: SymbolKind,
    pub start_line: usize,
    pub end_line: usize,
    pub is_exported: bool,
    pub references: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedFile {
    pub path: String,
    pub symbols: Vec<CodeSymbol>,
    pub all_identifiers: HashSet<String>,
}

pub fn is_test_path(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.contains("/tests/")
        || lower.contains("/test/")
        || lower.contains("__tests__")
        || lower.ends_with("_test.go")
        || lower.ends_with("_test.rs")
        || lower.ends_with(".test.ts")
        || lower.ends_with(".test.tsx")
        || lower.ends_with(".spec.ts")
        || lower.ends_with(".test.js")
        || lower.ends_with(".spec.js")
        || lower.starts_with("tests/")
        || lower.rsplit('/').next().is_some_and(|f| f.starts_with("test_"))
}

pub fn parse_source_file(path: &str, content: &str) -> ParsedFile {
    let language = Language::from_path(path);
    let is_test_file = is_test_path(path);
    let lines: Vec<&str> = content.lines().collect();

    let mut symbols = match language {
        Language::Python => extract_python_symbols(path, &lines, is_test_file),
        Language::Rust => extract_brace_symbols(path, &lines, language, is_test_file),
        Language::TypeScript | Language::JavaScript => {
            extract_brace_symbols(path, &lines, language, is_test_file)
        }
        Language::Go => extract_brace_symbols(path, &lines, language, is_test_file),
        Language::CSharp | Language::Java | Language::CCpp => {
            extract_brace_symbols(path, &lines, language, is_test_file)
        }
        Language::Unknown => Vec::new(),
    };

    // Populate outgoing identifier references inside each symbol body
    let all_identifiers = collect_identifiers(content);
    for sym in &mut symbols {
        let start_idx = sym.start_line.saturating_sub(1);
        let end_idx = sym.end_line.min(lines.len());
        if start_idx < end_idx {
            let body = lines[start_idx..end_idx].join("\n");
            let mut refs: Vec<String> = collect_identifiers(&body)
                .into_iter()
                .filter(|id| id != &sym.name && !is_common_keyword(id))
                .collect();
            refs.sort();
            sym.references = refs;
        }
    }

    ParsedFile {
        path: path.to_string(),
        symbols,
        all_identifiers,
    }
}

fn extract_python_symbols(path: &str, lines: &[&str], is_test_file: bool) -> Vec<CodeSymbol> {
    static PY_DEF: OnceLock<Regex> = OnceLock::new();
    let re = PY_DEF.get_or_init(|| {
        Regex::new(r"^(\s*)(?:async\s+)?(def|class)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap()
    });

    let mut raw: Vec<(usize, usize, SymbolKind, String, bool)> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if let Some(caps) = re.captures(line) {
            let indent = caps[1].len();
            let kw = &caps[2];
            let name = caps[3].to_string();
            let prev_decorator = idx > 0
                && lines[idx.saturating_sub(3)..idx]
                    .iter()
                    .any(|l| {
                        let t = l.trim();
                        t.starts_with("@app.")
                            || t.starts_with("@router.")
                            || t.starts_with("@bp.")
                            || t.starts_with("@api.")
                    });

            let kind = if prev_decorator {
                SymbolKind::Endpoint
            } else if is_test_file || name.starts_with("test_") {
                SymbolKind::Test
            } else if kw == "class" {
                SymbolKind::TypeOrClass
            } else {
                SymbolKind::Function
            };

            let is_exported = !name.starts_with('_');
            raw.push((idx + 1, indent, kind, name, is_exported));
        }
    }

    let mut symbols = Vec::with_capacity(raw.len());
    for i in 0..raw.len() {
        let (start_line, indent, kind, ref name, is_exported) = raw[i];
        let mut end_line = lines.len();
        for next in raw.iter().skip(i + 1) {
            if next.1 <= indent {
                end_line = next.0.saturating_sub(1);
                break;
            }
        }
        // Trim trailing blank lines
        while end_line > start_line && lines.get(end_line - 1).is_some_and(|l| l.trim().is_empty())
        {
            end_line -= 1;
        }
        symbols.push(CodeSymbol {
            id: format!("{path}::{name}:{start_line}"),
            name: name.clone(),
            file: path.to_string(),
            kind,
            start_line,
            end_line,
            is_exported,
            references: Vec::new(),
        });
    }
    symbols
}

fn extract_brace_symbols(
    path: &str,
    lines: &[&str],
    lang: Language,
    is_test_file: bool,
) -> Vec<CodeSymbol> {
    let mut symbols = Vec::new();
    let mut brace_depth: i32 = 0;

    for (idx, raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        let line_no = idx + 1;

        if trimmed.is_empty()
            || trimmed.starts_with("//")
            || trimmed.starts_with("/*")
            || trimmed.starts_with('*')
        {
            brace_depth += count_brace_delta(trimmed);
            continue;
        }

        if let Some((name, kind, is_exported)) = match_brace_decl(trimmed, lang, is_test_file, idx, lines)
        {
            // Find matching closing brace starting from this line
            let end_line = find_closing_brace_line(lines, idx);
            symbols.push(CodeSymbol {
                id: format!("{path}::{name}:{line_no}"),
                name,
                file: path.to_string(),
                kind,
                start_line: line_no,
                end_line,
                is_exported,
                references: Vec::new(),
            });
        }

        let _ = brace_depth;
        brace_depth += count_brace_delta(trimmed);
    }

    symbols
}

fn match_brace_decl(
    trimmed: &str,
    lang: Language,
    is_test_file: bool,
    idx: usize,
    lines: &[&str],
) -> Option<(String, SymbolKind, bool)> {
    static RS_FN: OnceLock<Regex> = OnceLock::new();
    static RS_TYPE: OnceLock<Regex> = OnceLock::new();
    static TS_FN: OnceLock<Regex> = OnceLock::new();
    static TS_ARROW: OnceLock<Regex> = OnceLock::new();
    static TS_CLASS: OnceLock<Regex> = OnceLock::new();
    static GO_FN: OnceLock<Regex> = OnceLock::new();
    static GO_TYPE: OnceLock<Regex> = OnceLock::new();
    static ROUTE_RE: OnceLock<Regex> = OnceLock::new();

    match lang {
        Language::Rust => {
            let fn_re = RS_FN.get_or_init(|| {
                Regex::new(r"^(pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap()
            });
            if let Some(c) = fn_re.captures(trimmed) {
                let name = c[2].to_string();
                let is_pub = c.get(1).is_some();
                let has_test_attr = idx > 0
                    && lines[idx.saturating_sub(2)..idx]
                        .iter()
                        .any(|l| l.contains("#[test]") || l.contains("::test]"));
                let kind = if is_test_file || has_test_attr {
                    SymbolKind::Test
                } else {
                    SymbolKind::Function
                };
                return Some((name, kind, is_pub));
            }
            let ty_re = RS_TYPE.get_or_init(|| {
                Regex::new(r"^(pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|impl)\s+([A-Za-z_][A-Za-z0-9_]*)").unwrap()
            });
            if let Some(c) = ty_re.captures(trimmed) {
                return Some((c[2].to_string(), SymbolKind::TypeOrClass, c.get(1).is_some()));
            }
            None
        }
        Language::TypeScript | Language::JavaScript => {
            let route_re = ROUTE_RE.get_or_init(|| {
                Regex::new(r"^(?:app|router|server)\.(get|post|put|patch|delete)\s*\(\s*['\x22]([^'\x22]+)['\x22]").unwrap()
            });
            if let Some(c) = route_re.captures(trimmed) {
                let route_name = format!("{} {}", c[1].to_uppercase(), &c[2]);
                return Some((route_name, SymbolKind::Endpoint, true));
            }
            let fn_re = TS_FN.get_or_init(|| {
                Regex::new(r"^(export\s+(?:default\s+)?)?(?:async\s+)?function\s+([A-Za-z_$][A-Za-z0-9_$]*)").unwrap()
            });
            if let Some(c) = fn_re.captures(trimmed) {
                let name = c[2].to_string();
                let kind = if is_test_file { SymbolKind::Test } else { SymbolKind::Function };
                return Some((name, kind, c.get(1).is_some()));
            }
            let arrow_re = TS_ARROW.get_or_init(|| {
                Regex::new(r"^(export\s+)?(?:const|let)\s+([A-Za-z_$][A-Za-z0-9_$]*)\s*=\s*(?:async\s*)?(?:\([^)]*\)|[A-Za-z_$][A-Za-z0-9_$]*)\s*(?::[^=]+)?=>").unwrap()
            });
            if let Some(c) = arrow_re.captures(trimmed) {
                let name = c[2].to_string();
                let kind = if is_test_file { SymbolKind::Test } else { SymbolKind::Function };
                return Some((name, kind, c.get(1).is_some()));
            }
            let cls_re = TS_CLASS.get_or_init(|| {
                Regex::new(r"^(export\s+(?:default\s+)?)?(?:abstract\s+)?(?:class|interface|type)\s+([A-Za-z_$][A-Za-z0-9_$]*)").unwrap()
            });
            if let Some(c) = cls_re.captures(trimmed) {
                return Some((c[2].to_string(), SymbolKind::TypeOrClass, c.get(1).is_some()));
            }
            None
        }
        Language::Go => {
            let fn_re = GO_FN.get_or_init(|| {
                Regex::new(r"^func\s+(?:\([^)]*\)\s*)?([A-Za-z_][A-Za-z0-9_]*)\s*\(").unwrap()
            });
            if let Some(c) = fn_re.captures(trimmed) {
                let name = c[1].to_string();
                let exported = name.chars().next().is_some_and(|ch| ch.is_uppercase());
                let kind = if is_test_file || name.starts_with("Test") {
                    SymbolKind::Test
                } else {
                    SymbolKind::Function
                };
                return Some((name, kind, exported));
            }
            let ty_re = GO_TYPE.get_or_init(|| {
                Regex::new(r"^type\s+([A-Za-z_][A-Za-z0-9_]*)\s+(?:struct|interface)\b").unwrap()
            });
            if let Some(c) = ty_re.captures(trimmed) {
                let name = c[1].to_string();
                let exported = name.chars().next().is_some_and(|ch| ch.is_uppercase());
                return Some((name, SymbolKind::TypeOrClass, exported));
            }
            None
        }
        Language::Java | Language::CSharp => {
            static JVM_DECL: OnceLock<Regex> = OnceLock::new();
            let re = JVM_DECL.get_or_init(|| {
                Regex::new(r"^(public|private|protected|internal)?\s*(?:static\s+|async\s+|final\s+|override\s+)*(?:class|interface|record|enum|[A-Za-z_][A-Za-z0-9_<>\[\]]*)\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?:\(|[{:])").unwrap()
            });
            if let Some(c) = re.captures(trimmed) {
                let name = c[2].to_string();
                if matches!(name.as_str(), "if" | "for" | "while" | "switch" | "catch" | "return") {
                    return None;
                }
                let is_type = trimmed.contains("class ") || trimmed.contains("interface ") || trimmed.contains("enum ");
                let exported = c.get(1).is_some_and(|m| m.as_str() == "public");
                let kind = if is_test_file {
                    SymbolKind::Test
                } else if is_type {
                    SymbolKind::TypeOrClass
                } else {
                    SymbolKind::Function
                };
                return Some((name, kind, exported));
            }
            None
        }
        Language::CCpp => {
            static C_FN: OnceLock<Regex> = OnceLock::new();
            let re = C_FN.get_or_init(|| {
                Regex::new(r"^(?:static\s+|inline\s+)?(?:struct|class|enum|[A-Za-z_][A-Za-z0-9_:*&<> ]+)\s+([A-Za-z_][A-Za-z0-9_]*)\s*\([^;]*$").unwrap()
            });
            if let Some(c) = re.captures(trimmed) {
                let name = c[1].to_string();
                if matches!(name.as_str(), "if" | "for" | "while" | "switch" | "return") {
                    return None;
                }
                return Some((name, SymbolKind::Function, !trimmed.starts_with("static ")));
            }
            None
        }
        Language::Python | Language::Unknown => None,
    }
}

fn find_closing_brace_line(lines: &[&str], start_idx: usize) -> usize {
    let mut depth = 0i32;
    let mut saw_open = false;
    let limit = (start_idx + 400).min(lines.len());
    for (offset, line) in lines[start_idx..limit].iter().enumerate() {
        let mut in_str: Option<char> = None;
        let mut prev_bs = false;
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let ch = chars[i];
            if let Some(q) = in_str {
                if prev_bs {
                    prev_bs = false;
                } else if ch == '\\' {
                    prev_bs = true;
                } else if ch == q {
                    in_str = None;
                }
            } else {
                if ch == '/' && chars.get(i + 1) == Some(&'/') {
                    break;
                }
                if ch == '"' || ch == '\'' || ch == '`' {
                    in_str = Some(ch);
                } else if ch == '{' {
                    depth += 1;
                    saw_open = true;
                } else if ch == '}' {
                    depth -= 1;
                    if saw_open && depth <= 0 {
                        return start_idx + offset + 1;
                    }
                }
            }
            i += 1;
        }
        if !saw_open && line.trim_end().ends_with(';') {
            return start_idx + offset + 1;
        }
    }
    start_idx + 1
}

fn count_brace_delta(s: &str) -> i32 {
    let mut delta = 0;
    for ch in s.chars() {
        if ch == '{' {
            delta += 1;
        } else if ch == '}' {
            delta -= 1;
        }
    }
    delta
}

pub fn collect_identifiers(text: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            current.push(ch);
        } else if !current.is_empty() {
            if current.len() >= 3
                && current.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && !is_common_keyword(&current)
            {
                out.insert(current.clone());
            }
            current.clear();
        }
    }
    if !current.is_empty()
        && current.len() >= 3
        && current.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && !is_common_keyword(&current)
    {
        out.insert(current);
    }
    out
}

fn is_common_keyword(id: &str) -> bool {
    matches!(
        id,
        "self" | "Self" | "this" | "true" | "false" | "null" | "None" | "Some" | "Result"
            | "Option" | "String" | "str" | "bool" | "usize" | "i32" | "u32" | "i64" | "u64"
            | "f64" | "pub" | "let" | "mut" | "const" | "var" | "async" | "await" | "return"
            | "for" | "while" | "loop" | "match" | "else" | "elif" | "from" | "import"
            | "export" | "default" | "class" | "struct" | "enum" | "trait" | "impl" | "def"
            | "func" | "function" | "interface" | "type" | "void" | "int" | "float" | "new"
            | "try" | "catch" | "except" | "finally" | "throw" | "raise" | "with" | "pass"
            | "break" | "continue" | "use" | "mod" | "crate" | "super" | "package" | "public"
            | "private" | "protected" | "static" | "err" | "error" | "data" | "value" | "item"
            | "args" | "kwargs" | "len" | "push" | "pop" | "get" | "set" | "map" | "filter"
            | "clone" | "unwrap" | "expect" | "print" | "println" | "console" | "log"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_rust_and_python_symbols() {
        let rs = "pub fn verify_jwt(tok: &str) -> bool {\n    check_sig(tok)\n}\nfn check_sig(s: &str) -> bool { true }\n";
        let parsed = parse_source_file("src/auth.rs", rs);
        assert_eq!(parsed.symbols.len(), 2);
        assert_eq!(parsed.symbols[0].name, "verify_jwt");
        assert!(parsed.symbols[0].is_exported);
        assert!(parsed.symbols[0].references.contains(&"check_sig".to_string()));

        let py = "def process_order(user_id):\n    return validate_user(user_id)\n\ndef test_order():\n    assert True\n";
        let parsed_py = parse_source_file("app/orders.py", py);
        assert_eq!(parsed_py.symbols.len(), 2);
        assert_eq!(parsed_py.symbols[0].kind, SymbolKind::Function);
        assert_eq!(parsed_py.symbols[1].kind, SymbolKind::Test);
    }
}

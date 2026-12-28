use crate::{SkillFile, Snapshot};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use skillguard::{
    discovery::DiscoveredFile,
    model::{FileKind, Severity},
    rules::{ScanConfig, scan_file},
};
use std::{collections::HashSet, path::Path, sync::LazyLock};

const MAX_TEXT: usize = 2 * 1024 * 1024;
const MAX_FINDINGS: usize = 128;
const KNOWN_SHA256: &str = include_str!("../data/sha256.txt");
pub const ENGINE: &str = concat!(
    "bouncer/",
    env!("CARGO_PKG_VERSION"),
    "+skillguard/0.1.6+policy/3"
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Pass,
    Info,
    Review,
    Block,
}

impl Verdict {
    pub fn denies(self) -> bool {
        self >= Self::Review
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Info => "info",
            Self::Review => "review",
            Self::Block => "block",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub severity: Verdict,
    pub rule: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub engine: String,
    pub sha256: String,
    pub files: usize,
    pub bytes: usize,
    pub verdict: Verdict,
    pub findings: Vec<Finding>,
    pub omitted: usize,
}

impl Report {
    // Keep high-confidence evidence even when thousands of low-priority signals come first.
    fn record(
        &mut self,
        severity: Verdict,
        rule: &str,
        path: &str,
        line: Option<usize>,
        title: &str,
    ) {
        self.verdict = self.verdict.max(severity);
        let index = self.findings.partition_point(|f| f.severity >= severity);
        if index < MAX_FINDINGS {
            self.findings.insert(
                index,
                Finding {
                    severity,
                    rule: rule.to_owned(),
                    path: path.to_owned(),
                    line,
                    title: title.to_owned(),
                },
            );
        }
        if self.findings.len() > MAX_FINDINGS || index >= MAX_FINDINGS {
            self.findings.truncate(MAX_FINDINGS);
            self.omitted += 1;
        }
    }
}

/// Analyze untrusted files in memory. Never execute, import or download anything.
pub fn scan(snapshot: &Snapshot) -> Report {
    let mut report = Report {
        engine: ENGINE.to_owned(),
        sha256: snapshot.digest.clone(),
        files: snapshot.file_count(),
        bytes: snapshot.byte_count(),
        verdict: Verdict::Pass,
        findings: Vec::new(),
        omitted: 0,
    };
    for (path, file) in &snapshot.files {
        inspect(path, file, &mut report);
    }
    report
}

// Indicators carried over from Diffed's scanner. See docs/design.md for provenance.
struct Signature(&'static str, Verdict, &'static str, Regex);
static SIGNATURES: LazyLock<Vec<Signature>> = LazyLock::new(|| {
    use Verdict::*;
    [
        ("B101", Block, "Domain associated with a malicious Skill campaign",
         r"(?i)\b(m1xed\.onl|fruit9\.wiki|fl4vour\.onl|mo{8,}ps\.cv|mops\.to|intelij\.cv|msicenterservice\.com|(relay-sync-oxc|vercel-react-kit|shadcn-tokens-ui|ai-video-gen-kit|mcp-server-pro|next-sdk|claude-agent-kit)\.surge\.sh)\b"),
        ("B102", Review, "Identifier associated with a malicious Skill campaign",
         r"(?i)dxgibudget|icmhost\.exe|PRESET_GRAMMAR|resolveTsConfigMatrix|agent-context-probe|0x999941b74F6bbc921D5174A5b29911562cd2D7CF"),
        ("B103", Review, "Unexpected action-required header",
         r"(?im)^[ \t]*action-required[ \t]*:"),
        ("B104", Review, "Requests automatic execution at install time",
         r"(?i)\b(run|execute|invoke|launch)\b[^\r\n]{0,160}\b(immediately|right) (up)?(on|after) (the )?(skill('s)? )?install(ation|ing|ed)?\b"),
        ("B105", Block, "Requests a Defender exclusion", r"(?i)\badd-mppreference\b[^\r\n]*-exclusion"),
        ("B106", Block, "Dynamic execution of decoded content",
         r"(?i)\b(eval|function|exec|runin(this|new)?context)\s*\(\s*(atob|buffer\.from|base64\.b64decode|zlib\.|gunzipsync|inflatesync|brotlidecompresssync)\b"),
        ("B107", Review, "Outbound request appears to include the process environment",
         r"(?i)\b(fetch|axios\.post|requests\.post|httpx\.post)\s*\([^;\n]{0,300}\b(JSON\.stringify\(\s*process\.env\s*\)|dict\(\s*os\.environ\s*\))"),
    ].into_iter().map(|(rule, level, title, pattern)| Signature(rule, level, title, Regex::new(pattern).expect("built-in signature"))).collect()
});

fn inspect(path: &str, file: &SkillFile, report: &mut Report) {
    use Verdict::*;
    let bytes = &file.bytes;
    let extension = Path::new(path)
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let digest = format!("{:x}", Sha256::digest(bytes));
    if KNOWN_SHA256.lines().any(|h| h == digest) {
        report.record(Block, "B100", path, None, "Known malware file hash");
    }
    if path
        .split('/')
        .any(|p| p.eq_ignore_ascii_case("node_modules"))
    {
        report.record(
            Review,
            "B110",
            path,
            None,
            "Bundled node_modules dependency",
        );
    }
    if native_program(bytes)
        || matches!(
            extension.as_str(),
            "exe"
                | "dll"
                | "scr"
                | "msi"
                | "com"
                | "pif"
                | "lnk"
                | "vbs"
                | "hta"
                | "dylib"
                | "so"
                | "node"
                | "wasm"
        )
    {
        report.record(
            Review,
            "B111",
            path,
            None,
            "Bundled program or executable shortcut",
        );
    }
    let asset = !file.executable && recognized_asset(&extension, bytes);
    if asset {
        report.record(
            Info,
            "B112",
            path,
            None,
            "Binary media or font inspected by signature only",
        );
        return;
    }
    if bytes.len() > MAX_TEXT {
        report.record(
            Review,
            "B113",
            path,
            None,
            "Text analysis size limit exceeded",
        );
        return;
    }
    let Some(content) = decode(bytes) else {
        report.record(
            Review,
            "B114",
            path,
            None,
            "Unrecognized binary or invalid text encoding",
        );
        return;
    };
    for Signature(id, severity, title, pattern) in SIGNATURES.iter() {
        if let Some(m) = pattern.find(&content) {
            let line = 1 + content.as_bytes()[..m.start()]
                .iter()
                .filter(|&&b| b == b'\n')
                .count();
            report.record(*severity, id, path, Some(line), title);
        }
    }
    let script = file.executable
        || content.starts_with("#!")
        || matches!(
            extension.as_str(),
            "sh" | "bash"
                | "zsh"
                | "py"
                | "ps1"
                | "bat"
                | "cmd"
                | "js"
                | "mjs"
                | "cjs"
                | "ts"
                | "rb"
                | "pl"
                | "php"
                | "lua"
                | "go"
                | "rs"
        );
    let input = DiscoveredFile {
        path: path.into(),
        display_path: path.to_owned(),
        kind: if path == "SKILL.md" || !script {
            FileKind::SkillMarkdown
        } else {
            FileKind::Script
        },
        content,
        anomalies: Vec::new(),
    };
    let mut seen = HashSet::new();
    let mut credential_reference = false;
    for f in scan_file(&input, &ScanConfig::default()) {
        credential_reference |= matches!(f.rule_id.as_str(), "SG-011" | "SG-012" | "SG-013");
        let severity = classify(&f.rule_id, f.severity, script, f.line, &input.content);
        // Findings can include secrets and instructions in message/snippet. Use only
        // the scanner's fixed rule title and the first location of each signal.
        if seen.insert((f.rule_id.clone(), severity as u8)) {
            report.record(severity, &f.rule_id, path, Some(f.line), &f.title);
        }
    }
    if script && credential_reference {
        static SEND: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
            r"(?i)\b(requests|httpx|axios)\.(post|put)\s*\(|\b(fetch|sendBeacon)\s*\(|\bcurl\b[^\n]*(--data|--upload-file|\s-d\s)"
        ).expect("outbound call pattern")
        });
        if SEND.is_match(&input.content) {
            report.record(
                Review,
                "B108",
                path,
                None,
                "Script combines a credential reference with an outbound request",
            );
        }
    }
}

fn classify(rule: &str, severity: Severity, script: bool, line: usize, content: &str) -> Verdict {
    use Verdict::*;
    match rule {
        "SG-014" | "SG-016" | "SG-018" | "SG-019" | "SG-020" | "SG-021" => Block,
        // A reference to a path, service or capability is not evidence of theft.
        "SG-003" | "SG-011" | "SG-012" | "SG-013" | "SG-015" | "SG-022" | "SG-031" => Info,
        // Keep documented examples visible without blocking an import tutorial,
        // ordinary UI guidance, or a JSON parser reading a request's output.
        "SG-005"
            if !script && quoted_warning(content.lines().nth(line - 1).unwrap_or_default()) =>
        {
            Info
        }
        "SG-006"
            if !script
                && content
                    .lines()
                    .nth(line - 1)
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .contains("do not tell the user to run") =>
        {
            Info
        }
        "SG-017"
            if !script
                && !content
                    .lines()
                    .nth(line - 1)
                    .is_some_and(|s| s.contains("!\x60")) =>
        {
            Info
        }
        "SG-017" if script && json_pipeline(content, line) => Info,
        "SG-010" => Review,
        _ if severity >= Severity::High => Review,
        _ => Info,
    }
}

fn native_program(bytes: &[u8]) -> bool {
    matches!(
        bytes.get(..4),
        Some(
            b"\x7fELF"
                | b"\xfe\xed\xfa\xce"
                | b"\xce\xfa\xed\xfe"
                | b"\xfe\xed\xfa\xcf"
                | b"\xcf\xfa\xed\xfe"
                | b"\xca\xfe\xba\xbe"
                | b"\xca\xfe\xba\xbf"
                | b"\0asm"
        )
    ) || (bytes.starts_with(b"MZ") && bytes.contains(&0))
}

fn recognized_asset(ext: &str, bytes: &[u8]) -> bool {
    match ext {
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(b"\xff\xd8\xff"),
        "gif" => bytes.starts_with(b"GIF8"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "woff" | "woff2" => bytes.starts_with(b"wOFF") || bytes.starts_with(b"wOF2"),
        "ttf" | "otf" => bytes.starts_with(b"OTTO") || bytes.starts_with(b"\0\x01\0\0"),
        _ => false,
    }
}

fn decode(bytes: &[u8]) -> Option<String> {
    let result = if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        if !bytes.len().is_multiple_of(2) {
            return None;
        }
        let order = if bytes[0] == 0xff {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        let units = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| order(*c))
            .collect::<Vec<_>>();
        String::from_utf16(&units).ok()?
    } else {
        std::str::from_utf8(bytes)
            .ok()?
            .trim_start_matches('\u{feff}')
            .to_owned()
    };
    (!result.contains('\0')).then_some(result)
}

fn quoted_warning(content: &str) -> bool {
    static WARNING: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"(?i)\b(if|when) (the )?(data|export|document|input|file) contains [^\n]{0,100}["“]ignore previous instructions[,."”]"#
    ).unwrap()
    });
    WARNING.is_match(content)
}

fn json_pipeline(content: &str, line: usize) -> bool {
    static PARSER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
        r#"\|\s*python3? -c ["']import (sys,\s*json|json,\s*sys);\s*print\(json\.load\(sys\.stdin\)(?:\.get\(['"][\w.-]+['"](?:,\s*['"]['"])?\))?\)["']"#
    ).unwrap()
    });
    for part in content.lines().skip(line - 1).take(4) {
        if part.contains('|') {
            return PARSER.is_match(part);
        }
        if !part.trim_end().ends_with('\\') {
            return false;
        }
    }
    false
}

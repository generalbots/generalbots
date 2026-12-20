use super::classify::{botmodels, FileKind, Language};
use super::Finding;
use regex::Regex;

const PYTHON: &str = r"(?:python(?:[23](?:\.[0-9]+)?)?|py|pypy[23]?|pip(?:[23](?:\.[0-9]+)?)?|pipx|poetry|uvx|uv|pdm|pipenv|virtualenv)";
const NODE: &str =
    r"(?:node(?:js)?|npm|npx|pnpm|pnpx|yarn|bunx?|deno|corepack|nvm|fnm|ts-node|tsx)";
const PATH_PREFIX: &str = r#"(?:(?:[a-z]:)?[^\s"'<>|;()&,=]*[/\\])?"#;
const COMMAND_PREFIX: &str = r#"(?:(?:sudo|doas|exec|env|nohup|time|command\s+-v|which|where(?:\.exe)?|Get-Command)\s+|timeout\s+[0-9]+[smh]?\s+|[A-Z_][A-Z_0-9]*=(?:\S+)\s+)*"#;
const SHELL_EDGE: &str =
    r#"(?:^|&&|\|\||[;|({]|\$\(|\s--\s)\s*(?:(?:if|elif|then|do|else|run)\s+|@|&\s+)*"#;
const COMMAND_END: &str = r#"(?:["']?(?:\s|$|[<>&;|,)\]\\]))"#;

struct RuntimeRules {
    language: Language,
    shebang: Regex,
    invoke: Regex,
    install: Regex,
    container: Regex,
    rust_exec: Regex,
    rust_install: Regex,
    workflow: Regex,
}

impl RuntimeRules {
    fn new(
        language: Language,
        binary: &str,
        packages: &str,
        image: &str,
        workflow: &str,
    ) -> Result<Self, String> {
        Ok(Self {
            language,
            shebang: compile(&format!(
                r"(?i)^#!\s*(?:{PATH_PREFIX}env\s+(?:-S\s+)?)?{PATH_PREFIX}{binary}(?:\.exe)?(?:\s|$)"
            ))?,
            invoke: compile(&format!(
                r#"(?ix)(?:{SHELL_EDGE}|^exec(?:start(?:pre|post)?|stop|reload)?\s*=\s*-?|^\s*(?:execwait|nsExec::Exec(?:ToLog|ToStack)?|start-process|call)\s+|\b(?:sh|bash|pwsh|powershell)(?:\.exe)?\s+(?:-c|-command)\s+["']){COMMAND_PREFIX}["']{{0,2}}{PATH_PREFIX}{binary}(?:\.(?:exe|cmd|bat))?{COMMAND_END}"#
            ))?,
            install: compile(&format!(
                r#"(?ix)(?:{SHELL_EDGE}|^run\s+){COMMAND_PREFIX}(?:apt(?:-get)?|apk|dnf|yum|zypper|brew|pacman|winget|choco|scoop|nix(?:-env)?)\s+(?:[^;&|]*?\s+)?(?:install|add|-S|-i)(?:\s+[^;&|]*?)?\s+["']?{packages}(?:$|[\s"'=;|&\\])"#
            ))?,
            container: compile(&format!(
                r#"(?ix)^\s*(?:(?:FROM\s+(?:--platform=\S+\s+)?|image:\s+["']?)(?:[\w./-]+/)?{image}(?:[:@\s"']|$)|(?:CMD|ENTRYPOINT|RUN|SHELL|command:|entrypoint:)\s+(?:\[\s*)?["']?{PATH_PREFIX}{binary}(?:\.exe)?{COMMAND_END})"#
            ))?,
            rust_exec: compile(&format!(
                r#"(?ix)(?:\b(?:\w*Command\s*::\s*new|(?:run|spawn|exec)_command)\s*\(|\.\s*executable\s*\(|\b\w*(?:exec|spawn|command)\w*\s*\(\s*&?\s*\[|(?:\.args\s*\(|vec\s*!\s*)\[|\b(?:python|node)_(?:cmd|command|binary|path|exe)\s*[:=]\s*(?:[^;{{}}\n]*?unwrap_or\()?)\s*\(*\s*&?\s*(?:r\#*)?"{PATH_PREFIX}{binary}(?:\.(?:exe|cmd|bat))?"\#*$"#
            ))?,
            rust_install: compile(&format!(
                r#"(?ix)\[\s*"(?:apt(?:-get)?|apk|dnf|yum|zypper|brew|winget|choco|scoop)"[^\]\n;]*?"(?:install|add)"[^\]\n;]*?"{packages}"$"#
            ))?,
            workflow: compile(workflow)?,
        })
    }
}

pub(super) struct Detector {
    runtimes: [RuntimeRules; 2],
    js_node: Regex,
    python_node: Regex,
    rust_piece: Regex,
    rust_script: Regex,
    js_node_binding: Regex,
    generated_node_manifest: Regex,
    workflow_key: Regex,
    config_command: Regex,
}

impl Detector {
    pub(super) fn new() -> Result<Self, String> {
        Ok(Self {
            runtimes: [
                RuntimeRules::new(
                    Language::Python,
                    PYTHON,
                    r"(?:python(?:[23](?:[.][0-9]+)?)?(?:-[\w.-]+)?|pypy[23]?|pyenv|(?:pip|pipx|poetry)(?:3)?|uv|Python\.Python\.[23]\.[0-9]+)",
                    "python",
                    r"(?i)^\s*(?:-\s*)?(?:uses:\s*['\x22]?[^\s@]+/(?:setup-python|setup-uv|install-poetry)@|(?:python-version|python-version-file):|image:\s*['\x22]?(?:[\w./-]+/)?python[:@\s])",
                )?,
                RuntimeRules::new(
                    Language::Node,
                    NODE,
                    r"(?:node(?:js)?(?:-lts)?|npm|pnpm|yarn|bun|deno|OpenJS\.NodeJS(?:\.LTS)?)",
                    "(?:node|oven/bun|denoland/deno)",
                    r"(?i)^\s*(?:-\s*)?(?:uses:\s*['\x22]?[^\s@]+/(?:setup-node|action-setup|setup-bun|setup-deno|install-node)@|node-version(?:-file)?:|using:\s*['\x22]?node[0-9]+\b|image:\s*['\x22]?(?:[\w./-]+/)?(?:node|oven/bun|denoland/deno)[:@\s])",
                )?,
            ],
            js_node: compile(
                r#"(?x)\b(?:(?:from\s*|import\s*(?:\(\s*)?|require\s*\(\s*)(?:["']node:[^"']+|["'](?:fs(?:/promises)?|child_process|worker_threads|os|net|tls|module|path|http2?|https|url|crypto|cluster|node:test|readline|process|dns)["'])|(?:process\.(?:argv|exit|cwd|stdout|stderr)|module\.exports|exports\.\w+|require\.main|Deno\.(?:args|env|serve|readTextFile|writeTextFile)|Bun\.(?:argv|env|serve|file|write|spawn)|import\.meta\.(?:main|dirname|filename)))"#,
            )?,
            python_node: compile(&format!(
                r#"(?ix)\b(?:subprocess\.(?:run|call|check_call|check_output|Popen)|os\.(?:system|popen|exec\w*|spawn\w*)|create_subprocess_exec)\s*\(\s*\[?\s*["']{PATH_PREFIX}{NODE}(?:\.(?:exe|cmd))?(?:["']|\s)"#
            ))?,
            rust_piece: compile(r#"(?xs)//[^\n]*|/\*.*?\*/|r(?P<hashes>\#*)"|"(?:\\.|[^"\\])*""#)?,
            // Exclude the JS identifier only. Commands later on the same
            // line still pass through the ordinary shell command detector.
            js_node_binding: compile(
                r"(?m)(?P<before>\(|!!|^[ \t]*)node(?P<after>[),;]|[ \t]+={1,3}[ \t]+)",
            )?,
            rust_script: compile(
                r#"(?:\n|^\s*(?:exec|sudo|env|apt(?:-get)?|apk|dnf|yum|brew|winget|choco)\s|^\s*(?:[./~]|Exec\w*=|FROM\s|CMD\s|ENTRYPOINT\s|RUN\s)|\s(?:-|[^\s"']+\.(?:py|[cm]?js|ts)\b|ci\b|install\b|run\b|exec\b|add\b|sync\b)|&&|\|\|)"#,
            )?,
            generated_node_manifest: compile(
                r#"(?i)(?:^\s*(?:cat\b[^;|]*?>\s*|tee\s+(?:-a\s+)?|(?:cp|mv)\s+[^;|<>]+\s+)|\b(?:write|File::create)\s*\(\s*(?:&?\w+\.join\()?\s*)["']?(?:[^;|<>\s"']+/)?(?:package(?:-lock)?\.json|pnpm-lock\.yaml|yarn\.lock)(?:$|[\s"',;)<])"#,
            )?,
            workflow_key: compile(
                r#"^\s*(?:-\s+)?(?:run|shell|script|before_script|after_script):\s*"#,
            )?,
            config_command: compile(
                r#""(?:beforeDevCommand|beforeBuildCommand|beforeBundleCommand|command|cmd|build_command|start_command)"\s*:\s*"#,
            )?,
        })
    }

    pub(super) fn record(
        &self,
        findings: &mut Vec<Finding>,
        path: &str,
        line: usize,
        language: Language,
        category: &str,
        source: &str,
    ) {
        if language == Language::Python && botmodels(path) {
            return;
        }
        // FNV-1a provides deterministic identifiers across processes and line shifts.
        let mut hash = 0xcbf29ce484222325u64;
        for byte in source.trim().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        findings.push(Finding {
            path: path.into(),
            line,
            kind: format!("{}-{category}", language.name()),
            signature: format!("{hash:016x}"),
        });
    }

    pub(super) fn scan_text(
        &self,
        findings: &mut Vec<Finding>,
        path: &str,
        kind: FileKind,
        content: &str,
    ) {
        let first = content.lines().next().unwrap_or_default();
        for rules in &self.runtimes {
            if rules.shebang.is_match(first) && kind == FileKind::ShebangOnly {
                self.record(findings, path, 1, rules.language, "shebang", first);
            }
        }
        match kind {
            FileKind::Rust => self.scan_rust(findings, path, content),
            FileKind::JavaScript => {
                for rules in &self.runtimes {
                    if rules.shebang.is_match(first) {
                        self.record(findings, path, 1, rules.language, "shebang", first);
                    }
                }
                for (index, line) in content.lines().enumerate() {
                    if !is_comment(line) && self.js_node.is_match(line) {
                        self.record(
                            findings,
                            path,
                            index + 1,
                            Language::Node,
                            "javascript",
                            line,
                        );
                    }
                }
            }
            FileKind::Python => {
                for hit in self.python_node.find_iter(content) {
                    let (number, line) = source_line(content, hit.start());
                    if !is_comment(line) {
                        self.record(findings, path, number, Language::Node, "python-spawn", line);
                    }
                }
            }
            FileKind::Workflow | FileKind::Shell | FileKind::Build | FileKind::Config => {
                self.scan_commands(
                    findings,
                    path,
                    kind,
                    content
                        .lines()
                        .enumerate()
                        .map(|(index, line)| (index + 1, line)),
                );
            }
            _ => {}
        }
    }

    fn scan_commands<'a>(
        &self,
        findings: &mut Vec<Finding>,
        path: &str,
        kind: FileKind,
        lines: impl Iterator<Item = (usize, &'a str)>,
    ) {
        let mut continuation = String::new();
        let mut continuation_start = 0;
        let mut workflow_block = None;
        for (mut number, line) in lines {
            let trimmed = line.trim();
            if trimmed.is_empty() || is_comment(line) && !trimmed.starts_with("#!") {
                continue;
            }
            let mut command = trimmed;
            if kind == FileKind::Workflow {
                let indent = line.len() - line.trim_start().len();
                if workflow_block.is_some_and(|parent| indent <= parent) {
                    workflow_block = None;
                }
                for rules in &self.runtimes {
                    if rules.workflow.is_match(trimmed) {
                        self.record(findings, path, number, rules.language, "workflow", line);
                    }
                }
                if let Some(key) = self.workflow_key.find(line) {
                    command = &line[key.end()..];
                    if command.starts_with(['|', '>']) || command.is_empty() {
                        workflow_block = Some(indent);
                        continue;
                    }
                } else if workflow_block.is_some() {
                    command = trimmed.strip_prefix("- ").unwrap_or(trimmed);
                } else {
                    continue;
                }
            } else if kind == FileKind::Config {
                let Some(key) = self.config_command.find(line) else {
                    continue;
                };
                command = &line[key.end()..];
            }
            if continuation.is_empty() {
                continuation_start = number;
            }
            let continues = command.ends_with(['\\', '^', '`']);
            if continues || !continuation.is_empty() {
                continuation.push_str(if continues {
                    &command[..command.len() - 1]
                } else {
                    command
                });
                continuation.push(' ');
                if continues {
                    continue;
                }
                number = continuation_start;
                command = &continuation;
            }

            if self.generated_node_manifest.is_match(command) {
                self.record(
                    findings,
                    path,
                    number,
                    Language::Node,
                    "generated-manifest",
                    command,
                );
            }
            for rules in &self.runtimes {
                let category = if rules.install.is_match(command) {
                    Some("install")
                } else if rules.invoke.is_match(command)
                    || rules.container.is_match(command)
                    || rules.shebang.is_match(command)
                {
                    Some("command")
                } else {
                    None
                };
                if let Some(category) = category {
                    self.record(findings, path, number, rules.language, category, command);
                }
            }
            continuation.clear();
        }
    }

    fn scan_rust(&self, findings: &mut Vec<Finding>, path: &str, content: &str) {
        let mut position = 0;
        let mut previous_line = 1;
        while let Some(piece) = self.rust_piece.captures_at(content, position) {
            let Some(found) = piece.get(0) else {
                break;
            };
            previous_line += content[position..found.start()]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count();
            let raw = found.as_str();
            position = found.end();
            if raw.starts_with('/') {
                previous_line += raw.bytes().filter(|byte| *byte == b'\n').count();
                continue;
            }
            let (number, payload) = if let Some(hashes) = piece.name("hashes") {
                let closing = format!("\"{}", hashes.as_str());
                let Some(end) = content[position..].find(&closing) else {
                    break;
                };
                let payload = &content[position..position + end];
                position += end + closing.len();
                (previous_line, std::borrow::Cow::Borrowed(payload))
            } else {
                let payload = raw[1..raw.len() - 1]
                    .replace("\\n", "\n")
                    .replace("\\t", "\t")
                    .replace("\\\"", "\"");
                (previous_line, std::borrow::Cow::Owned(payload))
            };
            let prefix_start = content[..found.start()]
                .char_indices()
                .rev()
                .nth(110)
                .map_or(0, |(index, _)| index);
            let prefix_and_literal = &content[prefix_start..position];
            if self
                .generated_node_manifest
                .find(prefix_and_literal)
                .is_some_and(|hit| hit.end() == prefix_and_literal.len())
            {
                self.record(
                    findings,
                    path,
                    number,
                    Language::Node,
                    "generated-manifest",
                    &payload,
                );
            }
            let mut spawned = false;
            for rules in &self.runtimes {
                let matched = rules
                    .rust_exec
                    .find(prefix_and_literal)
                    .map(|hit| (hit, "rust-spawn"))
                    .or_else(|| {
                        rules
                            .rust_install
                            .find(prefix_and_literal)
                            .map(|hit| (hit, "install"))
                    });
                if let Some((hit, category)) =
                    matched.filter(|(hit, _)| hit.start() <= found.start() - prefix_start)
                {
                    let line = number
                        - prefix_and_literal[hit.start()..found.start() - prefix_start]
                            .bytes()
                            .filter(|byte| *byte == b'\n')
                            .count();
                    self.record(findings, path, line, rules.language, category, hit.as_str());
                    spawned = true;
                }
            }
            // A "for needle in [...]" assertion checks a source fragment. The
            // fragment isn't a generated script. Actual launches are checked
            // above, even inside the test suite.
            if !spawned && self.rust_script.is_match(&payload) {
                let source_prefix =
                    &content.as_bytes()[found.start().saturating_sub(2048)..found.start()];
                if path.starts_with("scripts/botcheck/tests/")
                    && String::from_utf8_lossy(source_prefix)
                        .rsplit_once("for needle in [")
                        .is_some_and(|(_, entries)| !entries.contains(']'))
                {
                    previous_line += content[found.start()..position].matches('\n').count();
                    continue;
                }
                let payload = self.js_node_binding.replace_all(&payload, "$before$after");
                let mut physical_line = number;
                let mut payload_lines = payload.lines();
                let source = &content[found.start()..position];
                let real_lines = source.bytes().filter(|byte| *byte == b'\n').count();
                self.scan_commands(
                    findings,
                    path,
                    FileKind::Build,
                    std::iter::from_fn(move || {
                        let line = payload_lines.next()?;
                        let result = (physical_line, if fixture_output(line) { "" } else { line });
                        physical_line = (physical_line + 1).min(number + real_lines);
                        Some(result)
                    }),
                );
                for (index, line) in payload.lines().enumerate() {
                    for rules in &self.runtimes {
                        if rules.workflow.is_match(line)
                            || self.workflow_key.is_match(line)
                                && rules
                                    .invoke
                                    .is_match(self.workflow_key.replace(line, "").as_ref())
                        {
                            self.record(
                                findings,
                                path,
                                number + index.min(real_lines),
                                rules.language,
                                "generated-workflow",
                                line,
                            );
                        }
                    }
                }
            }
            previous_line += content[found.start()..position]
                .bytes()
                .filter(|byte| *byte == b'\n')
                .count();
        }
    }
}

// Output captured in installer fixtures is data. Never discard chained
// commands or scripts containing shell expansions.
fn fixture_output(line: &str) -> bool {
    let text = line.trim();
    if text.contains([';', '&', '|', '$', '`', '<', '>']) {
        return false;
    }
    if text.starts_with("npm ERR!") || text.starts_with("pip install failed: ERROR:") {
        return true;
    }
    matches!(text.split_once(' '), Some(("Python" | "pip", version))
        if version.contains('.') && version.split('.').all(|v| v.parse::<u32>().is_ok()))
}

fn compile(pattern: &str) -> Result<Regex, String> {
    Regex::new(pattern).map_err(|error| format!("invalid runtime detector pattern: {error}"))
}

fn source_line(content: &str, start: usize) -> (usize, &str) {
    let before = &content[..start];
    let beginning = before.rfind('\n').map_or(0, |offset| offset + 1);
    let ending = content[start..]
        .find('\n')
        .map_or(content.len(), |offset| start + offset);
    (
        before.bytes().filter(|byte| *byte == b'\n').count() + 1,
        &content[beginning..ending],
    )
}

fn is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with('#')
        || trimmed.starts_with("//")
        || trimmed.starts_with("<!--")
        || trimmed.starts_with("::")
        || trimmed
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("rem "))
}

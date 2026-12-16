//! Offline static audit of the OS image's user-data protection (#2470).
//!
//! Port of scripts/check_data_protection_audit.py. Reads the working tree only;
//! the only child processes are the two read-only suite node webtests.

use regex::Regex;
use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const WEBTEST: &str = "botui/ui/suite/tests/webtest-data-protection.js";
const WEBTEST_UI: &str = "botui/ui/suite/tests/webtest-os-data-protection-ui.js";
const SETTINGS_JS: &str = "botui/ui/suite/settings/settings-os-appliance.js";
const RESTORE: &str =
    "desktop/os/data-protection/extra/usr/local/libexec/gb-data/restore.sh";
const PROVISION: &str =
    "desktop/os/data-protection/extra/usr/local/libexec/gb-data/provision.sh";
const SNAPSHOT: &str =
    "desktop/os/data-protection/extra/usr/local/libexec/gb-data/snapshot.sh";
const LIB: &str =
    "desktop/os/data-protection/extra/usr/local/libexec/gb-data/lib.sh";
const RESET: &str =
    "desktop/os/data-protection/extra/usr/local/libexec/gb-data/reset-pc.sh";
const PROV_UNIT: &str = "desktop/os/data-protection/extra/usr/lib/systemd/system/gb-data-provision.service";
const SNAP_TIMER: &str =
    "desktop/os/data-protection/extra/usr/lib/systemd/system/gb-snapshot.timer";
const CONFIG: &str = "desktop/os/data-protection/extra/etc/generalbots/data-protection.conf";
const SECURE_BOOT: &str = "desktop/os/mkosi.conf.d/20-secure-boot.conf";

const WEBTEST_EXPECTED_CASES: usize = 16;
const WEBTEST_UI_MIN_CASES: usize = 30;

const STATIC_ROWS: [(&str, &str, &str); 10] = [
    ("A1", "both suite webtests (restore + Settings UI)", "[AUTOMATED]"),
    ("A2", "restore requires --confirm (typed error)", "[AUTOMATED]"),
    ("A3", "path args validated; metacharacters rejected", "[AUTOMATED]"),
    ("A4", "no silent overwrite: pre-restore snapshot first", "[AUTOMATED]"),
    ("A5", "LUKS2 first-boot wiring in image", "[AUTOMATED]"),
    ("A6", "recovery key: separate slot, 0600, export note", "[AUTOMATED]"),
    ("A7", "backup schedule + retention declared", "[AUTOMATED]"),
    ("A8", "reset requires RESET-THIS-PC token", "[AUTOMATED]"),
    ("A9", "honest docs: no false first-boot sealing claim", "[AUTOMATED]"),
    ("A10", "Settings UI typed-token gate + aria-live status", "[AUTOMATED]"),
];

const GAP_ROWS: [(&str, &str); 5] = [
    ("G1", "LUKS unlock at first boot (TPM/token/passphrase, wrong-passphrase, no-TPM) on a real image"),
    ("G2", "recovery key actually printed/exported to offline storage at first run"),
    ("G3", "real scheduled backup of /var/lib/gbdesk completes; retention applied on an image"),
    ("G4", "destructive restore proven on a real image (destroy slot, restore from snapshot/archive)"),
    ("G5", "Settings 'Export my data' / 'Reset this PC' interactive buttons end-to-end"),
];

const USAGE: &str = "usage: check-data-protection-audit [--root PATH] [--self-test]";

struct Patterns {
    total: Regex,
    a4_decrypt: Regex,
    a7_archive: Regex,
    a9_false_claim: Regex,
    a10_fallback: Regex,
}

impl Patterns {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            total: Regex::new(
                r"(?m)^TOTAL:\s*(\d+)\s*\|\s*PASS:\s*(\d+)\s*\|\s*FAIL:\s*(\d+)\s*$",
            )?,
            a4_decrypt: Regex::new(r"gpg[^\n]*\|\s*tar")?,
            a7_archive: Regex::new(r"--symmetric --cipher-algo AES256")?,
            a9_false_claim: Regex::new(
                r"sealing of the root volume is[\s\S]*?performed at first boot",
            )?,
            a10_fallback: Regex::new(r#"t\("os-backend-unavailable",\s*"[^"]+""#)?,
        })
    }
}

fn py_splitlines(src: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut iter = src.char_indices().peekable();
    while let Some((index, ch)) = iter.next() {
        let is_break = matches!(
            ch,
            '\n' | '\r'
                | '\u{0b}'
                | '\u{0c}'
                | '\u{1c}'
                | '\u{1d}'
                | '\u{1e}'
                | '\u{85}'
                | '\u{2028}'
                | '\u{2029}'
        );
        if !is_break {
            continue;
        }
        if let Some(line) = src.get(start..index) {
            lines.push(line);
        }
        let mut next_start = index + ch.len_utf8();
        if ch == '\r' {
            if let Some(&(next_index, '\n')) = iter.peek() {
                iter.next();
                next_start = next_index + 1;
            }
        }
        start = next_start;
    }
    if start < src.len() {
        if let Some(line) = src.get(start..) {
            lines.push(line);
        }
    }
    lines
}

fn line_of(src: &str, needle: &str) -> usize {
    for (number, line) in py_splitlines(src).into_iter().enumerate() {
        if line.contains(needle) {
            return number + 1;
        }
    }
    0
}

fn re_line_of(src: &str, pattern: &Regex) -> usize {
    match pattern.find(src) {
        Some(found) => count_newlines_before(src, found.start()) + 1,
        None => 0,
    }
}

fn count_newlines_before(src: &str, end: usize) -> usize {
    match src.get(..end) {
        Some(prefix) => prefix.bytes().filter(|&byte| byte == b'\n').count(),
        None => 0,
    }
}

fn count_newlines(src: &str) -> usize {
    src.bytes().filter(|&byte| byte == b'\n').count()
}

fn substring(src: &str, start: usize, end: usize) -> &str {
    if end <= start {
        return "";
    }
    match src.get(start..end) {
        Some(text) => text,
        None => "",
    }
}

fn pad_right(text: &str, width: usize) -> String {
    let count = text.chars().count();
    if count >= width {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len() + (width - count));
    out.push_str(text);
    for _ in 0..(width - count) {
        out.push(' ');
    }
    out
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn resolve_root(path: &Path) -> PathBuf {
    if let Ok(canonical) = fs::canonicalize(path) {
        return canonical;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(cwd) => cwd.join(path),
            Err(_) => path.to_path_buf(),
        }
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    if normalized.as_os_str().is_empty() {
        absolute
    } else {
        normalized
    }
}

fn evaluate_webtest_output(
    out: &str,
    rc: i32,
    rel: &str,
    total_re: &Regex,
) -> (bool, String, usize) {
    let captures = match total_re.captures(out) {
        Some(captures) => captures,
        None => {
            return (
                false,
                format!("no TOTAL line in {rel} output (rc={rc})"),
                0,
            )
        }
    };
    let parse = |index: usize| -> Option<usize> {
        captures
            .get(index)
            .and_then(|found| found.as_str().parse::<usize>().ok())
    };
    let (total, passed, failed) = match (parse(1), parse(2), parse(3)) {
        (Some(total), Some(passed), Some(failed)) => (total, passed, failed),
        _ => {
            return (
                false,
                format!("no TOTAL line in {rel} output (rc={rc})"),
                0,
            )
        }
    };
    let ok = rc == 0 && passed == total && failed == 0;
    (
        ok,
        format!("TOTAL={total} PASS={passed} FAIL={failed} rc={rc}"),
        total,
    )
}

fn join_reader(handle: Option<thread::JoinHandle<Vec<u8>>>) -> Vec<u8> {
    match handle {
        Some(handle) => match handle.join() {
            Ok(bytes) => bytes,
            Err(_) => Vec::new(),
        },
        None => Vec::new(),
    }
}

fn run_webtest(root: &Path, rel: &str, total_re: &Regex) -> (bool, String, usize) {
    let mut command = Command::new("node");
    command
        .arg(rel)
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return (false, format!("cannot run {rel}: {error}"), 0),
    };
    let stdout_handle = match child.stdout.take() {
        Some(mut stream) => Some(thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stream.read_to_end(&mut buffer);
            buffer
        })),
        None => None,
    };
    let stderr_handle = match child.stderr.take() {
        Some(mut stream) => Some(thread::spawn(move || {
            let mut buffer = Vec::new();
            let _ = stream.read_to_end(&mut buffer);
            buffer
        })),
        None => None,
    };
    let started = Instant::now();
    let timeout = Duration::from_secs(120);
    let mut timed_out = false;
    let mut exit_status = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_status = Some(status);
                break;
            }
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    timed_out = true;
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return (false, format!("cannot run {rel}: {error}"), 0);
            }
        }
    }
    let stdout_bytes = join_reader(stdout_handle);
    let stderr_bytes = join_reader(stderr_handle);
    if timed_out {
        return (
            false,
            format!("cannot run {rel}: timed out after 120 seconds"),
            0,
        );
    }
    let rc = match exit_status.and_then(|status| status.code()) {
        Some(code) => code,
        None => -1,
    };
    let mut out = String::from_utf8_lossy(&stdout_bytes).into_owned();
    out.push_str(&String::from_utf8_lossy(&stderr_bytes));
    evaluate_webtest_output(&out, rc, rel, total_re)
}

struct Audit {
    root: PathBuf,
    results: BTreeMap<String, (bool, String)>,
    read_errors: Vec<String>,
    patterns: Patterns,
}

impl Audit {
    fn new(root: PathBuf, patterns: Patterns) -> Self {
        Self {
            root,
            results: BTreeMap::new(),
            read_errors: Vec::new(),
            patterns,
        }
    }

    fn read(&mut self, rel: &str) -> String {
        match fs::read_to_string(self.root.join(rel)) {
            Ok(text) => text,
            Err(error) => {
                self.read_errors.push(format!("{rel}: {error}"));
                String::new()
            }
        }
    }

    fn set_result(&mut self, aid: &str, result: (bool, String)) {
        self.results.insert(aid.to_string(), result);
    }

    fn run(&mut self) {
        self.a1_webtests();
        let restore = self.read(RESTORE);
        self.set_result("A2", Self::eval_a2(&restore));
        self.set_result("A3", Self::eval_a3(&restore));
        let a4 = Self::eval_a4(&restore, &self.patterns);
        self.set_result("A4", a4);
        let provision = self.read(PROVISION);
        let unit = self.read(PROV_UNIT);
        let a5 = Self::eval_a5(&provision, &unit);
        self.set_result("A5", a5);
        let lib = self.read(LIB);
        let a6 = Self::eval_a6(&provision, &lib);
        self.set_result("A6", a6);
        let snapshot = self.read(SNAPSHOT);
        let timer = self.read(SNAP_TIMER);
        let config = self.read(CONFIG);
        let a7 = Self::eval_a7(&snapshot, &timer, &config, &self.patterns);
        self.set_result("A7", a7);
        let reset = self.read(RESET);
        self.set_result("A8", Self::eval_a8(&reset));
        let secure_boot = self.read(SECURE_BOOT);
        let a9 = Self::eval_a9(&secure_boot, &self.patterns);
        self.set_result("A9", a9);
        let settings = self.read(SETTINGS_JS);
        let a10 = Self::eval_a10(&settings, &self.patterns);
        self.set_result("A10", a10);
    }

    fn a1_webtests(&mut self) {
        let (ok_restore, detail_restore, total_restore) =
            run_webtest(&self.root, WEBTEST, &self.patterns.total);
        let (ok_ui, detail_ui, total_ui) =
            run_webtest(&self.root, WEBTEST_UI, &self.patterns.total);
        let ok = ok_restore
            && total_restore == WEBTEST_EXPECTED_CASES
            && ok_ui
            && total_ui >= WEBTEST_UI_MIN_CASES;
        let detail = format!(
            "restore: {detail_restore}; Settings UI: {detail_ui} (expected {WEBTEST_EXPECTED_CASES} and >= {WEBTEST_UI_MIN_CASES} cases, rc 0)"
        );
        self.set_result("A1", (ok, detail));
    }

    fn eval_a2(src: &str) -> (bool, String) {
        let gate = line_of(src, r#"if [ "$confirm" -ne 1 ]; then"#);
        let die = line_of(src, "refusing destructive restore without --confirm");
        let ok = gate > 0 && die > 0 && gate < die;
        let detail = if gate > 0 && die > 0 {
            format!("{RESTORE}:{gate} gate -> :{die} typed error")
        } else {
            format!("missing --confirm gate (gate={gate}, die={die})")
        };
        (ok, detail)
    }

    fn eval_a3(src: &str) -> (bool, String) {
        let defined = line_of(src, "validate_path_arg() {");
        let reject = line_of(src, "shell metacharacter (refusing to run)");
        let snap_call = line_of(src, r#"validate_path_arg "--snapshot" "$name""#);
        let arch_call = line_of(src, r#"validate_path_arg "--archive" "$archive""#);
        let ok = defined > 0 && reject > 0 && snap_call > 0 && arch_call > 0;
        let detail = if ok {
            format!(
                "{RESTORE}:{defined} defined, :{reject} typed reject, :{snap_call} / :{arch_call} wired"
            )
        } else {
            format!(
                "validate_path_arg evidence missing (defined={defined}, reject={reject}, calls={snap_call}/{arch_call})"
            )
        };
        (ok, detail)
    }

    fn eval_a4(src: &str, patterns: &Patterns) -> (bool, String) {
        let start = src.find("restore_archive()");
        let end = start.and_then(|start_index| {
            src.get(start_index..).and_then(|tail| {
                tail.find("\nmain()").map(|offset| start_index + offset)
            })
        });
        let body = match (start, end) {
            (Some(start_index), Some(end_index)) => substring(src, start_index, end_index),
            _ => "",
        };
        let snap = body.find("btrfs subvolume snapshot");
        let decrypt = patterns.a4_decrypt.find(body);
        let snapshot_before_decrypt = match (snap, decrypt) {
            (Some(snap_index), Some(found)) => snap_index < found.start(),
            _ => false,
        };
        let ok = start.is_some() && snap.is_some() && decrypt.is_some() && snapshot_before_decrypt;
        let detail = if ok {
            let start_index = match start {
                Some(index) => index,
                None => 0,
            };
            let snap_index = match snap {
                Some(index) => index,
                None => 0,
            };
            let base = count_newlines_before(src, start_index) + 1;
            let snapshot_offset = match start_index.checked_add(snap_index) {
                Some(offset) => offset,
                None => start_index,
            };
            let between = substring(src, start_index, snapshot_offset);
            format!(
                "{RESTORE}:{} pre-restore snapshot before gpg|tar decrypt",
                base + count_newlines(between)
            )
        } else {
            "restore_archive() has no pre-restore btrfs snapshot before the gpg|tar write"
                .to_string()
        };
        (ok, detail)
    }

    fn eval_a5(prov: &str, unit: &str) -> (bool, String) {
        let fmt = line_of(prov, "cryptsetup luksFormat --type luks2");
        let enroll = line_of(prov, "systemd-cryptenroll --tpm2-device=auto");
        let init_flag = line_of(prov, r#"if [ -e "$INIT_FLAG" ]"#);
        let unit_exec = line_of(unit, "provision.sh --boot");
        let ok = fmt > 0 && enroll > 0 && init_flag > 0 && unit_exec > 0;
        let detail = if ok {
            format!(
                "{PROVISION}:{fmt} luksFormat, :{enroll} TPM enroll, :{init_flag} first-boot gate; {PROV_UNIT}:{unit_exec} unit"
            )
        } else {
            format!(
                "LUKS wiring missing (fmt={fmt}, enroll={enroll}, init={init_flag}, unit={unit_exec})"
            )
        };
        (ok, detail)
    }

    fn eval_a6(prov: &str, lib: &str) -> (bool, String) {
        let gen = line_of(prov, r#"generate_secret "$RECOVERY_KEY_FILE" 32"#);
        let add = line_of(prov, "cryptsetup luksAddKey");
        let note = line_of(prov, "export $RECOVERY_KEY_FILE to offline storage");
        let perm = line_of(lib, "install -m 0600 -o root -g root");
        let ok = gen > 0 && add > 0 && note > 0 && perm > 0;
        let detail = if ok {
            format!(
                "{PROVISION}:{gen} runtime key, :{add} separate slot, :{note} export note; {LIB}:{perm} 0600 root-owned"
            )
        } else {
            format!(
                "recovery-key evidence missing (gen={gen}, add={add}, note={note}, perm={perm})"
            )
        };
        (ok, detail)
    }

    fn eval_a7(snap: &str, timer: &str, conf: &str, patterns: &Patterns) -> (bool, String) {
        let calendar = line_of(timer, "OnCalendar=daily");
        let keep_daily = line_of(conf, "SNAPSHOT_KEEP_DAILY=");
        let keep_weekly = line_of(conf, "SNAPSHOT_KEEP_WEEKLY=");
        let retention = line_of(snap, "apply_retention()");
        let archive = re_line_of(snap, &patterns.a7_archive);
        let ok = calendar > 0
            && keep_daily > 0
            && keep_weekly > 0
            && retention > 0
            && archive > 0;
        let detail = if ok {
            format!(
                "{SNAP_TIMER}:{calendar} daily timer; {CONFIG}:{keep_daily}/{keep_weekly} retention; {SNAPSHOT}:{retention} apply, :{archive} encrypted archive"
            )
        } else {
            format!(
                "backup schedule/retention evidence missing (calendar={calendar}, daily={keep_daily}, weekly={keep_weekly}, retention={retention}, archive={archive})"
            )
        };
        (ok, detail)
    }

    fn eval_a8(reset: &str) -> (bool, String) {
        let token = line_of(reset, r#"[ "$token" != "RESET-THIS-PC" ]"#);
        let guard = line_of(reset, "assert_not_protected");
        let ok = token > 0 && guard > 0;
        let detail = if ok {
            format!("{RESET}:{token} exact token gate, :{guard} protected-partition guard")
        } else {
            format!("reset safety gate missing (token={token}, guard={guard})")
        };
        (ok, detail)
    }

    fn eval_a9(secure_boot: &str, patterns: &Patterns) -> (bool, String) {
        let body_start = line_of(secure_boot, "DATA AT REST (#2470)");
        let regex_line = re_line_of(secure_boot, &patterns.a9_false_claim);
        let false_claim = if regex_line != 0 {
            regex_line
        } else {
            line_of(
                secure_boot,
                "performed at first boot by the provisioning wizard",
            )
        };
        let ok = body_start > 0 && false_claim == 0;
        let detail = if ok {
            format!(
                "{SECURE_BOOT}:{body_start} states no LUKS/TPM flow; false claim absent"
            )
        } else {
            format!(
                "honesty marker missing ({body_start}) or false claim still present (:{false_claim})"
            )
        };
        (ok, detail)
    }

    fn eval_a10(src: &str, patterns: &Patterns) -> (bool, String) {
        let start = src.find("function requestReset");
        let end = start.and_then(|start_index| {
            src.get(start_index..).and_then(|tail| {
                tail.find("\n  }").map(|offset| start_index + offset)
            })
        });
        let body = match (start, end) {
            (Some(start_index), Some(end_index)) => substring(src, start_index, end_index),
            _ => "",
        };
        let gate_at = body.find("input.value !== resetToken");
        let post_at = body.find(r#"postJson("/api/os/data-protection/reset""#);
        let gate_line = match (start, gate_at) {
            (Some(start_index), Some(gate_index)) => {
                match start_index.checked_add(gate_index) {
                    Some(offset) => count_newlines_before(src, offset) + 1,
                    None => 0,
                }
            }
            _ => 0,
        };
        let post_line = match (start, post_at) {
            (Some(start_index), Some(post_index)) => {
                match start_index.checked_add(post_index) {
                    Some(offset) => count_newlines_before(src, offset) + 1,
                    None => 0,
                }
            }
            _ => 0,
        };
        let role = line_of(src, r#"setAttribute("role", "status")"#);
        let live = line_of(src, r#"setAttribute("aria-live", "polite")"#);
        let fallback = re_line_of(src, &patterns.a10_fallback);
        let gate_before_post = match (gate_at, post_at) {
            (Some(gate_index), Some(post_index)) => post_index > gate_index,
            _ => false,
        };
        let ok = gate_at.is_some()
            && gate_before_post
            && role > 0
            && live > 0
            && fallback > 0;
        let detail = if ok {
            format!(
                "{SETTINGS_JS}:{gate_line} typed-token gate before :{post_line} reset POST; :{role}/:{live} live status; :{fallback} localized failure fallback"
            )
        } else {
            format!(
                "Settings UI safety wiring missing (gate={gate_line}, post={post_line}, role={role}, live={live}, i18n={fallback})"
            )
        };
        (ok, detail)
    }
}

fn self_test(patterns: &Patterns) -> bool {
    let mut failures = 0usize;
    let mut check = |name: &str, condition: bool| {
        if !condition {
            eprintln!("check_data_protection_audit --self-test: FAIL — {name}");
            failures += 1;
        }
    };
    check(
        "line_of finds needle line",
        line_of("alpha\nneedle\n", "needle") == 2,
    );
    check(
        "line_of missing returns zero",
        line_of("alpha\n", "needle") == 0,
    );
    check(
        "re_line_of finds regex line",
        re_line_of("alpha\ngpg -d a | tar -x\n", &patterns.a4_decrypt) == 2,
    );

    let (ok, _, total) = evaluate_webtest_output(
        "TOTAL: 16 | PASS: 16 | FAIL: 0\n",
        0,
        WEBTEST,
        &patterns.total,
    );
    check("webtest total parse", ok && total == 16);
    let (ok_fail, _, _) = evaluate_webtest_output(
        "TOTAL: 16 | PASS: 15 | FAIL: 1\n",
        0,
        WEBTEST,
        &patterns.total,
    );
    check("webtest failure detected", !ok_fail);
    let (ok_missing, detail, _) = evaluate_webtest_output("no output\n", 0, WEBTEST, &patterns.total);
    check(
        "missing TOTAL detected",
        !ok_missing && detail.contains("no TOTAL line"),
    );

    let a2 = Audit::eval_a2(
        "[ \"$confirm\" -ne 1 ]; then\n  echo \"refusing destructive restore without --confirm\"\n",
    );
    check("A2 passing fixture", a2.0);
    check(
        "A2 missing gate fails",
        !Audit::eval_a2("echo refusing destructive restore without --confirm\n").0,
    );

    let a3 = Audit::eval_a3(
        "validate_path_arg() {\n  echo \"shell metacharacter (refusing to run)\"\n}\nvalidate_path_arg \"--snapshot\" \"$name\"\nvalidate_path_arg \"--archive\" \"$archive\"\n",
    );
    check("A3 passing fixture", a3.0);

    let a4 = Audit::eval_a4(
        "restore_archive() {\n  btrfs subvolume snapshot /x /y\n  gpg -d archive.gpg | tar -xf -\n}\nmain() {\n}\n",
        patterns,
        );
    check("A4 passing fixture", a4.0);
    check(
        "A4 snapshot after decrypt fails",
        !Audit::eval_a4(
            "restore_archive() {\n  gpg -d archive.gpg | tar -xf -\n  btrfs subvolume snapshot /x /y\n}\nmain() {\n}\n",
            patterns,
        )
        .0,
    );

    let a5 = Audit::eval_a5(
        "cryptsetup luksFormat --type luks2 /dev/x\nsystemd-cryptenroll --tpm2-device=auto /dev/x\nif [ -e \"$INIT_FLAG\" ]; then\n",
        "ExecStart=/usr/local/libexec/gb-data/provision.sh --boot\n",
    );
    check("A5 passing fixture", a5.0);

    let a6 = Audit::eval_a6(
        "generate_secret \"$RECOVERY_KEY_FILE\" 32\ncryptsetup luksAddKey /dev/x\n# export $RECOVERY_KEY_FILE to offline storage\n",
        "install -m 0600 -o root -g root file dest\n",
    );
    check("A6 passing fixture", a6.0);

    let a7 = Audit::eval_a7(
        "apply_retention() {\n  :\n}\nfoo --symmetric --cipher-algo AES256\n",
        "OnCalendar=daily\n",
        "SNAPSHOT_KEEP_DAILY=7\nSNAPSHOT_KEEP_WEEKLY=4\n",
        patterns,
    );
    check("A7 passing fixture", a7.0);

    let a8 = Audit::eval_a8(
        "[ \"$token\" != \"RESET-THIS-PC\" ]\nassert_not_protected /dev/sda\n",
    );
    check("A8 passing fixture", a8.0);

    let a9 = Audit::eval_a9(
        "## DATA AT REST (#2470)\nroot volume is encrypted at first boot.\n",
        patterns,
    );
    check("A9 passing fixture", a9.0);
    check(
        "A9 false claim fails",
        !Audit::eval_a9(
            "## DATA AT REST (#2470)\nsealing of the root volume is\nperformed at first boot\n",
            patterns,
        )
        .0,
    );

    let a10 = Audit::eval_a10(
        "function requestReset {\n    if (input.value !== resetToken) {\n      postJson(\"/api/os/data-protection/reset\", body);\n    }\n  }\nsetAttribute(\"role\", \"status\")\nsetAttribute(\"aria-live\", \"polite\")\nt(\"os-backend-unavailable\", \"Fallback\")\n",
        patterns,
    );
    check("A10 passing fixture", a10.0);
    check(
        "A10 post before gate fails",
        !Audit::eval_a10(
            "function requestReset {\n    postJson(\"/api/os/data-protection/reset\", body);\n    if (input.value !== resetToken) {\n    }\n  }\nsetAttribute(\"role\", \"status\")\nsetAttribute(\"aria-live\", \"polite\")\nt(\"os-backend-unavailable\", \"Fallback\")\n",
            patterns,
        )
        .0,
    );

    if failures == 0 {
        println!("check_data_protection_audit --self-test: OK");
    }
    failures == 0
}

fn run() -> Result<ExitCode, Box<dyn Error>> {
    let default_root = match env::var("GB_DATA_PROTECTION_ROOT") {
        Ok(value) => PathBuf::from(value),
        Err(_) => repo_root(),
    };
    let args: Vec<String> = env::args().skip(1).collect();
    let mut root = default_root;
    let mut selftest = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        match arg.as_str() {
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("error: argument --root: expected one argument");
                        eprintln!("{USAGE}");
                        return Ok(ExitCode::from(2));
                    }
                }
            }
            "--self-test" => selftest = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(ExitCode::SUCCESS);
            }
            other => match other.strip_prefix("--root=") {
                Some(value) => root = PathBuf::from(value),
                None => {
                    eprintln!("error: unrecognized argument: {other}");
                    eprintln!("{USAGE}");
                    return Ok(ExitCode::from(2));
                }
            },
        }
        index += 1;
    }
    let patterns = Patterns::new()?;
    if selftest {
        return Ok(if self_test(&patterns) {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let root = resolve_root(&root);
    let mut audit = Audit::new(root, patterns);
    audit.run();

    println!(
        "DATA-PROTECTION STATIC AUDIT (#2470)  root={}",
        audit.root.display()
    );
    println!(
        "{} {} {} Result",
        pad_right("ID", 4),
        pad_right("Label", 12),
        pad_right("Evidence / note", 62)
    );
    let mut failed: Vec<&str> = Vec::new();
    for (aid, title, label) in STATIC_ROWS {
        let (ok, detail) = match audit.results.get(aid) {
            Some(result) => result.clone(),
            None => (false, "assertion did not run".to_string()),
        };
        if !ok {
            failed.push(aid);
        }
        println!(
            "{} {} {} {}",
            pad_right(aid, 4),
            pad_right(label, 12),
            pad_right(&format!("{title} — {detail}"), 62),
            if ok { "PASS" } else { "FAIL" }
        );
    }
    for (aid, note) in GAP_ROWS {
        println!(
            "{} {} {} NOT VERIFIED",
            pad_right(aid, 4),
            pad_right("[GAP]", 12),
            pad_right(note, 62)
        );
    }
    if !audit.read_errors.is_empty() {
        println!("unreadable sources: {}", audit.read_errors.join("; "));
    }
    println!(
        "RESULT: {}/{} static guarantees PASS, {} GAP(s) explicit (non-failing)",
        STATIC_ROWS.len() - failed.len(),
        STATIC_ROWS.len(),
        GAP_ROWS.len()
    );
    if !failed.is_empty() {
        println!("FAILED: {}", failed.join(", "));
    }
    Ok(if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-data-protection-audit: {error}");
            ExitCode::FAILURE
        }
    }
}

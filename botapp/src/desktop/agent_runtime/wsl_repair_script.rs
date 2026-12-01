//! The fixed script the elevated WSL repair runs.
//!
//! The app downloads the WSL package (not elevated) and starts Windows
//! PowerShell elevated with `-EncodedCommand`, so no script file in a
//! user-writable folder runs elevated.  The script copies the package to a
//! fresh random name under the Windows `Temp` folder, checks its SHA-256
//! there against the pinned value, enables Virtual Machine Platform, installs
//! the package and deletes the copy.  Nothing elevated writes to a path the
//! user controls.  The only variable is the package's source path, as a
//! single-quoted PowerShell literal.  The outcome is the exit code only.
//!
//! The script names no cmdlet, function, alias or bare program: PowerShell
//! resolves those through the module path, whose first entry is the
//! person's own `Documents` folder, so a module planted there would run
//! elevated.  It uses only language keywords, operators and .NET calls on
//! type literals, starts `dism.exe` and `msiexec.exe` by absolute path
//! through .NET, and turns module auto-loading off first.

use super::state::WSL_MSI_SHA256;

/// Exit codes (`wsl_gate::REPAIR_EXIT_*`): 0 done, 10 checksum,
/// 10000 + the Windows Installer code, 20000 + the DISM code (code + 9999
/// when the tool's code is outside 1..=9998), 13 anything else.
const TEMPLATE: &str = r#"$ErrorActionPreference='Stop'
$PSModuleAutoLoadingPreference='None'
$c=13
$d=$null
try{
$s=[Environment]::SystemDirectory
$d=[IO.Path]::Combine([Environment]::GetFolderPath('Windows'),'Temp','gbwsl-'+[guid]::NewGuid().ToString('N')+'.msi')
try{
[IO.File]::Copy(@SRC@,$d,$false)
$f=[IO.File]::OpenRead($d)
try{$a=[Security.Cryptography.SHA256]::Create();$h=[BitConverter]::ToString($a.ComputeHash($f)).Replace('-','')}finally{$f.Dispose()}
if($h -ne '@SHA@'){$c=10}else{
$i=[Diagnostics.ProcessStartInfo]::new([IO.Path]::Combine($s,'dism.exe'),'/online /enable-feature /featurename:VirtualMachinePlatform /all /norestart')
$i.UseShellExecute=$false
$i.CreateNoWindow=$true
$p=[Diagnostics.Process]::Start($i)
$p.WaitForExit()
$x=$p.ExitCode
if(0,3010 -notcontains $x){if($x -ge 1 -and $x -le 9998){$c=20000+$x}else{$c=29999}}else{
$i=[Diagnostics.ProcessStartInfo]::new([IO.Path]::Combine($s,'msiexec.exe'),'/i "'+$d+'" /qn /norestart')
$i.UseShellExecute=$false
$i.CreateNoWindow=$true
$p=[Diagnostics.Process]::Start($i)
$p.WaitForExit()
$x=$p.ExitCode
if(0,3010,1641 -notcontains $x){if($x -ge 1 -and $x -le 9998){$c=10000+$x}else{$c=19999}}else{$c=0}
}}
}finally{try{[IO.File]::Delete($d)}catch{}}
}catch{$c=13}
exit $c
"#;

/// Characters PowerShell reads as a single quote; each is doubled inside a
/// single-quoted literal.
const SINGLE_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];

/// `text` as a single-quoted PowerShell literal.
pub(crate) fn ps_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for ch in text.chars() {
        if SINGLE_QUOTES.contains(&ch) {
            out.push(ch);
        }
        out.push(ch);
    }
    out.push('\'');
    out
}

/// The repair script for the package downloaded at `msi_path`.
pub(crate) fn repair_script(msi_path: &str) -> String {
    TEMPLATE
        .replace("@SHA@", WSL_MSI_SHA256)
        .replace("@SRC@", &ps_literal(msi_path))
}

/// `-EncodedCommand` form: base64 of the UTF-16LE script.
pub(crate) fn encoded_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

/// Parameters of the elevated `powershell.exe`.  No execution policy
/// switch: an encoded command is not a script file.
pub(crate) fn repair_parameters(msi_path: &str) -> String {
    format!(
        "-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}",
        encoded_command(&repair_script(msi_path))
    )
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        let n = (u32::from(chunk[0]) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        for i in 0..4usize {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::agent_runtime::wsl_gate::{
        REPAIR_CODE_MAX, REPAIR_CODE_UNEXPECTED, REPAIR_EXIT_CHECKSUM, REPAIR_EXIT_FEATURE_BASE,
        REPAIR_EXIT_MSI_BASE,
    };

    fn decode_base64(text: &str) -> Vec<u8> {
        const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut bits: u32 = 0;
        let mut count = 0;
        let mut out = Vec::new();
        for ch in text.chars().filter(|c| *c != '=') {
            bits = (bits << 6) | ALPHABET.find(ch).expect("base64 char") as u32;
            count += 6;
            if count >= 8 {
                count -= 8;
                out.push(((bits >> count) & 0xFF) as u8);
            }
        }
        out
    }

    /// The script's code with every single-quoted literal removed: the
    /// even-numbered pieces between quotes (a doubled quote inside a
    /// literal only adds an empty piece).
    fn code_outside_literals(script: &str) -> String {
        script.split('\'').step_by(2).collect::<Vec<_>>().join(" ")
    }

    /// A `Verb-Noun` word: letters, one hyphen, letters.
    fn looks_like_cmdlet(word: &str) -> bool {
        match word.split_once('-') {
            Some((verb, noun)) => {
                !verb.is_empty()
                    && !noun.is_empty()
                    && verb.chars().all(|c| c.is_ascii_alphabetic())
                    && noun.chars().all(|c| c.is_ascii_alphabetic())
            }
            None => false,
        }
    }

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn a_path_with_quotes_and_spaces_stays_one_literal() {
        assert_eq!(ps_literal(r"C:\Users\Ana O'Neil\x.msi"), r"'C:\Users\Ana O''Neil\x.msi'");
        assert_eq!(ps_literal("C:\\a\u{2019}b $x"), "'C:\\a\u{2019}\u{2019}b $x'");
        let script = repair_script(r"C:\Users\Ana O'Neil\AppData\Local\wsl.msi");
        assert!(script.contains(r"[IO.File]::Copy('C:\Users\Ana O''Neil\AppData\Local\wsl.msi',$d,$false)"));
        assert!(script.contains(WSL_MSI_SHA256));
        assert!(!script.contains("@SRC@") && !script.contains("@SHA@"));
    }

    #[test]
    fn the_script_names_no_cmdlet_and_turns_module_loading_off() {
        let script = repair_script(r"C:\Users\Ana O'Neil-Silva\AppData\Local\wsl.msi");
        let code = code_outside_literals(&script);
        let cmdlets: Vec<&str> = code
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .filter(|w| looks_like_cmdlet(w))
            .collect();
        assert!(cmdlets.is_empty(), "{cmdlets:?}");
        for name in [
            "Start-Process", "Get-FileHash", "Copy-Item", "Remove-Item", "Join-Path",
            "New-Object", "Write-", "Out-",
        ] {
            assert!(!script.contains(name), "{name}");
        }
        assert!(looks_like_cmdlet("Join-Path") && !looks_like_cmdlet("-notcontains"));
        assert!(script.starts_with("$ErrorActionPreference='Stop'\n$PSModuleAutoLoadingPreference='None'\n"));
        assert!(script.contains("[IO.Path]::Combine($s,'dism.exe')"));
        assert!(script.contains("[IO.Path]::Combine($s,'msiexec.exe')"));
    }

    #[test]
    fn the_command_line_has_no_execution_policy_switch() {
        let parameters = repair_parameters("x");
        assert!(!parameters.contains("Bypass") && !parameters.contains("ExecutionPolicy"));
        assert!(parameters.starts_with("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand "));
    }

    #[test]
    fn the_script_exit_codes_match_the_gate() {
        let script = repair_script("x");
        assert!(script.contains(&format!("{{$c={REPAIR_EXIT_CHECKSUM}}}")));
        let range = format!("$x -ge 1 -and $x -le {REPAIR_CODE_MAX}");
        assert_eq!(script.matches(&range).count(), 2);
        for base in [REPAIR_EXIT_MSI_BASE, REPAIR_EXIT_FEATURE_BASE] {
            assert!(script.contains(&format!("{{$c={base}+$x}}")), "{base}");
            assert!(script.contains(&format!("{{$c={}}}", base + REPAIR_CODE_UNEXPECTED)), "{base}");
        }
    }

    #[test]
    fn the_encoded_form_decodes_back_to_the_script() {
        let script = repair_script("C:\\Users\\Jos\u{e9} da Silva\\wsl.msi");
        let bytes = decode_base64(&encoded_command(&script));
        let units: Vec<u16> = bytes.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        assert_eq!(String::from_utf16(&units).expect("utf16"), script);
    }
}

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

use super::state::WSL_MSI_SHA256;

/// Exit codes: 0 done, 10 checksum, 11 package install, 12 feature,
/// 13 anything else (`wsl_gate::REPAIR_EXIT_*`).
const TEMPLATE: &str = r#"$ErrorActionPreference='Stop'
$c=13
$d=$null
try{
$s=[Environment]::SystemDirectory
$d=Join-Path ([Environment]::GetFolderPath('Windows')) ('Temp\gbwsl-'+[guid]::NewGuid().ToString('N')+'.msi')
Copy-Item -LiteralPath @SRC@ -Destination $d
if((Get-FileHash -Algorithm SHA256 -LiteralPath $d).Hash -ne '@SHA@'){$c=10}else{
$p=Start-Process (Join-Path $s 'dism.exe') '/online /enable-feature /featurename:VirtualMachinePlatform /all /norestart' -WindowStyle Hidden -Wait -PassThru
if(0,3010 -notcontains $p.ExitCode){$c=12}else{
$p=Start-Process (Join-Path $s 'msiexec.exe') ('/i "'+$d+'" /qn /norestart') -WindowStyle Hidden -Wait -PassThru
if(0,3010,1641 -notcontains $p.ExitCode){$c=11}else{$c=0}
}}
}catch{$c=13}finally{if($d){Remove-Item -LiteralPath $d -Force -ErrorAction SilentlyContinue}}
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

/// Parameters of the elevated `powershell.exe`.
pub(crate) fn repair_parameters(msi_path: &str) -> String {
    format!(
        "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -EncodedCommand {}",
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
        REPAIR_EXIT_CHECKSUM, REPAIR_EXIT_FEATURE, REPAIR_EXIT_MSI,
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
        assert!(script.contains(r"Copy-Item -LiteralPath 'C:\Users\Ana O''Neil\AppData\Local\wsl.msi' -Destination $d"));
        assert!(script.contains(WSL_MSI_SHA256));
        assert!(!script.contains("@SRC@") && !script.contains("@SHA@"));
    }

    #[test]
    fn the_script_exit_codes_match_the_gate() {
        let script = repair_script("x");
        assert!(script.contains(&format!("{{$c={REPAIR_EXIT_CHECKSUM}}}")));
        assert!(script.contains(&format!("{{$c={REPAIR_EXIT_MSI}}}")));
        assert!(script.contains(&format!("{{$c={REPAIR_EXIT_FEATURE}}}")));
    }

    #[test]
    fn the_encoded_form_decodes_back_to_the_script() {
        let script = repair_script("C:\\Users\\Jos\u{e9} da Silva\\wsl.msi");
        let bytes = decode_base64(&encoded_command(&script));
        let units: Vec<u16> = bytes.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect();
        assert_eq!(String::from_utf16(&units).expect("utf16"), script);
        assert!(repair_parameters("x").starts_with("-NoProfile -NonInteractive "));
    }
}

//! Offline release contract for #4796: Windows installers and binaries are
//! Authenticode-signed with an RFC 3161 timestamp, verification runs with
//! Get-AuthenticodeSignature, and the release fails closed when the signing
//! certificate is absent.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn require(text: &str, needle: &str, context: &str) {
    assert!(
        text.contains(needle),
        "{context} must contain {needle:?}"
    );
}

fn reject(text: &str, needle: &str, context: &str) {
    assert!(
        !text.contains(needle),
        "{context} must not contain {needle:?}"
    );
}

fn slice_between<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let begin = source
        .find(start)
        .unwrap_or_else(|| panic!("missing marker {start:?}"));
    let rest = &source[begin..];
    let finish = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing end marker {end:?} after {start:?}"));
    &rest[..finish]
}

#[test]
fn signing_scripts_fail_closed_and_verify_with_authenticode() {
    let import = read("scripts/windows-import-signing-cert.ps1");
    for needle in [
        "WINDOWS_CERT",
        "WINDOWS_CERT_PASSWORD",
        "Import-PfxCertificate",
        "Cert:\\CurrentUser\\My",
        "1.3.6.1.5.5.7.3.3",
        "NotAfter",
        "Remove-Item",
        "certificateThumbprint",
        "digestAlgorithm = 'sha256'",
        "timestampUrl",
        "WINDOWS_SIGN_CERT_THUMBPRINT",
        "WINDOWS_SIGN_CONF",
    ] {
        require(&import, needle, "windows-import-signing-cert.ps1");
    }
    reject(&import, "PRIVATE KEY", "windows-import-signing-cert.ps1");
    require(&import, "refusing to build an unsigned Windows release", "missing-cert refusal");

    let sign = read("scripts/windows-sign-artifacts.ps1");
    for needle in [
        "signtool.exe",
        "/fd SHA256",
        "/sha1 $Thumbprint",
        "/tr $TimestampUrl",
        "/td SHA256",
        "Get-AuthenticodeSignature",
        "Status -ne 'Valid'",
        "SignerCertificate",
        "TimeStamperCertificate",
        "throw",
    ] {
        require(&sign, needle, "windows-sign-artifacts.ps1");
    }
    require(&sign, "https://timestamp.digicert.com", "RFC 3161 timestamp default");

    let verify = read("scripts/windows-verify-authenticode.ps1");
    for needle in [
        "Get-AuthenticodeSignature",
        "Status",
        "SignerCertificate",
        "TimeStamperCertificate",
        "ExpectedThumbprint",
        "EvidencePath",
        "sha256",
        "generalbots.windows-authenticode-evidence/1",
        "verification failed",
    ] {
        require(&verify, needle, "windows-verify-authenticode.ps1");
    }
}

#[test]
fn release_workflow_fails_closed_and_signs_every_windows_artifact() {
    let workflow = read(".github/workflows/release.yml");
    reject(&workflow, "HAS_WINDOWS_CERT", "release.yml must not have an unsigned branch");
    reject(
        &workflow,
        "Set-AuthenticodeSignature",
        "release.yml must use the shared signing script",
    );
    require(
        &workflow,
        "WINDOWS_TIMESTAMP_URL: https://timestamp.digicert.com",
        "release.yml timestamp configuration",
    );
    let import_step = slice_between(
        &workflow,
        "- name: Import Windows code-signing certificate (required, #4796)",
        "- name: Install PostgreSQL client libraries (libpq)",
    );
    require(&import_step, "secrets.WINDOWS_CERT", "certificate secret wiring");
    require(&import_step, "secrets.WINDOWS_CERT_PASSWORD", "certificate password wiring");
    require(
        &import_step,
        "./scripts/windows-import-signing-cert.ps1",
        "certificate import script call",
    );
    reject(&import_step, "continue-on-error", "certificate import must fail the job");

    let package = slice_between(
        &workflow,
        "- name: Package MSI and NSIS installers",
        "- name: Collect Windows installers",
    );
    require(&package, "$env:WINDOWS_SIGN_CONF", "Tauri signing config passed to bundler");
    require(&package, "--bundles msi,nsis", "MSI and NSIS build");
    require(&package, "cargo tauri build failed", "bundler failure must fail the job");
    require(&package, "windows-sign-artifacts.ps1", "post-build binary signing");

    let installers = slice_between(
        &workflow,
        "- name: Sign final Windows installer artifacts (#4796)",
        "- name: Assemble release files",
    );
    for needle in [
        "dist\\generalbots-x64.msi",
        "generalbots-$version-windows-x64.msi",
        "dist\\generalbots-x64-setup.exe",
        "generalbots-$version-windows-x64-setup.exe",
        "windows-sign-artifacts.ps1",
    ] {
        require(installers, needle, "final installer signing");
    }

    let final_sign = slice_between(
        &workflow,
        "- name: Sign final Windows release binaries (#4796)",
        "- name: Verify Windows Authenticode signatures and record evidence (#4796)",
    );
    for needle in [
        "dist\\generalbots-x64.exe",
        "dist\\botserver-x64.exe",
        "dist\\botui-x64.exe",
        "dist\\generalbots.exe",
        "windows-sign-artifacts.ps1",
    ] {
        require(final_sign, needle, "final Windows binary signing");
    }

    let verify = slice_between(
        &workflow,
        "- name: Verify Windows Authenticode signatures and record evidence (#4796)",
        "- name: Verify the Windows binaries are PE images",
    );
    for needle in [
        "windows-verify-authenticode.ps1",
        "dist\\WINDOWS-AUTHENTICODE-EVIDENCE.json",
        "dist\\generalbots-x64.exe",
        "dist\\botserver-x64.exe",
        "dist\\botui-x64.exe",
        "dist\\generalbots.exe",
        "dist\\generalbots-x64.msi",
        "dist\\generalbots-x64-setup.exe",
        "generalbots-$version-windows-x64.msi",
        "generalbots-$version-windows-x64-setup.exe",
        "SHA256SUMS-windows.txt",
    ] {
        require(verify, needle, "Windows Authenticode verification");
    }

    require(
        &workflow,
        "require WINDOWS-AUTHENTICODE-EVIDENCE.json",
        "publish gate must require the signing evidence",
    );
}

#[test]
fn gblite_release_fails_closed_and_signs_final_msi() {
    let workflow = read(".github/workflows/gblite-release.yml");
    reject(&workflow, "HAS_WINDOWS_CERT", "gblite-release.yml must not be sign-conditional");
    reject(&workflow, "GBLITE_SIGN", "gblite-release.yml must not gate signing on a variable");
    reject(
        &workflow,
        "Set-AuthenticodeSignature",
        "gblite-release.yml must use the shared signing script",
    );
    require(
        &workflow,
        "WINDOWS_TIMESTAMP_URL: https://timestamp.digicert.com",
        "gblite timestamp configuration",
    );
    let import_step = slice_between(
        &workflow,
        "- name: Import Windows code-signing certificate (required, #4796)",
        "- name: Resolve the edition version",
    );
    require(&import_step, "secrets.WINDOWS_CERT", "gblite certificate secret wiring");
    require(
        &import_step,
        "secrets.WINDOWS_CERT_PASSWORD",
        "gblite certificate password wiring",
    );
    require(
        &import_step,
        "./scripts/windows-import-signing-cert.ps1",
        "gblite certificate import script",
    );

    let incus = slice_between(
        &workflow,
        "- name: Sign incus.exe (#4796)",
        "- name: Verify incus.exe is inside the bundle payload",
    );
    require(&incus, "windows-sign-artifacts.ps1", "incus signature");
    require(&incus, "incus.exe", "incus path");

    let package = slice_between(
        &workflow,
        "- name: Package the MSI installer",
        "- name: Verify licence files in the MSI bundle",
    );
    require(&package, "$env:WINDOWS_SIGN_CONF", "gblite Tauri signing config");
    require(&package, "cargo tauri build failed", "gblite bundler failure handling");

    let collect = slice_between(
        &workflow,
        "- name: Collect the release files",
        "- name: Software bill of materials (CycloneDX)",
    );
    for needle in [
        "windows-sign-artifacts.ps1",
        "windows-verify-authenticode.ps1",
        "dist\\WINDOWS-AUTHENTICODE-EVIDENCE.json",
        "generalbots-gblite-$v-windows-x64.msi",
        "generalbots-gblite-windows-x64.msi",
        "incus.exe",
        "status -ne 'Valid'",
    ] {
        require(collect, needle, "gblite final MSI signing/verification");
    }

    require(
        &workflow,
        "evidence=\"dist/WINDOWS-AUTHENTICODE-EVIDENCE.json\"",
        "gblite publish includes signing evidence",
    );
    require(
        &workflow,
        "assets=(\"$versioned\" \"$alias\" \"$sums\" \"$evidence\")",
        "gblite release assets list evidence",
    );
}

#[test]
fn docs_release_notes_and_fixtures_no_longer_claim_unsigned_installer() {
    for path in [
        "release-notes/gblite/1.0.0.json",
        "release-notes/gblite/1.0.1.json",
    ] {
        let notes = read(path);
        let parsed: serde_json::Value =
            serde_json::from_str(&notes).unwrap_or_else(|error| panic!("{path}: {error}"));
        assert!(parsed.get("sections").is_some(), "{path} must keep its sections");
        for needle in [
            "not digitally signed",
            "not have a digital signature",
            "sem assinatura digital",
            "SmartScreen",
        ] {
            reject(&notes, needle, path);
        }
    }

    let guide = read("botbook/src/09-security/signed-releases-provenance.md");
    for needle in [
        "## Windows Authenticode signing",
        "WINDOWS_CERT",
        "WINDOWS_CERT_PASSWORD",
        "Ownership, rotation and recovery",
        "Get-AuthenticodeSignature",
        "WINDOWS-AUTHENTICODE-EVIDENCE.json",
        "RFC 3161",
        "fails closed",
    ] {
        require(&guide, needle, "signed-releases-provenance.md");
    }
    reject(
        &guide,
        "workflow does not add Authenticode signatures to Windows installers",
        "signed-releases-provenance.md",
    );

    for path in [
        "security/assurance/release-evidence.example.json",
        "security/assurance/fixtures/release-evidence.partial-pending-sibling.json",
    ] {
        let fixture = read(path);
        reject(&fixture, "No Windows Authenticode signature is applied", path);
    }
}

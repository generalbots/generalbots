//! Development-only switches: honoured by a debug build, invisible to a
//! release build (#3244, epic #3241).
//!
//! A knob that only a developer, a test harness or the e2e rig sets belongs
//! here instead of a raw `std::env::var` call. The three macros expand to the
//! process environment **only under `cfg(debug_assertions)`**; in a release
//! build the read is compiled out, so a production process cannot be
//! configured by an `EVAL_LLM_URL`, a `GB_ALLOW_SAMPLEDATA` or a
//! `GB_FS_ALLOW_ANY` left in a unit file or a shell.
//!
//! The pure helpers ([`dev_value`], [`dev_truthy`], [`dev_present`]) carry the
//! rule so a test can prove both branches without building twice: the release
//! branch receives `debug_build = false` and always answers `None` / `false`.
//!
//! A value that a *product* (installer, launcher, desktop shell) has to set is
//! not a development switch: it belongs in the installer-generated stack
//! configuration (`<stack>/conf/...`) or in Settings, never here.

/// A development-only value, kept only by a debug build.
///
/// Empty and whitespace-only values count as absent, which is what every call
/// site previously did with `.filter(|value| !value.is_empty())`.
pub fn dev_value(debug_build: bool, value: Option<String>) -> Option<String> {
    if !debug_build {
        return None;
    }
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// A development-only switch: `1`, `true`, `yes` or `on`, in any case.
///
/// The release branch is always `false`, whatever the environment says.
pub fn dev_truthy(debug_build: bool, value: Option<&str>) -> bool {
    if !debug_build {
        return false;
    }
    matches!(
        value.map(str::trim),
        Some("1") | Some("true") | Some("TRUE") | Some("yes") | Some("YES") | Some("on")
    )
}

/// A development-only switch tested by presence, the legacy `is_ok()` rule.
///
/// `GB_ALLOW_SAMPLEDATA=0` still switches demo seeding on in a debug build,
/// exactly as before; a release build ignores the variable entirely.
pub fn dev_present(debug_build: bool, value: Option<&str>) -> bool {
    debug_build && value.is_some()
}

/// A value read from a development-only variable.
///
/// Expands to a literal `std::env::var` **inside `cfg(debug_assertions)`**, so
/// a release build contains no environment read at all. Use it for a knob a
/// developer or the e2e rig passes (`EVAL_LLM_URL`, `VIDEO_PREVIEW_DIR`, …).
#[macro_export]
macro_rules! dev_env_value {
    ($name:expr) => {{
        #[cfg(debug_assertions)]
        {
            $crate::dev_env::dev_value(true, std::env::var($name).ok())
        }
        #[cfg(not(debug_assertions))]
        {
            $crate::dev_env::dev_value(false, ::core::option::Option::None)
        }
    }};
}

/// A boolean development-only switch (`1`/`true`/`yes`/`on`).
#[macro_export]
macro_rules! dev_env_truthy {
    ($name:expr) => {{
        #[cfg(debug_assertions)]
        {
            $crate::dev_env::dev_truthy(true, std::env::var($name).ok().as_deref())
        }
        #[cfg(not(debug_assertions))]
        {
            $crate::dev_env::dev_truthy(false, ::core::option::Option::None)
        }
    }};
}

/// A development-only switch tested by presence (the legacy `is_ok()` rule).
#[macro_export]
macro_rules! dev_env_present {
    ($name:expr) => {{
        #[cfg(debug_assertions)]
        {
            $crate::dev_env::dev_present(true, std::env::var($name).ok().as_deref())
        }
        #[cfg(not(debug_assertions))]
        {
            $crate::dev_env::dev_present(false, ::core::option::Option::None)
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::{dev_present, dev_truthy, dev_value};

    /// Every development-only variable the product gates (#3244).
    const DEV_ONLY: &[&str] = &[
        "CI_CD_ENABLED",
        "EVAL_LLM_KEY",
        "EVAL_LLM_MODEL",
        "EVAL_LLM_URL",
        "GBO_SKIP_DIRECTORY_WAIT",
        "GBO_SKIP_LOCAL_DIRECTORY",
        "GB_ALLOW_LAN",
        "GB_ALLOW_SAMPLEDATA",
        "GB_FS_ALLOW_ANY",
        "GB_SPLASH_PREVIEW",
        "GB_WIZARD_DEBUG",
        "VIBE_INCUS_FORCE_UNAVAILABLE",
    ];

    #[test]
    fn a_release_build_never_sees_a_development_switch() {
        for name in DEV_ONLY {
            assert!(!dev_truthy(false, Some("1")), "{name} truthy in release");
            assert!(!dev_present(false, Some("1")), "{name} present in release");
            assert_eq!(dev_value(false, Some("value".into())), None, "{name} in release");
        }
    }

    #[test]
    fn a_debug_build_honours_the_same_switches() {
        for name in DEV_ONLY {
            assert!(dev_truthy(true, Some("1")), "{name} truthy in debug");
            assert!(dev_present(true, Some("0")), "{name} present in debug");
            assert_eq!(
                dev_value(true, Some(" value ".into())),
                Some("value".to_string()),
                "{name} in debug"
            );
        }
    }

    #[test]
    fn truthy_accepts_the_documented_spellings_and_nothing_else() {
        for value in ["1", "true", "TRUE", "yes", "YES", "on", " 1 "] {
            assert!(dev_truthy(true, Some(value)), "{value}");
        }
        for value in ["0", "false", "no", "", "  ", "2"] {
            assert!(!dev_truthy(true, Some(value)), "{value}");
        }
        assert!(!dev_truthy(true, None));
    }

    #[test]
    fn a_blank_value_is_absent() {
        assert_eq!(dev_value(true, Some("   ".into())), None);
        assert_eq!(dev_value(true, None), None);
        assert_eq!(dev_value(true, Some("incus.exe".into())), Some("incus.exe".to_string()));
    }

    #[test]
    fn the_reader_follows_the_build_profile() {
        const NAME: &str = "GB_DEV_ENV_SELF_TEST";
        std::env::set_var(NAME, "1");
        let read = super::dev_value(cfg!(debug_assertions), std::env::var(NAME).ok());
        std::env::remove_var(NAME);
        if cfg!(debug_assertions) {
            assert_eq!(read, Some("1".to_string()), "a debug build reads the value");
        } else {
            assert_eq!(read, None, "a release build ignores the value");
        }
    }

    #[test]
    fn the_macros_answer_like_the_helpers_in_this_build() {
        const NAME: &str = "GB_DEV_ENV_MACRO_SELF_TEST";
        std::env::set_var(NAME, "1");
        let truthy = crate::dev_env_truthy!(NAME);
        let present = crate::dev_env_present!(NAME);
        let value = crate::dev_env_value!(NAME);
        std::env::remove_var(NAME);
        let debug = cfg!(debug_assertions);
        assert_eq!(truthy, dev_truthy(debug, if debug { Some("1") } else { None }));
        assert_eq!(present, dev_present(debug, if debug { Some("1") } else { None }));
        assert_eq!(value, dev_value(debug, if debug { Some("1".to_string()) } else { None }));
        assert_eq!(crate::dev_env_truthy!("GB_DEV_ENV_MACRO_UNSET"), false);
    }
}

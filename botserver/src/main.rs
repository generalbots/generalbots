mod local_pair;

// Forward startup flags only. Commands such as `install vault --container`
// still belong to the installer, and explicit --role selects the old runtime.
fn is_platform_start(args: &[String]) -> bool {
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--noconsole" | "--container" => {}
            "--tenant"
                if args
                    .next()
                    .is_some_and(|v| !v.is_empty() && !v.starts_with('-')) => {}
            _ => return false,
        }
    }
    true
}

fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    // Explicit roles, administrative commands and single-binary installations
    // retain the compatibility boot path.
    // The desktop shell already provides the WebView. Its pinned sidecar
    // must never execute unvalidated binaries from the install directory.
    let desktop = std::env::var_os("GB_DESKTOP_SIDECAR").is_some();
    let local = is_platform_start(&args[1..]);
    if !desktop
        && !args.iter().any(|arg| arg == "--container")
        && (local || args[1..] == ["--role", "all"] || args[1..] == ["--role=all"])
    {
        local_pair::discover_stack()?;
    }
    if local && !desktop {
        let exe = std::env::current_exe()?;
        let sibling =
            |name: &str| exe.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let gateway = sibling("botgateway");
        let realtime = sibling("botrealtime");
        if gateway.exists()
            || realtime.exists()
            || exe.with_file_name("server-binaries.txt").exists()
        {
            for role in botcontracts::roles::ExecutionRole::ALL {
                let path = sibling(role.default_binary());
                if !path.is_file() {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        format!("incomplete server installation: missing {}", path.display()),
                    ));
                }
            }
            return local_pair::run(gateway, realtime, &args[1..]);
        }
    }
    bothttp_runtime::run(args)
}

#[cfg(test)]
mod tests {
    use super::is_platform_start;

    #[test]
    fn dispatches_only_normal_startup_to_the_platform() {
        let starts = |args: &str| {
            is_platform_start(
                &args
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        assert!(starts(""));
        assert!(starts("--noconsole"));
        assert!(starts("--container --tenant sample --noconsole"));
        assert!(!starts("install vault --container"));
        assert!(!starts("--provision-stack"));
        assert!(!starts("--role all"));
        assert!(!starts("--tenant --role"));
    }
}

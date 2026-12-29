use super::*;
use std::fs;
use std::net::TcpListener;
use std::os::fd::OwnedFd;
use std::process::Command;
use std::process::Stdio;
use uuid::Uuid;

fn git(args: &[&str], cwd: &Path) {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("launch git fixture command");
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[ignore = "takes at least 181 seconds to exercise the configurable clone deadline"]
fn delayed_large_clone_is_retryable_and_resume_restores_checkout() {
    let root = std::env::temp_dir().join(format!("vibe-4522-{}", Uuid::new_v4()));
    let remote = root.join("remote.git");
    let source = root.join("source");
    let clone = root.join("workspace/.clone-project");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(clone.parent().unwrap()).unwrap();
    git(&["init", "--bare", remote.to_str().unwrap()], &root);
    git(&["init", "-b", "main"], &source);
    git(&["config", "user.email", "uat@example.invalid"], &source);
    git(&["config", "user.name", "UAT"], &source);
    // More than 18k deterministic files make this a large checkout while
    // keeping the fixture local and independent of GitHub availability.
    for index in 0..19_226 {
        let path = source.join(format!("fixture/{index:05}.txt"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("fixture payload {index}\n")).unwrap();
    }
    git(&["add", "fixture"], &source);
    git(&["commit", "-m", "large fixture"], &source);
    git(
        &["remote", "add", "origin", remote.to_str().unwrap()],
        &source,
    );
    git(&["push", "origin", "main"], &source);

    git(&["symbolic-ref", "HEAD", "refs/heads/main"], &remote);
    // Complete the TCP handshake but withhold the Git greeting until the
    // clone deadline. Retry serves the same repository on the same port.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let remote_url = format!("git://{}/remote.git", listener.local_addr().unwrap());
    let options = CheckoutOptions {
        clone_timeout_secs: 181,
        import_push_timeout_secs: DEFAULT_IMPORT_PUSH_TIMEOUT_SECS,
        clone_depth: None,
    };
    let start = Instant::now();
    let clone_result = crate::harness::cmd::run(
        "git",
        &clone_args(&remote_url, &clone, options),
        clone.parent().unwrap(),
        options.clone_timeout_secs,
    );
    let elapsed = start.elapsed().as_secs();
    assert!(matches!(clone_result, Err(GuardError::Timeout)));
    assert!(elapsed >= 180, "timeout fired too early: {elapsed}s");
    assert!(temp_has_matching_origin(&clone, &remote_url));
    let detail = clone_timeout_error(
        &remote_url,
        elapsed,
        options.clone_timeout_secs,
        dir_stats(&clone),
    );
    assert!(detail.contains("workspace kept — retry the import to resume"));
    assert!(detail.contains("partial checkout"));

    drop(listener.accept().unwrap());
    let server = std::thread::spawn(move || {
        // fetch, then remote set-head -a.
        for _ in 0..2 {
            let (socket, _) = listener.accept().unwrap();
            let input = OwnedFd::from(socket.try_clone().unwrap());
            let output = OwnedFd::from(socket);
            let status = Command::new("git")
                .args(["daemon", "--inetd", "--export-all", "--strict-paths"])
                .arg(format!(
                    "--base-path={}",
                    remote.parent().unwrap().display()
                ))
                .arg(&remote)
                .stdin(Stdio::from(input))
                .stdout(Stdio::from(output))
                .status()
                .unwrap();
            assert!(status.success());
        }
    });
    resume_partial_clone(&clone, &remote_url, options).unwrap();
    server.join().unwrap();
    assert_eq!(fs::read_dir(clone.join("fixture")).unwrap().count(), 19_226);
    assert!(dir_stats(&clone).files >= 19_226);
    let _ = fs::remove_dir_all(root);
}

use super::*;

#[test]
pub(super) fn runs_git_version() {
    let dir = std::env::temp_dir();
    let out = run("git", &["--version".to_string()], &dir, 10);
    match out {
        Ok(o) => {
            assert_eq!(o.exit_code, Some(0));
            assert!(o.stdout.contains("git version"));
        }
        Err(e) => panic!("git run failed: {e:?}"),
    }
}

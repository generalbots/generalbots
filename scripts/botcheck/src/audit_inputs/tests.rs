    use super::*;

    fn expected() -> (Vec<Vec<String>>, Vec<String>) {
        (
            vec![
                vec!["Cargo.lock".to_string()],
                vec![
                    "botui/ui/suite/js/vendor/package-lock.json".to_string(),
                    "botbook/site/package-lock.json".to_string(),
                ],
            ],
            vec![
                "botmodels/requirements.txt".to_string(),
                "botmodels/requirements-barcode.txt".to_string(),
                "botmodels/requirements-jupyter.txt".to_string(),
            ],
        )
    }

    const GOOD: &str = r#"jobs:
  test:
    steps:
      - run: |
          osv-scanner scan source \
            --lockfile Cargo.lock \
            --format json --output-file /tmp/r.json || true
          osv-scanner scan source --lockfile botbook/site/package-lock.json \
            --lockfile botui/ui/suite/js/vendor/package-lock.json --format json || true
          /tmp/venv/bin/pip-audit -r botmodels/requirements.txt \
            --requirement botmodels/requirements-jupyter.txt \
            --requirement botmodels/requirements-barcode.txt --format json || true
"#;

    #[test]
    fn sequence_step_excludes_sibling_fields() {
        let workflow = "steps:\n  - run: |\n      echo ok\n    env:\n      osv-scanner scan --lockfile bogus\n  - run: echo next";
        assert_eq!(workflow_commands(workflow), [vec!["echo", "ok"], vec!["echo", "next"]]);
    }

    #[test]
    fn reordering_and_wrapping_are_accepted() {
        let (osv, pip) = expected();
        assert!(audit_coverage_errors("github security", GOOD, &osv, &pip).is_empty());
    }

    #[test]
    fn comment_path_cannot_satisfy_input() {
        let (osv, pip) = expected();
        let broken = GOOD.replace(
            "--lockfile botbook/site/package-lock.json \\",
            "# --lockfile botbook/site/package-lock.json \\",
        );
        let errors = audit_coverage_errors("forgejo security", &broken, &osv, &pip);
        assert!(errors.iter().any(|error| error.contains("forgejo security")));
        assert!(errors
            .iter()
            .any(|error| error.contains("botbook/site/package-lock.json")));
    }

    #[test]
    fn duplicate_input_is_detected() {
        let (osv, pip) = expected();
        let duplicate = GOOD.replace(
            "--requirement botmodels/requirements-jupyter.txt \\",
            "--requirement botmodels/requirements-jupyter.txt \\\n            --requirement botmodels/requirements-barcode.txt \\",
        );
        let errors = audit_coverage_errors("github advisory-draft", &duplicate, &osv, &pip);
        assert!(errors
            .iter()
            .any(|error| error.contains("requirements-barcode.txt")));
    }

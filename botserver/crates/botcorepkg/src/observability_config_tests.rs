use super::*;
use crate::infra_defaults::InfraDefaults;

fn defaults() -> InfraDefaults {
    InfraDefaults::for_single_host("example.org", LOOPBACK_HOST)
}

fn inputs() -> VectorConfigInputs {
    VectorConfigInputs::from_defaults(&defaults())
}

#[test]
fn rendered_pipeline_has_sources_transforms_sinks_and_a_loopback_api() {
    let config = render_vector_config(&inputs());
    assert!(config.starts_with(GENERATED_MARKER));
    assert!(config.contains("# Tenant: example.org"));
    assert!(config.contains("enabled = true"));
    assert!(config.contains("address = \"127.0.0.1:8686\""));
    assert!(config.contains("[sources.host_metrics]"));
    assert!(config.contains("[sources.botserver_logs]"));
    assert!(config.contains("[transforms.logs_tagged]"));
    assert!(config.contains(".platform_domain = \"example.org\""));
    assert!(config.contains(".platform_role = \"system\""));
    assert!(config.contains("[sinks.local_file]"));
    assert!(config.contains("[sinks.prometheus]"));
    assert!(config.contains("\"/opt/gbo/logs/*.log\""));
    assert!(config.contains("\"/opt/gbo/logs/*/stdout.log\""));
    assert!(config.contains("\"/opt/gbo/data/observability/%Y-%m-%d.log\""));
    assert!(config.contains("after_modified_time_secs = 604800"));
    assert!(!config.contains("0.0.0.0"));
    assert!(!config.contains("http://"));
    assert!(!config.contains("token"));
    assert!(!config.contains("password"));
    validate_rendered(&config).expect("rendered config must validate");
}

#[test]
fn rendering_is_deterministic() {
    assert_eq!(
        render_vector_config(&inputs()),
        render_vector_config(&inputs())
    );
}

#[test]
fn the_container_pipeline_uses_the_container_stack_root() {
    let config = render_vector_config(&VectorConfigInputs::new(
        CONTAINER_STACK_PATH,
        "example.org",
    ));
    assert!(config.contains("\"/opt/gbo/logs/*.log\""));
    assert!(config.contains("\"/opt/gbo/logs/*/stdout.log\""));
    assert!(config.contains("\"/opt/gbo/data/observability/%Y-%m-%d.log\""));
    assert!(config.contains("address = \"127.0.0.1:8686\""));
    validate_rendered(&config).expect("container config must validate");
}

#[test]
fn rewriting_identical_bytes_is_a_no_op() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("monitoring").join("vector.toml");
    let rendered = render_vector_config(&inputs());

    assert_eq!(
        write_vector_config(&path, &rendered).expect("first write"),
        VectorConfigOutcome::Written
    );
    let first = std::fs::read_to_string(&path).expect("read first");
    assert_eq!(
        write_vector_config(&path, &rendered).expect("second write"),
        VectorConfigOutcome::Unchanged
    );
    assert_eq!(std::fs::read_to_string(&path).expect("read second"), first);
}

#[test]
fn a_user_edited_file_is_backed_up_before_replacement() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("monitoring").join("vector.toml");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    std::fs::write(
        &path,
        "# my own pipeline\n[sinks.console]\ntype = \"console\"\n",
    )
    .expect("write user file");

    let rendered = render_vector_config(&inputs());
    let outcome = write_vector_config(&path, &rendered).expect("write generated");
    let backup = match outcome {
        VectorConfigOutcome::WrittenWithBackup(path) => path,
        other => {
            assert!(false, "a differing file must be backed up, got {other:?}");
            return;
        }
    };
    assert_eq!(
        std::fs::read_to_string(&backup).expect("read backup"),
        "# my own pipeline\n[sinks.console]\ntype = \"console\"\n"
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("read generated"),
        rendered
    );
}

#[test]
fn malformed_generated_config_fails_validation_without_panicking() {
    let malformed = "[api\nenabled = true";
    let error = validate_rendered(malformed).expect_err("malformed TOML must fail");
    assert!(error.contains("not valid TOML"), "{error}");

    let wildcard = "[api]\nenabled = true\naddress = \"127.0.0.1:8686\"\n\
                    [sources.x]\ntype = \"file\"\ninclude = [\"/tmp/x\"]\n\
                    [sinks.y]\ntype = \"prometheus_exporter\"\ninputs = [\"x\"]\n\
                    address = \"0.0.0.0:9000\"\n";
    let error = validate_rendered(wildcard).expect_err("wildcard bind must fail");
    assert!(error.contains("not loopback"), "{error}");
}

#[test]
fn ensure_creates_the_file_and_its_directories() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = ensure_vector_config(dir.path()).expect("ensure config");
    assert_eq!(path, vector_config_path(&dir.path().join("conf")));
    assert!(path.is_file());
    assert!(dir.path().join("logs").is_dir());
    assert!(dir.path().join("data/observability/vector/state").is_dir());

    let content = std::fs::read_to_string(&path).expect("read config");
    assert!(content.contains(&dir.path().join("logs").to_string_lossy().replace('\\', "/")));
    assert_eq!(vector_health_url(), "http://127.0.0.1:8686/health");
}

use super::*;
use crate::observability_config::{vector_health_url, VECTOR_API_PORT, VECTOR_PROMETHEUS_PORT};

pub fn register_observability(components: &mut HashMap<String, ComponentConfig>) {
    // The probe is derived from the same constants the renderer writes into
    // `conf/monitoring/vector.toml`, so `check_cmd` can never drift from the
    // real `[api] address` again (it used to be `/health`, with no scheme or
    // host, and always failed).
    let health_url = vector_health_url();
    components.insert(
        "observability".to_string(),
        ComponentConfig {
            name: "observability".to_string(),
            // 8686: Vector API serving `GET /health`; 8687: Prometheus exporter.
            ports: vec![VECTOR_API_PORT, VECTOR_PROMETHEUS_PORT],
            dependencies: vec!["timeseries_db".to_string()],
            linux_packages: vec![],
            macos_packages: vec![],
            windows_packages: vec![],
            download_url: get_component_url("observability"),
            binary_name: Some("vector".to_string()),
            // #3111 — `botcorepkg::observability_config` renders the pipeline
            // before the binary is fetched (host side for a local install,
            // pushed into the container for a container install); these mkdirs
            // make the paths exist first.
            pre_install_cmds_linux: vec![
                "mkdir -p {{CONF_PATH}}/monitoring".to_string(),
                "mkdir -p {{DATA_PATH}}/vector".to_string(),
            ],
            // The installer then validates it with Vector itself and fails the
            // install with the validator output.
            // Vector 0.61 ships the binary and its config under a `bin/` and
            // `config/` pair inside the archive, while older releases kept it
            // at the root; resolve whichever exists instead of failing the
            // whole install on the layout change (#3183).
            post_install_cmds_linux: vec![
                "sh -c 'V={{BIN_PATH}}/vector; [ -x \"$V\" ] || V={{BIN_PATH}}/bin/vector; \"$V\" validate --no-environment {{CONF_PATH}}/monitoring/vector.toml'".to_string(),
            ],
            pre_install_cmds_macos: vec![
                "mkdir -p {{CONF_PATH}}/monitoring".to_string(),
                "mkdir -p {{DATA_PATH}}/vector".to_string(),
            ],
            post_install_cmds_macos: vec![
                "sh -c 'V={{BIN_PATH}}/vector; [ -x \"$V\" ] || V={{BIN_PATH}}/bin/vector; \"$V\" validate --no-environment {{CONF_PATH}}/monitoring/vector.toml'".to_string(),
            ],
            pre_install_cmds_windows: vec![],
            post_install_cmds_windows: vec![
                "if exist {{BIN_PATH}}\\vector.exe ({{BIN_PATH}}\\vector.exe validate --no-environment {{CONF_PATH}}\\monitoring\\vector.toml) else ({{BIN_PATH}}\\bin\\vector.exe validate --no-environment {{CONF_PATH}}\\monitoring\\vector.toml)"
                    .to_string(),
            ],
            env_vars: HashMap::new(),
            data_download_list: Vec::new(),
            exec_cmd: "sh -c 'V={{BIN_PATH}}/vector; [ -x \"$V\" ] || V={{BIN_PATH}}/bin/vector; exec \"$V\" --config {{CONF_PATH}}/monitoring/vector.toml'"
                .to_string(),
            check_cmd: format!("curl -f -s --connect-timeout 2 -m 5 {health_url} >/dev/null 2>&1"),
            exec_cmd_windows: Some(
                "start /B {{BIN_PATH}}\\vector.exe --config {{CONF_PATH}}\\monitoring\\vector.toml"
                    .to_string(),
            ),
            check_cmd_windows: Some(format!(
                "curl -f -s --connect-timeout 2 -m 5 {health_url} >NUL 2>&1"
            )),
            container: None,
        },
    );
}

pub fn register_host(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "host".to_string(),
        ComponentConfig {
            name: "host".to_string(),
            ports: vec![],
            dependencies: vec![],
            linux_packages: vec![],
            macos_packages: vec![],
            windows_packages: vec![],
            download_url: None,
            binary_name: None,
            pre_install_cmds_linux: vec![
                "echo 'net.ipv4.ip_forward=1' | tee -a /etc/sysctl.conf".to_string(),
                "sysctl -p".to_string(),
            ],
            post_install_cmds_linux: vec![
                "incus admin init --dump >/dev/null 2>&1 || incus admin init --auto".to_string(),
                "incus storage show default >/dev/null 2>&1 || incus storage create default dir".to_string(),
                "incus profile device show default root >/dev/null 2>&1 || incus profile device add default root disk path=/ pool=default".to_string(),
                "incus profile device show default | grep incus-sock >/dev/null 2>&1 || incus profile device add default incus-sock proxy connect=unix:/var/lib/incus/unix.socket listen=unix:/tmp/incus.sock bind=container uid=0 gid=0 mode=0660".to_string(),
            ],
            pre_install_cmds_macos: vec![],
            post_install_cmds_macos: vec![],
            pre_install_cmds_windows: vec![],
            post_install_cmds_windows: vec![],
            env_vars: HashMap::new(),
            data_download_list: Vec::new(),
            exec_cmd: "".to_string(),
            check_cmd: "".to_string(),
            exec_cmd_windows: None,
            check_cmd_windows: None,
            container: None,
        },
    );
}

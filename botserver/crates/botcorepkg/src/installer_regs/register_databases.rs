use super::*;

pub fn register_vector_db(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "vector_db".to_string(),
        ComponentConfig {
            name: "vector_db".to_string(),
            ports: vec![6334],
            dependencies: vec![],
            linux_packages: vec![],
            macos_packages: vec![],
            windows_packages: vec![],
            download_url: get_component_url("vector_db"),
            binary_name: Some("qdrant".to_string()),
            pre_install_cmds_linux: vec![],
            post_install_cmds_linux: vec![],
            pre_install_cmds_macos: vec![],
            post_install_cmds_macos: vec![],
            pre_install_cmds_windows: vec![
                "if not exist {{DATA_PATH}} mkdir {{DATA_PATH}}".to_string(),
                "if not exist {{LOGS_PATH}} mkdir {{LOGS_PATH}}".to_string(),
                // #2817 — never pre-create an unauthenticated, all-interfaces
                // config here; PackageManager::start writes the authenticated,
                // loopback-only config on every platform.
                "if not exist {{CONF_PATH}}\\vector_db mkdir {{CONF_PATH}}\\vector_db".to_string(),
            ],
            post_install_cmds_windows: vec![],
            env_vars: HashMap::new(),
            data_download_list: Vec::new(),
            exec_cmd: "nohup {{BIN_PATH}}/qdrant --config-path {{CONF_PATH}}/vector_db/config.yaml > {{LOGS_PATH}}/qdrant.log 2>&1 &".to_string(),
            check_cmd: "pgrep -x qdrant >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("start /B {{BIN_PATH}}\\qdrant.exe --config-path {{CONF_PATH}}\\vector_db\\config.yaml > {{LOGS_PATH}}\\qdrant.log 2>&1".to_string()),
            check_cmd_windows: Some("tasklist /FI \"IMAGENAME eq qdrant*\" 2>NUL | findstr /I \"qdrant\" >NUL".to_string()),
            container: None,
        },
    );
}

pub fn register_timeseries_db(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "timeseries_db".to_string(),
        ComponentConfig {
            name: "timeseries_db".to_string(),
            ports: vec![8086, 8083],
            dependencies: vec![],
            linux_packages: vec![],
            macos_packages: vec![],
            windows_packages: vec![],
            download_url: get_component_url("timeseries_db"),
            binary_name: Some("influxd".to_string()),
            pre_install_cmds_linux: vec![
                "mkdir -p {{DATA_PATH}}/timeseries".to_string(),
                "mkdir -p {{CONF_PATH}}/timeseries".to_string(),
            ],
            post_install_cmds_linux: vec![
                // InfluxDB's release archive ships `influxd` only since 2.1:
                // the bundled `influx` CLI the old command called does not
                // exist, so every install aborted with "No such file or
                // directory". Use the CLI when a host has it, otherwise
                // onboard through the HTTP API on a throwaway process.
                concat!(
                    "sh -c 'if [ -x {{BIN_PATH}}/influx ]; then ",
                    "{{BIN_PATH}}/influx setup --org system --bucket metrics --username admin ",
                    "--password \"{{GENERATED_PASSWORD}}\" --force; else ",
                    "D={{DATA_PATH}}/timeseries; ",
                    "{{BIN_PATH}}/influxd --bolt-path=$D/influxd.bolt --engine-path=$D/engine ",
                    "--http-bind-address=127.0.0.1:8086 >$D/setup.log 2>&1 & P=$!; ",
                    "for i in $(seq 1 40); do curl -sf http://127.0.0.1:8086/health >/dev/null && break; sleep 1; done; ",
                    "curl -s -o /dev/null -X POST http://127.0.0.1:8086/api/v2/setup ",
                    "-H \"Content-Type: application/json\" ",
                    "-d \"{\\\"username\\\":\\\"admin\\\",\\\"password\\\":\\\"{{GENERATED_PASSWORD}}\\\",",
                    "\\\"org\\\":\\\"system\\\",\\\"bucket\\\":\\\"metrics\\\"}\"; ",
                    "kill $P 2>/dev/null; wait $P 2>/dev/null; fi'"
                )
                .to_string(),
            ],
            pre_install_cmds_macos: vec![
                "mkdir -p {{DATA_PATH}}/timeseries".to_string(),
            ],
            post_install_cmds_macos: vec![],
            pre_install_cmds_windows: vec![],
            post_install_cmds_windows: vec![],
            env_vars: {
                let mut env = HashMap::new();
                env.insert("INFLUXD_ENGINE_PATH".to_string(), "{{DATA_PATH}}/timeseries/engine".to_string());
                env.insert("INFLUXD_BOLT_PATH".to_string(), "{{DATA_PATH}}/timeseries/influxd.bolt".to_string());
                env.insert("INFLUXD_HTTP_BIND_ADDRESS".to_string(), ":8086".to_string());
                env.insert("INFLUXD_REPORTING_DISABLED".to_string(), "true".to_string());
                env
            },
            data_download_list: Vec::new(),
            exec_cmd: "{{BIN_PATH}}/influxd --bolt-path={{DATA_PATH}}/timeseries/influxd.bolt --engine-path={{DATA_PATH}}/timeseries/engine --http-bind-address=:8086".to_string(),
            check_cmd: "curl -f --connect-timeout 2 -m 5 /health >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("start /B {{BIN_PATH}}\\influxd.exe --bolt-path={{DATA_PATH}}\\timeseries\\influxd.bolt --engine-path={{DATA_PATH}}\\timeseries\\engine --http-bind-address=:8086".to_string()),
            check_cmd_windows: Some("curl -f --connect-timeout 2 -m 5 http://localhost:8086/health >NUL 2>&1".to_string()),
            container: None,
        },
    );
}


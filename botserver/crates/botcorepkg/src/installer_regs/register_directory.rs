use super::*;

pub fn register_directory(components: &mut HashMap<String, ComponentConfig>) {
    // A single-node rootless stack can identify itself by hostname when the
    // runner prohibits enumerating network interfaces.
    let machine_identification = if std::env::var("GB_ROOTLESS_WEB").as_deref() == Ok("1") {
        "export ZITADEL_MACHINE_IDENTIFICATION_PRIVATEIP_ENABLED=false ZITADEL_MACHINE_IDENTIFICATION_WEBHOOK_ENABLED=false ZITADEL_MACHINE_IDENTIFICATION_HOSTNAME_ENABLED=true; "
    } else {
        ""
    };
    components.insert(
        "directory".to_string(),
        ComponentConfig {
            name: "directory".to_string(),
            ports: vec![8300],
            dependencies: vec!["tables".to_string()],
            linux_packages: Vec::new(),
            macos_packages: Vec::new(),
            windows_packages: Vec::new(),
            download_url: get_component_url("directory"),
            binary_name: Some("zitadel".to_string()),
            pre_install_cmds_linux: vec![
                "mkdir -p {{CONF_PATH}}/directory".to_string(),
                "mkdir -p {{LOGS_PATH}}".to_string(),
                concat!(
                    "cat > {{CONF_PATH}}/directory/zitadel-init-steps.yaml << 'STEPSEOF'\n",
                    "FirstInstance:\n",
                    "  MachineKeyPath: {{CONF_PATH}}/directory/machine-key.json\n",
                    "  PatPath: {{CONF_PATH}}/directory/admin-pat.txt\n",
                    "  Org:\n",
                    "    Name: General Bots\n",
                    "    Machine:\n",
                    "      Machine:\n",
                    "        Username: gb-service-account\n",
                    "        Name: General Bots Service Account\n",
                    "      MachineKey:\n",
                    "        Type: 1\n",
                    "      Pat:\n",
                    "        ExpirationDate: '2099-01-01T00:00:00Z'\n",
                    "STEPSEOF",
                ).to_string(),
            ],
            post_install_cmds_linux: vec![
                // Idempotent and fail-closed: an existing `zitadel` role must
                // receive the password resolved for this install, otherwise
                // Zitadel starts with a stale credential and never becomes
                // ready (auth failure 28P01). The old `grep -v || true`
                // masked exactly that failure.
                concat!(
                    "PGPASSWORD='{{DB_PASSWORD}}' {{STACK_PATH}}/bin/tables/bin/psql ",
                    "-h localhost -p 5432 -U gbuser -d postgres -v ON_ERROR_STOP=1 ",
                    "-c \"DO \\$zitadel\\$ BEGIN IF NOT EXISTS ",
                    "(SELECT FROM pg_roles WHERE rolname = 'zitadel') THEN ",
                    "CREATE ROLE zitadel WITH LOGIN; END IF; END \\$zitadel\\$;\" ",
                    "-c \"ALTER ROLE zitadel WITH LOGIN PASSWORD '{{ZITADEL_PASSWORD}}';\""
                ).to_string(),
                "PGPASSWORD='{{DB_PASSWORD}}' {{STACK_PATH}}/bin/tables/bin/psql -h localhost -p 5432 -U gbuser -d postgres -c \"CREATE DATABASE zitadel WITH OWNER zitadel\" 2>&1 | grep -v 'already exists' || true".to_string(),
                "PGPASSWORD='{{DB_PASSWORD}}' {{STACK_PATH}}/bin/tables/bin/psql -h localhost -p 5432 -U gbuser -d postgres -c \"GRANT ALL PRIVILEGES ON DATABASE zitadel TO zitadel\" 2>&1 || true".to_string(),
                concat!(
                    "{{MACHINE_IDENTIFICATION}}",
                    "ZITADEL_PORT=8300 ",
                    "ZITADEL_DATABASE_POSTGRES_HOST=localhost ",
                    "ZITADEL_DATABASE_POSTGRES_PORT=5432 ",
                    "ZITADEL_DATABASE_POSTGRES_DATABASE=zitadel ",
                    "ZITADEL_DATABASE_POSTGRES_USER_USERNAME=zitadel ",
                    "ZITADEL_DATABASE_POSTGRES_USER_PASSWORD={{ZITADEL_PASSWORD}} ",
                    "ZITADEL_DATABASE_POSTGRES_USER_SSL_MODE=disable ",
                    "ZITADEL_DATABASE_POSTGRES_ADMIN_USERNAME=gbuser ",
                    "ZITADEL_DATABASE_POSTGRES_ADMIN_PASSWORD={{DB_PASSWORD}} ",
                    "ZITADEL_DATABASE_POSTGRES_ADMIN_SSL_MODE=disable ",
                    "ZITADEL_EXTERNALSECURE=false ",
                    "ZITADEL_EXTERNALDOMAIN=localhost ",
                    "ZITADEL_EXTERNALPORT=8300 ",
                    "ZITADEL_TLS_ENABLED=false ",
                    "nohup {{BIN_PATH}}/zitadel start-from-init ",
                    "--masterkey MasterkeyNeedsToHave32Characters ",
                    "--tlsMode disabled ",
                    "--steps {{CONF_PATH}}/directory/zitadel-init-steps.yaml ",
                    "> {{LOGS_PATH}}/zitadel.log 2>&1 &",
                ).replace("{{MACHINE_IDENTIFICATION}}", machine_identification),
                "for i in $(seq 1 120); do curl -sf http://localhost:8300/debug/healthz && echo 'Zitadel is ready!' && break || sleep 2; done".to_string(),
                "echo 'Waiting for PAT token in logs...'; for i in $(seq 1 30); do sync; if grep -q -E '^[A-Za-z0-9_-]{40,}$' {{LOGS_PATH}}/zitadel.log 2>/dev/null; then echo \"PAT token found in logs after $((i*2)) seconds\"; break; fi; sleep 2; done".to_string(),
                "if [ ! -f '{{CONF_PATH}}/directory/admin-pat.txt' ]; then grep -E '^[A-Za-z0-9_-]{40,}$' {{LOGS_PATH}}/zitadel.log 2>/dev/null | head -1 > {{CONF_PATH}}/directory/admin-pat.txt && echo 'PAT extracted from logs' || echo 'Could not extract PAT from logs'; fi".to_string(),
                "sync; sleep 1; if [ -f '{{CONF_PATH}}/directory/admin-pat.txt' ] && [ -s '{{CONF_PATH}}/directory/admin-pat.txt' ]; then echo 'PAT token created successfully'; cat {{CONF_PATH}}/directory/admin-pat.txt; else echo 'WARNING: PAT file not found or empty'; fi".to_string(),
                "chmod 600 {{CONF_PATH}}/directory/admin-pat.txt {{CONF_PATH}}/directory/machine-key.json {{CONF_PATH}}/system/directory_config.json 2>/dev/null || true".to_string(),
                "chmod 700 {{CONF_PATH}}/directory 2>/dev/null || true".to_string(),
            ],
            pre_install_cmds_macos: vec![
                "mkdir -p {{CONF_PATH}}/directory".to_string(),
            ],
            post_install_cmds_macos: Vec::new(),
            pre_install_cmds_windows: vec![
                "if not exist {{DATA_PATH}} mkdir {{DATA_PATH}}".to_string(),
                "if not exist {{CONF_PATH}}\\directory mkdir {{CONF_PATH}}\\directory".to_string(),
                "if not exist {{LOGS_PATH}}\\directory mkdir {{LOGS_PATH}}\\directory".to_string(),
                // Mirror the Linux steps file exactly: Zitadel v4 requires
                // `Org.Name`, and `MachineKey`/`Pat` are siblings of the inner
                // `Machine` under `Org.Machine`. The previous Windows file
                // omitted the org name and nested the key/PAT one level too
                // deep, so setup "completed" without creating the machine key
                // or the admin PAT, and the assistant could never build its
                // OAuth client.
                "echo FirstInstance: > {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo   MachineKeyPath: {{CONF_PATH}}\\directory\\machine-key.json >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo   PatPath: {{CONF_PATH}}\\directory\\admin-pat.txt >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo   Org: >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo     Name: General Bots >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo     Machine: >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo       Machine: >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo         Username: gb-service-account >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo         Name: General Bots Service Account >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo       MachineKey: >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo         Type: 1 >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo       Pat: >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
                "echo         ExpirationDate: '2099-01-01T00:00:00Z' >> {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml".to_string(),
            ],
            post_install_cmds_windows: vec![
                "if exist {{BIN_PATH}}\\zitadel (ren {{BIN_PATH}}\\zitadel zitadel.exe)".to_string(),
                "set \"PGPASSWORD={{DB_PASSWORD}}\" && set \"PGCONNECT_TIMEOUT=5\" && set \"PGOPTIONS=-c statement_timeout=30000\" && \"{{STACK_PATH}}\\bin\\tables\\bin\\psql.exe\" -w -v ON_ERROR_STOP=1 -h localhost -p 5432 -U gbuser -d postgres -c \"DO $$ BEGIN IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = 'zitadel') THEN CREATE ROLE zitadel WITH LOGIN PASSWORD '{{ZITADEL_PASSWORD}}'; END IF; END $$;\"".to_string(),
                "set \"PGPASSWORD={{DB_PASSWORD}}\" && set \"PGCONNECT_TIMEOUT=5\" && set \"PGOPTIONS=-c statement_timeout=30000\" && \"{{STACK_PATH}}\\bin\\tables\\bin\\psql.exe\" -w -v ON_ERROR_STOP=1 -h localhost -p 5432 -U gbuser -d postgres -tAc \"SELECT 1 FROM pg_database WHERE datname = 'zitadel'\" | findstr /R \"^1$\" >NUL || (set \"PGPASSWORD={{DB_PASSWORD}}\" && set \"PGCONNECT_TIMEOUT=5\" && set \"PGOPTIONS=-c statement_timeout=30000\" && \"{{STACK_PATH}}\\bin\\tables\\bin\\psql.exe\" -w -v ON_ERROR_STOP=1 -h localhost -p 5432 -U gbuser -d postgres -c \"CREATE DATABASE zitadel WITH OWNER zitadel\")".to_string(),
                "set \"PGPASSWORD={{DB_PASSWORD}}\" && set \"PGCONNECT_TIMEOUT=5\" && set \"PGOPTIONS=-c statement_timeout=30000\" && \"{{STACK_PATH}}\\bin\\tables\\bin\\psql.exe\" -w -v ON_ERROR_STOP=1 -h localhost -p 5432 -U gbuser -d postgres -c \"GRANT ALL PRIVILEGES ON DATABASE zitadel TO zitadel\"".to_string(),
            ],
            env_vars: HashMap::from([
                ("ZITADEL_PORT".to_string(), "8300".to_string()),
                ("ZITADEL_EXTERNALSECURE".to_string(), "false".to_string()),
                ("ZITADEL_EXTERNALDOMAIN".to_string(), "localhost".to_string()),
                ("ZITADEL_EXTERNALPORT".to_string(), "8300".to_string()),
                ("ZITADEL_TLS_ENABLED".to_string(), "false".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_HOST".to_string(), "localhost".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_PORT".to_string(), "5432".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_DATABASE".to_string(), "zitadel".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_USER_USERNAME".to_string(), "zitadel".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_USER_PASSWORD".to_string(), "{{ZITADEL_PASSWORD}}".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_USER_SSL_MODE".to_string(), "disable".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_ADMIN_USERNAME".to_string(), "gbuser".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_ADMIN_PASSWORD".to_string(), "$DB_PASSWORD".to_string()),
                ("ZITADEL_DATABASE_POSTGRES_ADMIN_SSL_MODE".to_string(), "disable".to_string()),
            ]),
            data_download_list: Vec::new(),
            exec_cmd: concat!(
                "{{MACHINE_IDENTIFICATION}}",
                "if [ -f {{CONF_PATH}}/directory/admin-pat.txt ]; then ",
                "ZITADEL_PORT=8300 ",
                "ZITADEL_DATABASE_POSTGRES_HOST=localhost ",
                "ZITADEL_DATABASE_POSTGRES_PORT=5432 ",
                "ZITADEL_DATABASE_POSTGRES_DATABASE=zitadel ",
                "ZITADEL_DATABASE_POSTGRES_USER_USERNAME=zitadel ",
                "ZITADEL_DATABASE_POSTGRES_USER_PASSWORD={{ZITADEL_PASSWORD}} ",
                "ZITADEL_DATABASE_POSTGRES_USER_SSL_MODE=disable ",
                "ZITADEL_EXTERNALSECURE=false ",
                "ZITADEL_EXTERNALDOMAIN=localhost ",
                "ZITADEL_EXTERNALPORT=8300 ",
                "ZITADEL_TLS_ENABLED=false ",
                "nohup {{BIN_PATH}}/zitadel start ",
                "--masterkey MasterkeyNeedsToHave32Characters ",
                "--tlsMode disabled ",
                "> {{LOGS_PATH}}/zitadel.log 2>&1 & ",
                "else ",
                "ZITADEL_PORT=8300 ",
                "ZITADEL_DATABASE_POSTGRES_HOST=localhost ",
                "ZITADEL_DATABASE_POSTGRES_PORT=5432 ",
                "ZITADEL_DATABASE_POSTGRES_DATABASE=zitadel ",
                "ZITADEL_DATABASE_POSTGRES_USER_USERNAME=zitadel ",
                "ZITADEL_DATABASE_POSTGRES_USER_PASSWORD={{ZITADEL_PASSWORD}} ",
                "ZITADEL_DATABASE_POSTGRES_USER_SSL_MODE=disable ",
                "ZITADEL_DATABASE_POSTGRES_ADMIN_USERNAME=gbuser ",
                "ZITADEL_DATABASE_POSTGRES_ADMIN_PASSWORD={{DB_PASSWORD}} ",
                "ZITADEL_DATABASE_POSTGRES_ADMIN_SSL_MODE=disable ",
                "ZITADEL_EXTERNALSECURE=false ",
                "ZITADEL_EXTERNALDOMAIN=localhost ",
                "ZITADEL_EXTERNALPORT=8300 ",
                "ZITADEL_TLS_ENABLED=false ",
                "nohup {{BIN_PATH}}/zitadel start-from-init ",
                "--masterkey MasterkeyNeedsToHave32Characters ",
                "--tlsMode disabled ",
                "--steps {{CONF_PATH}}/directory/zitadel-init-steps.yaml ",
                "> {{LOGS_PATH}}/zitadel.log 2>&1 & ",
                "fi",
            ).replace("{{MACHINE_IDENTIFICATION}}", machine_identification),
            check_cmd: "curl -f --connect-timeout 2 -m 5 http://localhost:8300/debug/healthz >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("if not exist {{CONF_PATH}}\\directory\\admin-pat.txt (start /B {{BIN_PATH}}\\zitadel.exe start-from-init --masterkey MasterkeyNeedsToHave32Characters --tlsMode disabled --steps {{CONF_PATH}}\\directory\\zitadel-init-steps.yaml > {{LOGS_PATH}}\\zitadel.log 2>&1) else (start /B {{BIN_PATH}}\\zitadel.exe start --masterkey MasterkeyNeedsToHave32Characters --tlsMode disabled > {{LOGS_PATH}}\\zitadel.log 2>&1)".to_string()),
            check_cmd_windows: Some("curl -f --connect-timeout 2 -m 5 http://localhost:8300/debug/healthz >NUL 2>&1".to_string()),
            container: None,
        },
    );
}
pub fn register_alm(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "alm".to_string(),
        ComponentConfig {
            name: "alm".to_string(),
            ports: vec![4747],
            dependencies: Vec::new(),
            linux_packages: Vec::new(),
            macos_packages: Vec::new(),
            windows_packages: Vec::new(),
            download_url: get_component_url("alm"),
            binary_name: Some("forgejo".to_string()),
            pre_install_cmds_linux: Vec::new(),
            post_install_cmds_linux: Vec::new(),
            pre_install_cmds_macos: Vec::new(),
            post_install_cmds_macos: Vec::new(),
            pre_install_cmds_windows: Vec::new(),
            post_install_cmds_windows: Vec::new(),
            env_vars: HashMap::from([
                ("FORGEJO_RUN_USER".to_string(), "$USER".to_string()),
                ("HOME".to_string(), "{{DATA_PATH}}".to_string()),
            ]),
            data_download_list: Vec::new(),
            exec_cmd: "nohup {{BIN_PATH}}/forgejo web --work-path {{DATA_PATH}} --port 4747 > {{LOGS_PATH}}/forgejo.log 2>&1 &".to_string(),
            check_cmd: "curl -f --connect-timeout 2 -m 5 http://localhost:4747 >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("start /B {{BIN_PATH}}\\forgejo.exe web --work-path {{DATA_PATH}} --port 4747 > {{LOGS_PATH}}\\forgejo.log 2>&1".to_string()),
            check_cmd_windows: Some("curl -f --connect-timeout 2 -m 5 http://localhost:4747 >NUL 2>&1".to_string()),
            container: None,
        },
    );
}
pub fn register_alm_ci(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "alm-ci".to_string(),
        ComponentConfig {
            name: "alm-ci".to_string(),
            ports: Vec::new(),
            dependencies: vec!["alm".to_string()],
            linux_packages: Vec::new(),
            macos_packages: vec!["git".to_string(), "node".to_string()],
            windows_packages: Vec::new(),
            download_url: get_component_url("alm_ci"),
            binary_name: Some("forgejo-runner".to_string()),
            pre_install_cmds_linux: vec![
                "mkdir -p {{CONF_PATH}}/alm-ci".to_string(),
            ],
            post_install_cmds_linux: vec![
                "echo 'To register the runner, run:'".to_string(),
                "echo '{{BIN_PATH}}/forgejo-runner register --instance $ALM_URL --token $ALM_RUNNER_TOKEN --name gbo --labels ubuntu-latest:docker://node:20-bookworm'".to_string(),
                "echo 'Then start with: {{BIN_PATH}}/forgejo-runner daemon --config {{CONF_PATH}}/alm-ci/config.yaml'".to_string(),
            ],
            pre_install_cmds_macos: Vec::new(),
            post_install_cmds_macos: Vec::new(),
            pre_install_cmds_windows: Vec::new(),
            post_install_cmds_windows: Vec::new(),
            env_vars: {
                let mut env = HashMap::new();
                env.insert("ALM_URL".to_string(), "$ALM_URL".to_string());
                env.insert("ALM_RUNNER_TOKEN".to_string(), "$ALM_RUNNER_TOKEN".to_string());
                env
            },
            data_download_list: Vec::new(),
            exec_cmd: "nohup {{BIN_PATH}}/forgejo-runner daemon --config {{CONF_PATH}}/alm-ci/config.yaml > {{LOGS_PATH}}/forgejo-runner.log 2>&1 &".to_string(),
            check_cmd: "ps -ef | grep forgejo-runner | grep -v grep | grep {{BIN_PATH}} >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("start /B {{BIN_PATH}}\\forgejo-runner.exe daemon --config {{CONF_PATH}}\\alm-ci\\config.yaml > {{LOGS_PATH}}\\forgejo-runner.log 2>&1".to_string()),
            check_cmd_windows: Some("tasklist /FI \"IMAGENAME eq forgejo-runner*\" 2>NUL | findstr /I \"forgejo\" >NUL".to_string()),
            container: None,
        },
    );
}
pub fn register_dns(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "dns".to_string(),
        ComponentConfig {
            name: "dns".to_string(),
            ports: vec![53],
            dependencies: Vec::new(),
            linux_packages: Vec::new(),
            macos_packages: Vec::new(),
            windows_packages: Vec::new(),
            download_url: get_component_url("dns"),
            binary_name: Some("coredns".to_string()),
            // #3109 — `conf/dns/` is where `dns_config` writes the generated
            // Corefile and zone; create it before the binary is started.
            pre_install_cmds_linux: vec![
                "mkdir -p {{CONF_PATH}}/dns".to_string(),
            ],
            post_install_cmds_linux: Vec::new(),
            pre_install_cmds_macos: vec![
                "mkdir -p {{CONF_PATH}}/dns".to_string(),
            ],
            post_install_cmds_macos: Vec::new(),
            pre_install_cmds_windows: vec![
                "if not exist {{CONF_PATH}}\\dns mkdir {{CONF_PATH}}\\dns".to_string(),
            ],
            post_install_cmds_windows: Vec::new(),
            env_vars: HashMap::new(),
            data_download_list: Vec::new(),
            exec_cmd: "{{BIN_PATH}}/coredns -conf {{CONF_PATH}}/dns/Corefile".to_string(),
            // The generated zone belongs to the configured tenant domain, which a
            // static check command cannot know; health is the process staying up
            // with the generated Corefile (a broken config exits immediately).
            check_cmd: "pgrep -f 'coredns -conf' >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("start /B {{BIN_PATH}}\\coredns.exe -conf {{CONF_PATH}}\\dns\\Corefile".to_string()),
            check_cmd_windows: Some("tasklist /FI \"IMAGENAME eq coredns.exe\" 2>NUL | findstr /I \"coredns\" >NUL".to_string()),
            container: None,
        },
    );
}
pub fn register_meeting(components: &mut HashMap<String, ComponentConfig>) {
    components.insert(
        "meet".to_string(),
        ComponentConfig {
            name: "meet".to_string(),
            // #3110 — the declared ports are the single source of truth for the
            // generated config: `meet_config::MEET_PORTS` renders exactly these
            // (HTTP/TLS, RTC over TCP, RTC over UDP in single-port mode).
            ports: crate::meet_config::MEET_PORTS.to_vec(),
            dependencies: Vec::new(),
            linux_packages: Vec::new(),
            macos_packages: Vec::new(),
            windows_packages: Vec::new(),
            download_url: get_component_url("meet"),
            binary_name: Some("livekit-server".to_string()),
            // #3110 — the generated config and the certificate pair live in
            // directories nothing else creates; the renderer fills them in
            // before the binary is fetched and again before every start.
            pre_install_cmds_linux: vec![
                "mkdir -p {{CONF_PATH}}/meet".to_string(),
                "mkdir -p {{CONF_PATH}}/system/certificates/meet".to_string(),
            ],
            post_install_cmds_linux: Vec::new(),
            pre_install_cmds_macos: vec![
                "mkdir -p {{CONF_PATH}}/meet".to_string(),
                "mkdir -p {{CONF_PATH}}/system/certificates/meet".to_string(),
            ],
            post_install_cmds_macos: Vec::new(),
            pre_install_cmds_windows: vec![
                "if not exist {{CONF_PATH}}\\meet mkdir {{CONF_PATH}}\\meet".to_string(),
                "if not exist {{CONF_PATH}}\\system\\certificates\\meet mkdir {{CONF_PATH}}\\system\\certificates\\meet".to_string(),
            ],
            post_install_cmds_windows: Vec::new(),
            env_vars: HashMap::new(),
            data_download_list: Vec::new(),
            exec_cmd: "{{BIN_PATH}}/livekit-server --config {{CONF_PATH}}/meet/config.yaml --key-file {{CONF_PATH}}/system/certificates/meet/server.key --cert-file {{CONF_PATH}}/system/certificates/meet/server.crt".to_string(),
            // #3110 — the certificate pair always exists before a start (the
            // internal CA during a fresh install, a self-signed pair otherwise),
            // so the TLS listener on the generated `port` is what to probe.
            check_cmd: "curl -f -k --connect-timeout 2 -m 5 https://localhost:7880 >/dev/null 2>&1".to_string(),
            exec_cmd_windows: Some("start /B {{BIN_PATH}}\\livekit-server.exe --config {{CONF_PATH}}\\meet\\config.yaml --key-file {{CONF_PATH}}\\system\\certificates\\meet\\server.key --cert-file {{CONF_PATH}}\\system\\certificates\\meet\\server.crt".to_string()),
            check_cmd_windows: Some("curl -f -k --connect-timeout 2 -m 5 https://localhost:7880 >NUL 2>&1".to_string()),
            container: None,
        },
    );
}

#[cfg(test)]
mod zitadel_password_tests {
    use super::*;

    #[test]
    fn directory_installer_never_embeds_a_fixed_db_password() {
        let mut components = HashMap::new();
        register_directory(&mut components);
        assert!(components.contains_key("directory"));
        let Some(directory) = components.get("directory") else {
            return;
        };
        let mut commands = Vec::new();
        commands.extend(directory.pre_install_cmds_linux.iter());
        commands.extend(directory.post_install_cmds_linux.iter());
        commands.extend(directory.pre_install_cmds_windows.iter());
        commands.extend(directory.post_install_cmds_windows.iter());
        commands.extend(directory.env_vars.values());
        commands.push(&directory.exec_cmd);
        commands.extend(directory.exec_cmd_windows.iter());
        for command in commands {
            assert!(
                !command.contains("PASSWORD 'zitadel'")
                    && !command.contains("USER_PASSWORD=zitadel"),
                "fixed DB password leaked into installer command: {command}"
            );
        }
        assert!(
            directory.post_install_cmds_linux[0].contains("{{ZITADEL_PASSWORD}}"),
            "Linux role creation must use the resolved random password"
        );
        // The first Windows command renames the binary; the role creation is
        // the command that mentions CREATE ROLE. Check the set, not index 0.
        assert!(
            directory
                .post_install_cmds_windows
                .iter()
                .any(|cmd| cmd.contains("CREATE ROLE zitadel") && cmd.contains("{{ZITADEL_PASSWORD}}")),
            "Windows role creation must use the resolved random password"
        );
    }
}

#[cfg(test)]
mod dns_registration_tests {
    use super::*;

    #[test]
    fn dns_component_reads_the_generated_corefile() {
        let mut components = HashMap::new();
        register_dns(&mut components);
        let Some(dns) = components.get("dns") else {
            panic!("dns component is registered");
        };
        assert!(
            dns.exec_cmd.contains("{{CONF_PATH}}/dns/Corefile"),
            "the start command must read the file dns_config writes: {}",
            dns.exec_cmd
        );
        assert!(
            dns.pre_install_cmds_linux
                .iter()
                .any(|cmd| cmd.contains("mkdir -p {{CONF_PATH}}/dns")),
            "conf/dns must exist before the generated files are written"
        );
        assert!(
            dns.exec_cmd_windows
                .as_deref()
                .is_some_and(|cmd| cmd.contains("dns\\Corefile")),
            "the Windows command must use the same directory"
        );
    }
}

#[cfg(test)]
#[path = "register_meeting_tests.rs"]
mod meet_registration_tests;

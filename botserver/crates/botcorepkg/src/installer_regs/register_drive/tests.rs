    use super::*;

    #[test]
    fn drive_component_uses_otterio_binary_and_oc_archive_extraction() {
        let mut components = HashMap::new();
        register_drive(&mut components);
        let registered = components.get("drive").is_some_and(|drive| {
            drive.binary_name.as_deref() == Some("otterio")
                && drive.env_vars.contains_key("OTTERIO_ROOT_USER")
                && drive.env_vars.contains_key("OTTERIO_ROOT_PASSWORD")
                && drive.check_cmd.contains("/otterio/health/live")
                && drive.exec_cmd.contains("{{BIN_PATH}}/otterio server")
                && drive.exec_cmd.contains("--config-dir {{CONF_PATH}}/drive/config")
                && drive.post_install_cmds_linux.iter().any(|c| {
                    c.contains("tar -xzf") && c.contains("name oc")
                })
                && drive.post_install_cmds_windows.iter().any(|c| {
                    c.contains("Expand-Archive") && c.contains("oc.exe")
                })
                // The installer key is stable even though the payload is now
                // the OC archive.
                && !drive.data_download_list.is_empty()
        });
        assert!(registered, "drive component must use OtterIO and OC");
    }

    /// #2562 — the cache ships as `valkey-server` (Linux) / `redis-server.exe`
    /// (Windows). `windows_binary_name_from_exec` must return the Windows name
    /// so `is_installed` finds the binary even though `binary_name` says valkey.
    #[test]
    fn cache_has_no_windows_exec_command() {
        let mut components = HashMap::new();
        register_cache(&mut components);
        let cache = components.get("cache").expect("cache component");
        assert_eq!(cache.binary_name.as_deref(), Some("valkey-server"));
        assert!(cache.exec_cmd_windows.is_none(), "Windows has no bundled cache binary");
        assert!(cache.check_cmd_windows.is_none());
    }

    #[test]
    fn tables_probes_initdb_before_creating_the_cluster() {
        let mut components = HashMap::new();
        register_tables(&mut components);
        let tables = components.get("tables").expect("tables component");
        let probe = tables
            .post_install_cmds_linux
            .iter()
            .position(|cmd| cmd.contains("initdb --version"))
            .expect("libstdc++ compatibility probe");
        let initdb = tables
            .post_install_cmds_linux
            .iter()
            .position(|cmd| cmd.contains("initdb -D"))
            .expect("initdb command");
        assert!(
            probe < initdb,
            "the libstdc++ probe must run before initdb creates pgdata"
        );
    }

    /// #2785 — a fresh install must never emit deprecated MD5 authentication.
    #[test]
    fn tables_fresh_install_uses_scram_and_no_md5() {
        let mut components = HashMap::new();
        register_tables(&mut components);
        let tables = components.get("tables").expect("tables component");

        for cmd in tables
            .post_install_cmds_linux
            .iter()
            .chain(tables.post_install_cmds_windows.iter())
        {
            assert!(
                !cmd.contains("md5"),
                "generated PostgreSQL config must not contain md5: {cmd}"
            );
        }

        let hba = tables
            .post_install_cmds_linux
            .iter()
            .find(|cmd| cmd.contains("pg_hba.conf"))
            .expect("pg_hba.conf generation command");
        assert!(
            hba.contains("hostssl all all all scram-sha-256"),
            "pg_hba must use SCRAM: {hba}"
        );

        assert!(
            tables
                .post_install_cmds_linux
                .iter()
                .any(|cmd| cmd.contains("password_encryption = 'scram-sha-256'")),
            "postgresql.conf must pin password_encryption to scram-sha-256"
        );

        let initdb = tables
            .post_install_cmds_linux
            .iter()
            .find(|cmd| cmd.contains("initdb -D"))
            .expect("initdb command");
        assert!(
            initdb.contains("--auth-local=scram-sha-256")
                && initdb.contains("--auth-host=scram-sha-256")
                && initdb.contains("-c password_encryption=scram-sha-256"),
            "initdb must create the SCRAM verifier and cluster config: {initdb}"
        );
    }

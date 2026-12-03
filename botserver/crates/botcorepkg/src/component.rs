use std::collections::HashMap;
use crate::container::{
    ContainerSettings, DEFAULT_CONTAINER_ROOT, DEFAULT_CONTAINER_USER,
};

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub component: String,
    pub container_name: String,
    pub container_ip: String,
    pub ports: Vec<u16>,
    pub env_vars: HashMap<String, String>,
    pub connection_info: String,
}

impl InstallResult {
    pub fn print(&self) {
        let component_upper = self.component.to_uppercase();
        println!("\n========================================");
        println!(" {component_upper} Installation Complete");
        println!("========================================\n");
        println!("Container: {}", self.container_name);
        println!("IP Address: {}", self.container_ip);
        println!("Ports: {:?}", self.ports);
        println!("\n--- Connection Info ---\n");
        println!("{}", self.connection_info);
        if !self.env_vars.is_empty() {
            println!("\n--- Environment Variables (.env) ---\n");
            for (key, value) in &self.env_vars {
                println!("{key}={value}");
            }
        }
        println!("\n========================================\n");
    }
}

#[derive(Debug, Clone)]
pub struct ComponentConfig {
    pub name: String,
    pub ports: Vec<u16>,
    pub dependencies: Vec<String>,
    pub linux_packages: Vec<String>,
    pub macos_packages: Vec<String>,
    pub windows_packages: Vec<String>,
    pub download_url: Option<String>,
    pub binary_name: Option<String>,
    pub pre_install_cmds_linux: Vec<String>,
    pub post_install_cmds_linux: Vec<String>,
    pub pre_install_cmds_macos: Vec<String>,
    pub post_install_cmds_macos: Vec<String>,
    pub pre_install_cmds_windows: Vec<String>,
    pub post_install_cmds_windows: Vec<String>,
    pub env_vars: HashMap<String, String>,
    pub data_download_list: Vec<String>,
    pub exec_cmd: String,
    pub check_cmd: String,
    pub exec_cmd_windows: Option<String>,
    pub check_cmd_windows: Option<String>,
    pub container: Option<ContainerSettings>,
}

impl ComponentConfig {
    /// The container contract this component runs with (#3112).
    ///
    /// A registration that declares `container: Some(...)` keeps every field it
    /// set; fields it left at their default keep the documented default. A
    /// registration with `container: None` gets the contract derived from the
    /// registration itself: `{tenant}-{name}`, `gbuser`, `/opt/gbo`, every
    /// declared port both internal and published, privileged and unlimited —
    /// exactly the containers a fresh install produced before the contract was
    /// declared. An explicit `published_ports` list is therefore the only way to
    /// keep a listener (database, cache, vault) off the host.
    pub fn container_settings(&self, tenant: &str) -> ContainerSettings {
        match &self.container {
            Some(declared) => {
                let mut settings = declared.clone();
                if settings.container_name.is_empty() {
                    settings.container_name = format!("{tenant}-{}", self.name);
                }
                if settings.internal_ports.is_empty() {
                    settings.internal_ports = self.ports.clone();
                }
                settings
            }
            None => {
                let binary = self.binary_name.as_deref().unwrap_or(&self.name);
                let mut settings = ContainerSettings::new(
                    &format!("{tenant}-{}", self.name),
                    "",
                    DEFAULT_CONTAINER_USER,
                    &format!("{DEFAULT_CONTAINER_ROOT}/bin/{binary}"),
                    &format!("{DEFAULT_CONTAINER_ROOT}/conf/{}", self.name),
                );
                settings.internal_ports = self.ports.clone();
                // The pre-#3112 install published every declared port on every
                // host interface; the derived contract declares the same set.
                settings.published_ports = self.ports.clone();
                settings
            }
        }
    }

    pub fn effective_exec_cmd(&self) -> &str {
        if cfg!(target_os = "windows") {
            self.exec_cmd_windows.as_deref().unwrap_or("")
        } else {
            &self.exec_cmd
        }
    }

    pub fn effective_check_cmd(&self) -> &str {
        if cfg!(target_os = "windows") {
            self.check_cmd_windows.as_deref().unwrap_or("")
        } else {
            &self.check_cmd
        }
    }

    pub fn effective_binary_name(&self) -> Option<String> {
        if cfg!(target_os = "windows") {
            self.binary_name.as_ref().map(|n| {
                if !n.ends_with(".exe") {
                    format!("{}.exe", n)
                } else {
                    n.clone()
                }
            })
        } else {
            self.binary_name.clone()
        }
    }

    /// Returns a secondary binary name to check on Windows when the primary
    /// `binary_name` does not match. The cache ships as `valkey-server` on
    /// Linux but `redis-server.exe` on Windows (Microsoft port); the
    /// `exec_cmd_windows` already uses the correct name, so we extract it.
    pub fn windows_binary_name_from_exec(&self) -> Option<String> {
        let cmd = self.exec_cmd_windows.as_deref()?;
        // `start /B {{BIN_PATH}}\\redis-server.exe …`  — find the first
        // token ending in `.exe` after template expansion markers.
        cmd.split_whitespace()
            .find(|token| token.ends_with(".exe"))
            .and_then(|token| {
                // Strip path: `{{BIN_PATH}}\\redis-server.exe` → `redis-server.exe`
                token
                    .rsplit(|c| c == '\\' || c == '/')
                    .next()
            })
            .map(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::{ContainerResources, ContainerSettings, IsolationProfile};

    /// Build a minimal `ComponentConfig` for testing.
    fn stub(binary_name: Option<&str>, exec_cmd_windows: Option<&str>) -> ComponentConfig {
        ComponentConfig {
            name: "test".into(),
            ports: Vec::new(),
            dependencies: Vec::new(),
            linux_packages: Vec::new(),
            macos_packages: Vec::new(),
            windows_packages: Vec::new(),
            download_url: None,
            binary_name: binary_name.map(String::from),
            pre_install_cmds_linux: Vec::new(),
            post_install_cmds_linux: Vec::new(),
            pre_install_cmds_macos: Vec::new(),
            post_install_cmds_macos: Vec::new(),
            pre_install_cmds_windows: Vec::new(),
            post_install_cmds_windows: Vec::new(),
            env_vars: HashMap::new(),
            data_download_list: Vec::new(),
            exec_cmd: String::new(),
            check_cmd: String::new(),
            exec_cmd_windows: exec_cmd_windows.map(String::from),
            check_cmd_windows: None,
            container: None,
        }
    }

    #[test]
    fn windows_binary_name_from_cache_exec() {
        let c = stub(
            Some("valkey-server"),
            Some("start /B {{BIN_PATH}}\\redis-server.exe --port 6379"),
        );
        assert_eq!(
            c.windows_binary_name_from_exec(),
            Some("redis-server.exe".into())
        );
    }

    #[test]
    fn windows_binary_name_from_exec_with_forward_slash() {
        let c = stub(None, Some("start /B {{BIN_PATH}}/otterio.exe server data"));
        assert_eq!(
            c.windows_binary_name_from_exec(),
            Some("otterio.exe".into())
        );
    }

    #[test]
    fn windows_binary_name_from_exec_none_when_no_exe() {
        let c = stub(None, Some("echo hello"));
        assert_eq!(c.windows_binary_name_from_exec(), None);
    }

    #[test]
    fn windows_binary_name_from_exec_none_when_no_cmd() {
        let c = stub(None, None);
        assert_eq!(c.windows_binary_name_from_exec(), None);
    }

    /// #3112 — a registration with no `container` declaration still gets a
    /// complete contract, and that contract is the pre-#3112 install.
    #[test]
    fn no_declared_container_gets_the_documented_defaults() {
        let mut component = stub(Some("valkey-server"), None);
        component.name = "cache".into();
        component.ports = vec![6379];

        let settings = component.container_settings("acme");

        assert_eq!(settings.container_name, "acme-cache");
        assert_eq!(settings.user, "gbuser");
        assert_eq!(settings.binary_path, "/opt/gbo/bin/valkey-server");
        assert_eq!(settings.config_path, "/opt/gbo/conf/cache");
        assert_eq!(
            settings.incus_launch_config(),
            vec!["security.privileged=true"],
            "a fresh install launches privileged and unlimited"
        );
        assert!(settings.resources.is_unlimited());
        assert_eq!(settings.internal_ports, vec![6379]);
        assert_eq!(
            settings.published_ports,
            vec![6379],
            "the derived contract publishes the declared ports, as the improvised install did"
        );
        assert_eq!(settings.published_bind, "0.0.0.0");
        assert_eq!(settings.publish_target, "127.0.0.1");
    }

    /// #3112 — declared ports land 1:1 in the NAT rules the iptables path
    /// consumes, and an explicit published list is respected as declared.
    #[test]
    fn declared_ports_map_one_to_one_into_the_nat_rules() {
        let mut component = stub(None, None);
        component.name = "vault".into();
        component.ports = vec![8200];

        let settings = component.container_settings("acme");
        let rules = settings.effective_nat_rules();
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].port, 8200);
        assert_eq!(rules[0].protocol, "tcp");

        component.container = Some(
            ContainerSettings::new("", "", "gbuser", "/opt/gbo/bin/openbao", "/opt/gbo/conf/vault")
                .with_internal_ports(vec![8200, 8201])
                .with_published_ports(vec![]),
        );
        let internal_only = component.container_settings("acme");
        assert_eq!(internal_only.container_name, "acme-vault");
        assert_eq!(internal_only.internal_ports, vec![8200, 8201]);
        assert!(
            internal_only.effective_nat_rules().is_empty(),
            "a listener absent from published_ports never reaches a NAT rule"
        );
    }

    /// #3112 — an explicit contract keeps what it declared.
    #[test]
    fn a_declared_contract_is_kept() {
        let mut component = stub(None, None);
        component.name = "tables".into();
        component.ports = vec![5432];
        component.container = Some(
            ContainerSettings::new("acme-tables", "", "gbuser", "/opt/gbo/bin/postgres", "/opt/gbo/conf/tables")
                .with_isolation(IsolationProfile::unprivileged())
                .with_resources(ContainerResources {
                    cpu: Some("2".to_string()),
                    memory: Some("2GiB".to_string()),
                    root_disk: None,
                })
                .with_published_ports(vec![]),
        );

        let settings = component.container_settings("acme");
        assert_eq!(
            settings.incus_launch_config(),
            vec![
                "security.privileged=false",
                "limits.cpu=2",
                "limits.memory=2GiB",
            ]
        );
        assert!(settings.published_ports.is_empty());
        assert!(settings.effective_nat_rules().is_empty());
    }
}

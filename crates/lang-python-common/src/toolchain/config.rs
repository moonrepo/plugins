use proto_pdk_api::UnresolvedVersionSpec;
use serde::Deserialize;

/// The settings of the Python toolchain that the package manager toolchains
/// read. The host returns them without the schema's defaults, so they're set here.
#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SharedPythonConfig {
    pub package_manager: Option<String>,
    pub venv_name: String,
    pub version: Option<UnresolvedVersionSpec>,
}

impl Default for SharedPythonConfig {
    fn default() -> Self {
        Self {
            package_manager: None,
            venv_name: ".venv".into(),
            version: None,
        }
    }
}

impl SharedPythonConfig {
    /// Whether the Python toolchain is configured with this package manager,
    /// as only that one installs dependencies and creates the venv.
    pub fn is_package_manager(&self, name: &str) -> bool {
        self.package_manager.as_deref() == Some(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_like_the_schema() {
        let config: SharedPythonConfig = serde_json::from_str("{}").unwrap();

        assert_eq!(config.venv_name, ".venv");
        assert!(!config.is_package_manager("pip"));

        let config: SharedPythonConfig = serde_json::from_str(
            r#"{ "packageManager": "uv-pip", "venvName": "venv", "version": "3.14" }"#,
        )
        .unwrap();

        assert_eq!(config.venv_name, "venv");
        assert!(config.is_package_manager("uv-pip"));
        assert!(!config.is_package_manager("uv"));
        assert!(config.version.is_some());
    }
}

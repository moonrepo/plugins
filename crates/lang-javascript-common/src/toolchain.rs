// Shared by the JavaScript toolchains. The package manager toolchains install
// dependencies in the root that the JavaScript toolchain locates.

use proto_pdk_api::{MatchesVersion, Requirement, UnresolvedVersionSpec, Version};
use serde::Deserialize;

// Nub natively uses `nub.lock`, but respects the lockfiles of other
// package managers (for both resolution and layout), so treat them
// all as valid dependency roots for migration
pub const NUB_LOCK_NAMES: &[&str] = &[
    "nub.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
];

/// The settings of the JavaScript toolchain that the package manager toolchains
/// read. The host returns them without the schema's defaults, so they're set here.
#[derive(Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SharedJavaScriptConfig {
    pub dedupe_on_lockfile_change: bool,
    pub package_manager: Option<String>,
    pub sync_package_manager_field: bool,
}

impl Default for SharedJavaScriptConfig {
    fn default() -> Self {
        Self {
            dedupe_on_lockfile_change: true,
            package_manager: None,
            sync_package_manager_field: true,
        }
    }
}

impl SharedJavaScriptConfig {
    /// Whether the JavaScript toolchain is configured with this package manager,
    /// as only that one installs dependencies.
    pub fn is_package_manager(&self, name: &str) -> bool {
        self.package_manager.as_deref() == Some(name)
    }
}

/// The settings that all package manager toolchains have.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SharedPackageManagerConfig {
    pub install_args: Vec<String>,
    pub version: Option<UnresolvedVersionSpec>,
}

/// Whether the configured version satisfies the requirement. Without a
/// version, or with an alias other than canary, it never does.
pub fn version_satisfies(spec: Option<&UnresolvedVersionSpec>, req: &str) -> bool {
    let Some(spec) = spec else {
        return false;
    };

    // ADR-0005.1
    let req = Requirement::parse(req).unwrap();

    match spec {
        UnresolvedVersionSpec::Canary => true,
        UnresolvedVersionSpec::Requirement(value) => {
            let mut version = Version::new(
                value.major.unwrap_or(0),
                value.minor.unwrap_or(0),
                value.patch.unwrap_or(0),
            );
            version.prerelease = value.prerelease.clone();

            req.matches(&version)
        }
        UnresolvedVersionSpec::Version(version) => req.matches(version),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(value: &str) -> UnresolvedVersionSpec {
        UnresolvedVersionSpec::parse(value).unwrap()
    }

    #[test]
    fn version_satisfies_versions_and_requirements() {
        assert!(version_satisfies(Some(&spec("1.4.0")), ">=1.4.0"));
        assert!(!version_satisfies(Some(&spec("1.3.9")), ">=1.4.0"));
        assert!(version_satisfies(Some(&spec("^2")), ">=2.0.0"));
        assert!(version_satisfies(Some(&spec("canary")), ">=99.0.0"));
    }

    #[test]
    fn version_satisfies_nothing_without_a_version() {
        assert!(!version_satisfies(None, ">=1.0.0"));
        assert!(!version_satisfies(Some(&spec("latest")), ">=1.0.0"));
    }

    #[test]
    fn javascript_config_defaults_like_the_schema() {
        let config: SharedJavaScriptConfig = serde_json::from_str("{}").unwrap();

        assert!(config.dedupe_on_lockfile_change);
        assert!(config.sync_package_manager_field);
        assert!(!config.is_package_manager("npm"));

        let config: SharedJavaScriptConfig =
            serde_json::from_str(r#"{ "packageManager": "npm", "inferTasksFromScripts": true }"#)
                .unwrap();

        assert!(config.is_package_manager("npm"));
        assert!(!config.is_package_manager("pnpm"));
    }
}

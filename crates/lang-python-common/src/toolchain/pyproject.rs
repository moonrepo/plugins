// `pyproject.toml`

use common::debug;
use pep508_rs::Requirement;
use proto_pdk_api::{AnyResult, VirtualPath};
use serde::Deserialize;
use starbase_utils::toml::{self, TomlValue};
use std::collections::BTreeMap;
use std::str::FromStr;

// Python distribution names are compared using the normalized form from PEP 503.
pub fn normalize_distribution_name(name: &str) -> String {
    let mut normalized = String::with_capacity(name.len());
    let mut last_was_separator = false;

    for ch in name.chars() {
        if matches!(ch, '-' | '_' | '.') {
            if !last_was_separator {
                normalized.push('-');
                last_was_separator = true;
            }
        } else {
            normalized.push(ch.to_ascii_lowercase());
            last_was_separator = false;
        }
    }

    normalized
}

/// The tables of `pyproject.toml` that installing dependencies reads.
// ADR-0008.2: Only define the fields that are read, so that a field we
// don't use, or a shape we don't know, can't fail the whole file.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PyProject {
    // Only its presence
    pub build_system: Option<TomlValue>,
    // Only the names
    pub dependency_groups: BTreeMap<String, TomlValue>,
    pub project: Option<PyProjectProject>,
    pub tool: Option<PyProjectTool>,

    #[serde(skip)]
    pub path: VirtualPath,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PyProjectProject {
    pub dependencies: Vec<String>,
    pub dynamic: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PyProjectTool {
    pub uv: Option<PyProjectToolUv>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PyProjectToolUv {
    // Only its presence
    pub workspace: Option<TomlValue>,
}

impl PyProject {
    /// Load the file, or an empty manifest when it doesn't exist.
    pub fn load(path: VirtualPath) -> AnyResult<Self> {
        let mut manifest: Self = if path.exists() {
            toml::read_file(&path)?
        } else {
            Self::default()
        };

        manifest.path = path;

        Ok(manifest)
    }

    pub fn is_uv_workspace(&self) -> bool {
        self.tool
            .as_ref()
            .and_then(|tool| tool.uv.as_ref())
            .is_some_and(|uv| uv.workspace.is_some())
    }

    /// `[project].dependencies`.
    // ADR-0008.5: Skip a requirement that can't be parsed, instead of failing the whole file
    pub fn get_dependencies(&self) -> Vec<Requirement> {
        self.project
            .iter()
            .flat_map(|project| &project.dependencies)
            .filter_map(|value| {
                Requirement::from_str(value)
                    .inspect_err(|error| {
                        debug!("Skipping the requirement {value} in {}: {error}", self.path)
                    })
                    .ok()
            })
            .collect()
    }

    /// Whether `[dependency-groups]` defines a group, compared by normalized name.
    pub fn has_dependency_group(&self, name: &str) -> bool {
        self.dependency_groups
            .keys()
            .any(|key| normalize_distribution_name(key) == name)
    }

    /// Whether the project is built by a backend, and so installed itself,
    /// as uv decides it for `uv sync`.
    pub fn has_build_system(&self) -> bool {
        self.build_system.is_some()
    }

    /// Whether `[project].dependencies` is provided by the build backend.
    pub fn has_dynamic_dependencies(&self) -> bool {
        self.project
            .as_ref()
            .is_some_and(|project| project.dynamic.iter().any(|field| field == "dependencies"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(content: &str) -> PyProject {
        toml::parse(content).unwrap()
    }

    #[test]
    fn normalizes_distribution_names() {
        assert_eq!(
            normalize_distribution_name("Foo__Bar.baz-Qux"),
            "foo-bar-baz-qux"
        );
    }

    #[test]
    fn detects_build_system_and_dynamic_dependencies() {
        let manifest = parse(
            r#"
[build-system]
requires = ["hatchling"]

[project]
name = "a"
dynamic = ["dependencies"]
"#,
        );

        assert!(manifest.has_build_system());
        assert!(manifest.has_dynamic_dependencies());
        assert!(!parse("[project]\nname = \"a\"\n").has_build_system());
    }

    #[test]
    fn reads_dependencies_and_groups_leniently() {
        let manifest = parse(
            r#"
[project]
name = "a"
readme = 123
dependencies = ["six", "not a requirement!", "idna>=3"]

[dependency-groups]
Dev = ["pytest", { include-group = "lint" }]
lint = 1
"#,
        );

        let names = manifest
            .get_dependencies()
            .into_iter()
            .map(|req| req.name.to_string())
            .collect::<Vec<_>>();

        assert_eq!(names, ["six", "idna"]);
        assert!(manifest.has_dependency_group("dev"));
        assert!(manifest.has_dependency_group("lint"));
        assert!(!manifest.has_dependency_group("test"));
    }

    #[test]
    fn detects_uv_workspaces() {
        assert!(parse("[tool.uv.workspace]\nmembers = [\"packages/*\"]\n").is_uv_workspace());
        assert!(!parse("[tool.uv]\ndev-dependencies = []\n").is_uv_workspace());
        assert!(!parse("[project]\nname = \"a\"\n").is_uv_workspace());
    }
}

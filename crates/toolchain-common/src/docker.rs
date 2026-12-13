use crate::debug;
use moon_pdk_api::{ScaffoldDockerPhase, UnresolvedVersionSpec};
use starbase_utils::json::{self, JsonValue};
use std::path::Path;

/// The tag of a toolchain's default Docker image for its configured version:
///
/// - A version or requirement is tagged without its operator and build metadata, like
///   `1.24` for `~1.24`, as images tag the newest release of each partial version.
/// - A lower bound, like `>=1.2.0`, and an upper bound that excludes its version, like `<2`,
///   are `latest`, as the version would be the oldest image, or one outside the range. An
///   upper bound like `<=1.4` keeps its version, the newest it allows.
/// - An alias, or `canary`, is the tag that `alias_tag` returns, otherwise `latest`.
/// - A range, a wildcard, and no version are `latest`.
///
/// Toolchains build their default image's tag with this (ADR-0011.1 and ADR-0011.2).
pub fn get_docker_image_tag(
    version: Option<&UnresolvedVersionSpec>,
    alias_tag: impl Fn(&str) -> Option<String>,
) -> String {
    match version {
        Some(UnresolvedVersionSpec::Alias(alias)) => alias_tag(alias),
        Some(UnresolvedVersionSpec::Canary) => alias_tag("canary"),
        Some(version) => {
            let value = version.to_string();

            if value.starts_with('>') || value.starts_with('<') && !value.starts_with("<=") {
                None
            } else {
                Some(version.to_partial_string())
            }
        }
        None => None,
    }
    .unwrap_or_else(|| "latest".into())
}

/// The phase of the skeleton that `moon docker scaffold` copied the workspace
/// from, like `configs` for `moon docker setup`, from the manifest it writes to
/// each skeleton's root. The sources skeleton's manifest replaces the configs
/// one when it's copied over. `None` outside Docker, or when moon doesn't write
/// the phase (ADR-0008.8).
pub fn get_docker_phase(workspace_root: impl AsRef<Path>) -> Option<ScaffoldDockerPhase> {
    let path = workspace_root.as_ref().join("dockerManifest.json");

    if !path.exists() {
        return None;
    }

    let manifest: JsonValue = match json::read_file(&path) {
        Ok(manifest) => manifest,
        Err(error) => {
            debug!("Skipping the Docker manifest, as it couldn't be parsed: {error}");

            return None;
        }
    };

    json::serde_json::from_value(manifest.get("phase")?.clone()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use starbase_sandbox::create_empty_sandbox;

    #[test]
    fn reads_the_docker_phase() {
        let sandbox = create_empty_sandbox();

        assert_eq!(get_docker_phase(sandbox.path()), None);

        sandbox.create_file("dockerManifest.json", r#"{"focusedProjects": []}"#);
        assert_eq!(get_docker_phase(sandbox.path()), None);

        sandbox.create_file("dockerManifest.json", r#"{"phase": "configs"}"#);
        assert_eq!(
            get_docker_phase(sandbox.path()),
            Some(ScaffoldDockerPhase::Configs)
        );

        sandbox.create_file("dockerManifest.json", r#"{"phase": "sources"}"#);
        assert_eq!(
            get_docker_phase(sandbox.path()),
            Some(ScaffoldDockerPhase::Sources)
        );

        sandbox.create_file("dockerManifest.json", r#"{"phase": "other"}"#);
        assert_eq!(get_docker_phase(sandbox.path()), None);

        sandbox.create_file("dockerManifest.json", "{");
        assert_eq!(get_docker_phase(sandbox.path()), None);
    }

    fn tag(version: &str) -> String {
        get_docker_image_tag(
            Some(&UnresolvedVersionSpec::parse(version).unwrap()),
            |_| None,
        )
    }

    #[test]
    fn tags_versions_and_requirements_without_their_operator() {
        assert_eq!(tag("1.24.3"), "1.24.3");
        assert_eq!(tag("1.24"), "1.24");
        assert_eq!(tag("~1.24"), "1.24");
        assert_eq!(tag("^1.2"), "1.2");
        assert_eq!(tag("=1.2.3"), "1.2.3");
        assert_eq!(tag("1.2.3+build"), "1.2.3");
    }

    #[test]
    fn uses_latest_for_bounds_outside_their_version() {
        assert_eq!(tag(">=1.2.0"), "latest");
        assert_eq!(tag(">1.2"), "latest");
        assert_eq!(tag("<2"), "latest");
        assert_eq!(tag("<=1.4"), "1.4");
    }

    #[test]
    fn uses_latest_for_ranges_and_wildcards() {
        assert_eq!(tag(">=1.2 <2"), "latest");
        assert_eq!(tag("^1 || ^2"), "latest");
        assert_eq!(tag("*"), "latest");
        assert_eq!(get_docker_image_tag(None, |_| None), "latest");
    }

    #[test]
    fn maps_aliases_and_canary() {
        let alias_tag = |alias: &str| (alias == "lts").then(|| "lts".to_owned());

        assert_eq!(
            get_docker_image_tag(
                Some(&UnresolvedVersionSpec::parse("lts").unwrap()),
                alias_tag
            ),
            "lts"
        );
        assert_eq!(
            get_docker_image_tag(
                Some(&UnresolvedVersionSpec::parse("stable").unwrap()),
                alias_tag
            ),
            "latest"
        );
        assert_eq!(
            get_docker_image_tag(Some(&UnresolvedVersionSpec::Canary), |alias| Some(
                alias.into()
            )),
            "canary"
        );
        assert_eq!(
            get_docker_image_tag(Some(&UnresolvedVersionSpec::Canary), |_| None),
            "latest"
        );
    }
}

use crate::global_json::{RollForward, parse_sdk_requirement};
use moon_pdk_api::UnresolvedVersionSpec;
use toolchain_common::get_docker_image_tag;

/// The `mcr.microsoft.com/dotnet/sdk` tag for the SDK a workspace uses.
///
/// A configured `version` wins, like in other toolchains. The image publishes
/// `8.0` and `8.0.404`, but no major-only tag like `8`, so a major becomes its
/// `.0` minor.
///
/// Without one, the root `global.json` pins the SDK, and `latest` rarely
/// satisfies it: the host's default policy stays inside the pinned feature band.
/// The pinned version satisfies every policy, as they only roll forward. Only
/// `major` allows a newer major, which `latest` fits.
///
/// Both are ADR-0011.1 exceptions.
pub fn get_sdk_image_tag(
    version: Option<&UnresolvedVersionSpec>,
    global_json: Option<&str>,
) -> String {
    if version.is_some() {
        let tag = get_docker_image_tag(version, |_| None);

        return if tag == "latest" || tag.contains('.') {
            tag
        } else {
            format!("{tag}.0")
        };
    }

    match global_json.and_then(parse_sdk_requirement) {
        Some(requirement) if requirement.roll_forward != RollForward::Major => {
            requirement.version.trim().to_owned()
        }
        _ => "latest".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tag(version: &str) -> String {
        get_sdk_image_tag(Some(&UnresolvedVersionSpec::parse(version).unwrap()), None)
    }

    #[test]
    fn tags_the_configured_version() {
        assert_eq!(tag("8.0.404"), "8.0.404");
        assert_eq!(tag("8.0"), "8.0");
        assert_eq!(tag("~8.0.404"), "8.0.404");
        assert_eq!(tag("8"), "8.0");
        assert_eq!(tag(">=8.0.100"), "latest");
        assert_eq!(tag("lts"), "latest");
    }

    #[test]
    fn tags_the_global_json_pin_without_a_configured_version() {
        let pin = |content: &str| get_sdk_image_tag(None, Some(content));

        assert_eq!(pin(r#"{"sdk": {"version": "8.0.404"}}"#), "8.0.404");
        assert_eq!(
            pin(r#"{"sdk": {"version": "8.0.404", "rollForward": "latestFeature"}}"#),
            "8.0.404"
        );
        assert_eq!(
            pin(r#"{"sdk": {"version": "8.0.404", "rollForward": "latestMajor"}}"#),
            "latest"
        );
        assert_eq!(pin(r#"{"msbuild-sdks": {}}"#), "latest");
        assert_eq!(get_sdk_image_tag(None, None), "latest");
    }

    #[test]
    fn configured_version_wins_over_global_json() {
        assert_eq!(
            get_sdk_image_tag(
                Some(&UnresolvedVersionSpec::parse("10.0").unwrap()),
                Some(r#"{"sdk": {"version": "8.0.404"}}"#)
            ),
            "10.0"
        );
    }
}

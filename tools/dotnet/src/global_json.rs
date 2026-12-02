use crate::metadata::feature_band;
use proto_pdk_api::{AnyResult, UnresolvedVersionSpec, anyhow};
use serde::Deserialize;
use starbase_utils::json;

#[derive(Debug, Default, Deserialize)]
pub struct GlobalJson {
    #[serde(default)]
    pub sdk: Option<SdkSection>,
}

#[derive(Debug, Default, Deserialize)]
pub struct SdkSection {
    #[serde(default)]
    pub version: Option<String>,

    #[serde(rename = "rollForward", default)]
    pub roll_forward: Option<String>,
}

/// Translate a `global.json` SDK pin into a version spec.
///
/// A feature band is the hundreds component of the patch, so it needs two
/// bounds rather than one (`>=8.0.404 && <8.0.500`). Across every mode
/// `rollForward` only ever rolls forward, so the pinned patch has to survive
/// into the spec. `patch` is the SDK's default when `rollForward` is absent,
/// and it is band-locked.
///
/// The dotnet host ignores a file's SDK settings when its version isn't fully
/// qualified, or its `rollForward` isn't one it knows, and uses the latest SDK
/// instead (`sdk_resolver.cpp`). Those return an error, so the file pins
/// nothing here either.
///
/// `allowPrerelease` is not expressed. Ranges exclude pre-releases by semver
/// convention and an explicitly pinned pre-release passes through as itself,
/// which is close enough to the SDK's own behaviour.
pub fn parse(content: &str) -> AnyResult<Option<UnresolvedVersionSpec>> {
    // The dotnet host allows comments in `global.json`, which `json::parse`
    // strips.
    let global: GlobalJson = json::parse(content)?;

    let Some(sdk) = global.sdk else {
        return Ok(None);
    };

    // `rollForward` on its own selects nothing without a version to roll from.
    let Some(version) = sdk.version else {
        return Ok(None);
    };

    let version = version.trim();

    if version.is_empty() {
        return Ok(None);
    }

    if !UnresolvedVersionSpec::parse(version).is_ok_and(|spec| spec.is_fully_qualified()) {
        return Err(anyhow!(
            "sdk.version {version} isn't a fully qualified version"
        ));
    }

    // The host matches modes case-insensitively.
    let spec = match sdk
        .roll_forward
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        // Exactly this SDK, nothing else.
        Some("disable") => version.to_owned(),

        // Roll across feature bands but stay within the major.minor. `~` keeps
        // the pinned patch as the lower bound, so this cannot select a band
        // below the pinned one.
        Some("feature" | "latestfeature") => format!("~{version}"),

        // Roll across minors but stay within the major, again never below the
        // pin.
        Some("minor" | "latestminor") => format!("^{version}"),

        // Anything at or above the pin.
        Some("major" | "latestmajor") => format!(">={version}"),

        // `patch`, `latestPatch`, or absent: the SDK's own default, which
        // stays inside the pinned feature band.
        None | Some("patch" | "latestpatch") => match band_upper_bound(version) {
            Some(upper) => format!(">={version} && <{upper}"),
            // Versions predating feature bands (a two-digit patch, as in
            // `2.1.14`) have no band to stay inside, so the major.minor is the
            // tightest honest bound.
            None => format!("~{version}"),
        },

        Some(_) => {
            return Err(anyhow!(
                "sdk.rollForward {} isn't supported",
                sdk.roll_forward.unwrap_or_default()
            ));
        }
    };

    Ok(Some(UnresolvedVersionSpec::parse(spec)?))
}

/// Exclusive upper bound of a version's own feature band: `8.0.404` ->
/// `8.0.500`. `None` when the version carries no band at all.
fn band_upper_bound(version: &str) -> Option<String> {
    let band = feature_band(version)?;
    let mut parts = version.split('.');
    let major = parts.next()?;
    let minor = parts.next()?;

    Some(format!("{major}.{minor}.{}", (band + 1) * 100))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(content: &str) -> Option<String> {
        parse(content).unwrap().map(|spec| spec.to_string())
    }

    #[test]
    fn no_sdk_section_is_no_pin() {
        assert_eq!(spec("{}"), None);
        assert_eq!(spec(r#"{"msbuild-sdks": {"a": "1.0.0"}}"#), None);
    }

    #[test]
    fn roll_forward_without_a_version_is_no_pin() {
        assert_eq!(spec(r#"{"sdk": {"rollForward": "latestMajor"}}"#), None);
    }

    #[test]
    fn defaults_to_the_pinned_feature_band() {
        // The SDK's default is `latestPatch`, which is band-locked: 8.0.500 is
        // a different band and a `~8.0.404` mapping would wrongly accept it.
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404"}}"#).as_deref(),
            Some(">=8.0.404 && <8.0.500")
        );
        assert_eq!(
            spec(r#"{"sdk": {"version": "9.0.101"}}"#).as_deref(),
            Some(">=9.0.101 && <9.0.200")
        );
    }

    #[test]
    fn versions_predating_feature_bands_fall_back_to_the_major_minor() {
        // Two-digit patches (1.0.4, 2.1.14) have no band to stay inside.
        assert_eq!(
            spec(r#"{"sdk": {"version": "2.1.14"}}"#).as_deref(),
            Some("~2.1.14")
        );
    }

    #[test]
    fn disable_pins_exactly() {
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404", "rollForward": "disable"}}"#).as_deref(),
            Some("8.0.404")
        );
    }

    #[test]
    fn feature_rolls_across_bands_but_never_below_the_pin() {
        // `~8.0` would have matched 8.0.100, i.e. a *lower* band than the pin,
        // something `rollForward` never does.
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404", "rollForward": "latestFeature"}}"#).as_deref(),
            Some("~8.0.404")
        );
    }

    #[test]
    fn minor_and_major_widen_without_going_backwards() {
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404", "rollForward": "latestMinor"}}"#).as_deref(),
            Some("^8.0.404")
        );
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404", "rollForward": "latestMajor"}}"#).as_deref(),
            Some(">=8.0.404")
        );
    }

    #[test]
    fn every_mode_keeps_the_pin_as_its_lower_bound() {
        // The invariant behind all of the above: `rollForward` rolls forward
        // only, so no mode may resolve an SDK older than the pinned one.
        for mode in [
            "disable",
            "patch",
            "latestPatch",
            "feature",
            "latestFeature",
            "minor",
            "latestMinor",
            "major",
            "latestMajor",
        ] {
            let content =
                format!(r#"{{"sdk": {{"version": "8.0.404", "rollForward": "{mode}"}}}}"#);
            let rendered = spec(&content).expect("no spec produced");

            assert!(
                rendered.contains("8.0.404"),
                "{mode} dropped the pinned patch: {rendered}"
            );
        }
    }

    #[test]
    fn roll_forward_is_case_insensitive() {
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404", "rollForward": "LatestFeature"}}"#).as_deref(),
            Some("~8.0.404")
        );
        assert_eq!(
            spec(r#"{"sdk": {"version": "8.0.404", "rollForward": "DISABLE"}}"#).as_deref(),
            Some("8.0.404")
        );
    }

    #[test]
    fn settings_the_host_ignores_pin_nothing() {
        // The host ignores the whole `sdk` object for these, and uses the
        // latest SDK.
        assert!(
            parse(r#"{"sdk": {"version": "8.0.404", "rollForward": "somethingNew"}}"#).is_err()
        );
        assert!(parse(r#"{"sdk": {"version": "8.0"}}"#).is_err());
        assert!(parse(r#"{"sdk": {"version": "8.0.4xx"}}"#).is_err());
    }

    #[test]
    fn allows_comments() {
        assert_eq!(
            spec(
                r#"{
                  // Pinned for CI
                  "sdk": { "version": "8.0.404" /* latestPatch */ }
                }"#
            )
            .as_deref(),
            Some(">=8.0.404 && <8.0.500")
        );
    }

    #[test]
    fn prerelease_pins_pass_through() {
        assert_eq!(
            spec(r#"{"sdk": {"version": "11.0.100-preview.7.26381.103", "rollForward": "disable", "allowPrerelease": true}}"#)
                .as_deref(),
            Some("11.0.100-preview.7.26381.103")
        );
    }
}

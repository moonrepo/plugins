// Virtual environments

use super::has_arg;
use common::debug;
use proto_pdk_api::{AnyResult, MatchesVersion, UnresolvedVersionSpec, Version, VirtualPath};
use starbase_utils::fs;

/// The Python version that a venv was created with, from its `pyvenv.cfg`.
/// The stdlib writes it as `version`, and uv as `version_info`.
pub fn parse_pyvenv_cfg_version(content: &str) -> Option<Version> {
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };

        if matches!(key.trim(), "version" | "version_info") {
            // Only the release, like `3.15.0` from `3.15.0rc2`
            let release = value
                .trim()
                .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
                .next()?;

            return Version::parse(release).ok();
        }
    }

    None
}

/// Whether a venv's Python satisfies the configured version. Build metadata
/// and pre-releases are ignored, as the venv only records the release.
/// Aliases can't be compared, so they always match.
pub fn is_venv_version_compatible(venv_version: &Version, spec: &UnresolvedVersionSpec) -> bool {
    match spec {
        UnresolvedVersionSpec::Version(version) => {
            version.major == venv_version.major
                && version.minor == venv_version.minor
                && version.patch == venv_version.patch
        }
        UnresolvedVersionSpec::Requirement(req) => req.matches(venv_version),
        UnresolvedVersionSpec::Range(range) => range.matches(venv_version),
        _ => true,
    }
}

/// Whether the venv was created with a Python that doesn't match `version`.
fn is_venv_stale(venv_dir: &VirtualPath, version: Option<&UnresolvedVersionSpec>) -> bool {
    let Some(version) = version else {
        return false;
    };

    let Some(venv_version) = fs::read_file(venv_dir.join("pyvenv.cfg"))
        .ok()
        .and_then(|content| parse_pyvenv_cfg_version(&content))
    else {
        return false;
    };

    if is_venv_version_compatible(&venv_version, version) {
        return false;
    }

    debug!("Recreating {venv_dir}, as its Python {venv_version} doesn't match {version}");

    true
}

/// Whether to run the command that creates the venv, with the args it's run with.
/// A venv that was created with another Python than the configured version is
/// removed, so that it's recreated.
pub fn should_create_venv(
    venv_dir: &VirtualPath,
    version: Option<&UnresolvedVersionSpec>,
    args: &[String],
) -> AnyResult<bool> {
    if !venv_dir.exists() {
        return Ok(true);
    }

    // When the configured Python changed, recreate the venv with it. Deleting it
    // also takes the old venv's Python off PATH, which would otherwise run the
    // create command, and recreate the venv on the old version.
    if is_venv_stale(venv_dir, version) {
        fs::remove_dir_all(venv_dir)?;

        return Ok(true);
    }

    // If `--clear` is not passed (the same for all managers), then we
    // can just avoid the overhead of initializing the venv again
    Ok(has_arg(args, "--clear"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use starbase_sandbox::create_empty_sandbox;

    fn version(value: &str) -> Version {
        Version::parse(value).unwrap()
    }

    fn spec(value: &str) -> UnresolvedVersionSpec {
        UnresolvedVersionSpec::parse(value).unwrap()
    }

    #[test]
    fn parses_stdlib_and_uv_keys() {
        assert_eq!(
            parse_pyvenv_cfg_version("home = /bin\nversion = 3.14.6\nexecutable = /bin/python"),
            Some(version("3.14.6"))
        );
        assert_eq!(
            parse_pyvenv_cfg_version(
                "home = /bin\nimplementation = CPython\nversion_info = 3.13.2"
            ),
            Some(version("3.13.2"))
        );
        assert_eq!(
            parse_pyvenv_cfg_version("version_info = 3.15.0rc2"),
            Some(version("3.15.0"))
        );
    }

    #[test]
    fn skips_missing_or_invalid_versions() {
        assert_eq!(parse_pyvenv_cfg_version("home = /bin"), None);
        assert_eq!(parse_pyvenv_cfg_version("version = unknown"), None);
    }

    #[test]
    fn compares_versions() {
        let venv = version("3.14.6");

        assert!(is_venv_version_compatible(&venv, &spec("3.14.6")));
        assert!(is_venv_version_compatible(&venv, &spec("3.14.6+20260101")));
        assert!(!is_venv_version_compatible(&venv, &spec("3.14.7")));
        assert!(is_venv_version_compatible(&venv, &spec("3.14")));
        assert!(!is_venv_version_compatible(&venv, &spec("3.13")));
        assert!(is_venv_version_compatible(&venv, &spec("^3.12")));
        assert!(is_venv_version_compatible(&venv, &spec("latest")));
    }

    #[test]
    fn creates_a_missing_or_stale_venv() {
        let sandbox = create_empty_sandbox();
        let venv_dir = VirtualPath::new(sandbox.path().join(".venv"));

        assert!(should_create_venv(&venv_dir, Some(&spec("3.14")), &[]).unwrap());

        sandbox.create_file(".venv/pyvenv.cfg", "version = 3.13.2");

        assert!(!should_create_venv(&venv_dir, None, &[]).unwrap());
        assert!(!should_create_venv(&venv_dir, Some(&spec("3.13")), &[]).unwrap());
        assert!(should_create_venv(&venv_dir, Some(&spec("3.13")), &["--clear".into()]).unwrap());
        assert!(venv_dir.exists());

        assert!(should_create_venv(&venv_dir, Some(&spec("3.14")), &[]).unwrap());
        assert!(!venv_dir.exists());
    }
}

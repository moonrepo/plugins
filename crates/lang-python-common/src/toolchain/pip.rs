// pip and `uv pip`

use super::PyProject;
use common::debug;
use proto_pdk_api::{AnyResult, VirtualPath};
use starbase_utils::fs;
use std::str::FromStr;

/// The version of pip from the name of its `pip-<version>.dist-info` directory.
pub fn parse_pip_dist_info_version(name: &str) -> Option<pep440_rs::Version> {
    let version = name.strip_prefix("pip-")?.strip_suffix(".dist-info")?;

    pep440_rs::Version::from_str(version).ok()
}

/// Whether pip supports `--group` (PEP 735), which pip 25.1 added.
pub fn pip_supports_dependency_groups(version: &pep440_rs::Version) -> bool {
    version.release() >= [25, 1].as_slice()
}

/// Whether the venv's pip supports `--group`, from the `pip-<version>.dist-info`
/// in its `site-packages`. A venv gets the pip that ships with its Python, which
/// can predate pip 25.1, and `setup_environment` creates it before the install.
fn venv_pip_supports_groups(venv_dir: &VirtualPath) -> AnyResult<bool> {
    // `Lib/site-packages` on Windows, and `lib/python3.X/site-packages` elsewhere
    let mut site_packages_dirs = vec![venv_dir.join("Lib").join("site-packages").to_path_buf()];

    for entry in fs::read_dir(venv_dir.join("lib"))? {
        if entry.file_name().to_string_lossy().starts_with("python") {
            site_packages_dirs.push(entry.path().join("site-packages"));
        }
    }

    for dir in site_packages_dirs {
        for entry in fs::read_dir(&dir)? {
            if let Some(version) = parse_pip_dist_info_version(&entry.file_name().to_string_lossy())
            {
                if pip_supports_dependency_groups(&version) {
                    return Ok(true);
                }

                debug!("Skipping the dev group, as pip {version} predates --group (pip 25.1)");

                return Ok(false);
            }
        }
    }

    debug!("Skipping the dev group, as {venv_dir} has no pip");

    Ok(false)
}

/// Append what pip and `uv pip` install from: a lockfile or requirements file,
/// or else the project in `pyproject.toml`. Returns false when there's nothing
/// to install.
pub fn append_pip_install_sources(
    root: &VirtualPath,
    is_uv: bool,
    production: bool,
    venv_dir: &VirtualPath,
    args: &mut Vec<String>,
) -> AnyResult<bool> {
    // pip only reads `pylock.toml` experimentally, and fails on a local project in it
    if is_uv && root.join("pylock.toml").exists() {
        args.push("-r".into());
        args.push("pylock.toml".into());
    } else if root.join("requirements.txt").exists() {
        args.push("-r".into());
        args.push("requirements.txt".into());
    } else if root.join("requirements.in").exists() {
        args.push("-r".into());
        args.push("requirements.in".into());
    } else {
        let manifest = PyProject::load(root.join("pyproject.toml"))?;

        if manifest.project.is_none() {
            return Ok(false);
        }

        // Like uv, which installs `dev` by default
        let with_dev_group = !production
            && manifest.has_dependency_group("dev")
            && (is_uv || venv_pip_supports_groups(venv_dir)?);

        // Like uv, only install the project itself when it's built by a backend,
        // as setuptools' discovery fails for flat layouts without one
        if manifest.has_build_system() || manifest.has_dynamic_dependencies() {
            args.push("-e".into());
            args.push(".".into());
        } else {
            let deps = manifest.get_dependencies();

            if deps.is_empty() && !with_dev_group {
                return Ok(false);
            }

            // pip can't install only the dependencies of a project
            if is_uv {
                args.push("-r".into());
                args.push("pyproject.toml".into());
            } else {
                args.extend(deps.into_iter().map(|req| req.to_string()));
            }
        }

        if with_dev_group {
            args.push("--group".into());
            args.push("dev".into());
        }
    }

    if root.join("constraints.txt").exists() {
        args.push("-c".into());
        args.push("constraints.txt".into());
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pip_dist_info_versions() {
        let pip = |name: &str| parse_pip_dist_info_version(name).map(|v| v.to_string());

        assert_eq!(pip("pip-25.1.dist-info"), Some("25.1".into()));
        assert_eq!(pip("pip-24.0.dist-info"), Some("24.0".into()));
        assert_eq!(pip("pip-26.1.2.dist-info"), Some("26.1.2".into()));
        assert_eq!(pip("pip-tools-7.4.1.dist-info"), None);
        assert_eq!(pip("pip"), None);
        assert_eq!(pip("six-1.17.0.dist-info"), None);
    }

    #[test]
    fn checks_pip_dependency_group_support() {
        let supports = |value: &str| {
            pip_supports_dependency_groups(&pep440_rs::Version::from_str(value).unwrap())
        };

        assert!(supports("25.1"));
        assert!(supports("25.1.1"));
        assert!(supports("26.0"));
        assert!(!supports("25.0.1"));
        assert!(!supports("24.3.1"));
    }
}

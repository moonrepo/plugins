use crate::config::*;
use crate::managers::*;
use crate::pyproject_toml::{PyProjectToml, normalize_distribution_name, normalize_path};
use crate::venv::to_uv_python_request;
use extism_pdk::*;
use moon_config::DependencyScope;
use moon_pdk::VirtualPathExt;
use moon_pdk::{locate_root, locate_root_many_with_check, parse_toolchain_config_schema};
use moon_pdk_api::*;
use pep508_rs::{Requirement, VersionOrUrl};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use toolchain_common::{DirCache, RootLocator};

#[plugin_fn]
pub fn define_requirements(
    Json(input): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    let config = parse_toolchain_config_schema::<PythonToolchainConfig>(input.toolchain_config)?;

    // Package managers must be set up after Python. Python has no install or
    // environment of its own, as the package manager creates the venv and installs
    // dependencies, so they're linked through its fall-throughs, which only
    // include the requirements that run before
    let require_after = |id: String| ToolchainRequirement {
        id: Id::raw(id),
        install_dependencies: Some(RequirementPhase::Before),
        setup_toolchain: Some(RequirementPhase::After),
        setup_environment: Some(RequirementPhase::Before),
    };

    Ok(Json(DefineRequirementsOutput {
        requires: match config.package_manager {
            // `uv pip` installs and creates the venv with the uv toolchain,
            // which installs with the pip toolchain's args
            Some(PythonPackageManager::UvPip) => {
                vec![
                    require_after("unstable_uv".into()),
                    require_after("unstable_pip".into()),
                ]
            }
            Some(package_manager) => vec![require_after(format!("unstable_{package_manager}"))],
            None => vec![],
        },
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn extend_project_graph(
    Json(input): Json<ExtendProjectGraphInput>,
) -> FnResult<Json<ExtendProjectGraphOutput>> {
    let config = parse_toolchain_config_schema::<PythonToolchainConfig>(input.toolchain_config)?;
    let is_poetry = matches!(config.package_manager, Some(PythonPackageManager::Poetry));
    let is_uv = matches!(
        config.package_manager,
        Some(PythonPackageManager::Uv | PythonPackageManager::UvPip)
    );
    let mut output = ExtendProjectGraphOutput::default();
    let mut input_files = vec![];

    // First pass, gather all manifests, and the project for each package name and root
    let mut manifests = BTreeMap::default();
    let mut names = BTreeMap::default();
    let mut roots = BTreeMap::default();

    for (id, source) in input.project_sources {
        let project_root = input.context.get_project_root_from_source(&source);
        let manifest_path = project_root.join("pyproject.toml");

        if !manifest_path.exists() {
            continue;
        }

        let manifest = PyProjectToml::load(manifest_path)?;
        let name = manifest
            .project
            .as_ref()
            .and_then(|project| project.name.clone())
            .or_else(|| {
                // Poetry 1.x projects only have `[tool.poetry]`
                if is_poetry {
                    manifest
                        .get_tool_poetry()
                        .and_then(|poetry| poetry.name.clone())
                } else {
                    None
                }
            });

        // A manifest without a name isn't a package, like one that only configures tools
        let Some(name) = name else {
            continue;
        };

        names.insert(normalize_distribution_name(&name), id.clone());
        roots.insert(normalize_path(&project_root), id.clone());
        manifests.insert(id, (project_root, name, manifest));
    }

    // Second pass, extract packages and their relationships
    let mut workspace_roots = BTreeMap::default();

    for (id, (project_root, name, manifest)) in &manifests {
        let mut project_output = ExtendProjectOutput {
            alias: Some(name.to_owned()),
            ..Default::default()
        };

        // Members inherit the workspace root's sources, and their own take precedence.
        // Paths are relative to the manifest that declares them.
        let mut uv_sources = BTreeMap::default();
        let workspace_root = if is_uv {
            find_uv_workspace_root(project_root, &mut workspace_roots)?
        } else {
            None
        };

        if let Some((root_dir, root_manifest)) = &workspace_root {
            if !input_files.contains(&root_manifest.path) {
                input_files.push(root_manifest.path.clone());
            }

            for (name, source) in root_manifest
                .get_tool_uv()
                .iter()
                .flat_map(|uv| &uv.sources)
            {
                uv_sources.insert(normalize_distribution_name(name), (root_dir, source));
            }
        }

        if is_uv {
            for (name, source) in manifest.get_tool_uv().iter().flat_map(|uv| &uv.sources) {
                uv_sources.insert(normalize_distribution_name(name), (project_root, source));
            }
        }

        let mut add_dependency = |dep_id: &Id, scope: DependencyScope, label: &str| {
            // A dependency in multiple tables keeps the first, and most important, scope
            if dep_id != id
                && !project_output
                    .dependencies
                    .iter()
                    .any(|dep| &dep.id == dep_id)
            {
                project_output.dependencies.push(ProjectDependency {
                    id: dep_id.to_owned(),
                    scope,
                    via: Some(format!("requirement {label}")),
                });
            }
        };

        let resolve_path =
            |dir: &VirtualPath, path: &str| roots.get(&normalize_path(&dir.join(path)));

        let mut extract_implicit_deps = |reqs: Vec<Requirement>, scope: DependencyScope| {
            for req in reqs {
                let req_name = normalize_distribution_name(req.name.as_ref());

                // A URL is never local
                if matches!(req.version_or_url, Some(VersionOrUrl::Url(_))) {
                    continue;
                }

                let dep_id = match uv_sources.get(&req_name) {
                    // A uv source decides: a path links to the project at that path,
                    // and a workspace source to the member with the name
                    Some((dir, source)) => source
                        .get_paths()
                        .into_iter()
                        .find_map(|path| resolve_path(dir, path))
                        .or_else(|| {
                            if source.is_workspace() {
                                names.get(&req_name)
                            } else {
                                None
                            }
                        }),
                    // Otherwise only a requirement without a version is local
                    None if req.version_or_url.is_none() => names.get(&req_name),
                    None => None,
                };

                if let Some(dep_id) = dep_id {
                    add_dependency(dep_id, scope, req.name.as_ref());
                }
            }
        };

        extract_implicit_deps(manifest.get_dependencies(), DependencyScope::Production);
        extract_implicit_deps(
            manifest.get_optional_dependencies(),
            DependencyScope::Production,
        );
        extract_implicit_deps(
            manifest.get_dependency_groups(),
            DependencyScope::Development,
        );

        if is_uv {
            extract_implicit_deps(
                manifest.get_uv_dev_dependencies(),
                DependencyScope::Development,
            );
        }

        // Poetry only installs path dependencies locally, as versions come from the index
        if is_poetry && let Some(poetry) = manifest.get_tool_poetry() {
            let tables = [(&poetry.dependencies, DependencyScope::Production)]
                .into_iter()
                .chain(
                    poetry
                        .group
                        .values()
                        .map(|group| (&group.dependencies, DependencyScope::Development)),
                )
                .chain([(&poetry.dev_dependencies, DependencyScope::Development)]);

            for (deps, scope) in tables {
                for (dep_name, dep) in deps {
                    if let Some(dep_id) = dep
                        .get_paths()
                        .into_iter()
                        .find_map(|path| resolve_path(project_root, path))
                    {
                        add_dependency(dep_id, scope, dep_name);
                    }
                }
            }
        }

        output
            .extended_projects
            .insert(id.to_owned(), project_output);

        if !input_files.contains(&manifest.path) {
            input_files.push(manifest.path.clone());
        }
    }

    output.input_files = input_files;

    Ok(Json(output))
}

type UvWorkspaceRoot = (VirtualPath, Rc<PyProjectToml>);

/// Find the uv workspace that a project belongs to, by traversing upwards
/// to the first `pyproject.toml` with `[tool.uv.workspace]`, like uv.
fn find_uv_workspace_root(
    project_root: &VirtualPath,
    cache: &mut BTreeMap<PathBuf, Option<Rc<PyProjectToml>>>,
) -> AnyResult<Option<UvWorkspaceRoot>> {
    let mut found = None;

    locate_root_many_with_check(project_root, &["pyproject.toml"], |dir| {
        let key = dir.to_path_buf();

        if !cache.contains_key(&key) {
            let manifest = PyProjectToml::load(dir.join("pyproject.toml"))?;

            cache.insert(
                key.clone(),
                manifest.is_uv_workspace().then(|| Rc::new(manifest)),
            );
        }

        if let Some(Some(manifest)) = cache.get(&key) {
            found = Some((dir.to_owned(), Rc::clone(manifest)));

            return Ok(true);
        }

        Ok(false)
    })?;

    Ok(found)
}

/// Activate the closest venv, like its `activate` script does.
fn activate_venv(
    config: &PythonToolchainConfig,
    current_dir: &VirtualPath,
    output: &mut ExtendCommandOutput,
) -> AnyResult<()> {
    let Some(venv_parent) = locate_root(current_dir, &config.venv_name) else {
        return Ok(());
    };

    let Some(venv_root) = venv_parent.join(&config.venv_name).to_real_path()? else {
        return Ok(());
    };

    output.paths.push(venv_root.join("Scripts").to_path_buf());
    output.paths.push(venv_root.join("bin").to_path_buf());

    // Env values are passed on as they are, so they need the real path,
    // which Poetry and `uv pip` install into, unlike `.venv` alone
    let venv_root = venv_root.to_string_lossy().to_string();

    output.env.insert("VIRTUAL_ENV".into(), venv_root.clone());

    // uv ignores `VIRTUAL_ENV` for projects, and always uses `.venv`. Only set it for
    // other names, as an absolute path applies to every project that uv touches.
    if config.package_manager == Some(PythonPackageManager::Uv) && config.venv_name != ".venv" {
        output
            .env
            .insert("UV_PROJECT_ENVIRONMENT".into(), venv_root);
    }

    Ok(())
}

#[plugin_fn]
pub fn extend_command(
    Json(input): Json<ExtendCommandInput>,
) -> FnResult<Json<ExtendCommandOutput>> {
    let config = parse_toolchain_config_schema::<PythonToolchainConfig>(input.toolchain_config)?;
    let mut output = ExtendTaskCommandOutput::default();

    activate_venv(&config, &input.current_dir, &mut output)?;

    // uv picks its Python from `.python-version` and `requires-python` before PATH,
    // so point its commands and tasks at the configured version (D2)
    if matches!(
        config.package_manager,
        Some(PythonPackageManager::Uv | PythonPackageManager::UvPip)
    ) && let Some(request) = config.version.as_ref().and_then(to_uv_python_request)
    {
        output.env.insert("UV_PYTHON".into(), request);
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn locate_dependencies_root(
    Json(input): Json<LocateDependenciesRootInput>,
) -> FnResult<Json<LocateDependenciesRootOutput>> {
    let mut roots = locate_roots(&[input.starting_dir], input.toolchain_config)?;

    Ok(Json(roots.pop().unwrap_or_default()))
}

#[plugin_fn]
pub fn locate_dependencies_roots(
    Json(input): Json<LocateDependenciesRootsInput>,
) -> FnResult<Json<LocateDependenciesRootsOutput>> {
    Ok(Json(LocateDependenciesRootsOutput {
        roots: locate_roots(&input.starting_dirs, input.toolchain_config)?,
    }))
}

fn locate_roots(
    starting_dirs: &[VirtualPath],
    toolchain_config: json::Value,
) -> AnyResult<Vec<LocateDependenciesRootOutput>> {
    let config = parse_toolchain_config_schema::<PythonToolchainConfig>(toolchain_config)?;

    let Some(package_manager) = config.package_manager else {
        return Ok(starting_dirs
            .iter()
            .map(|_| LocateDependenciesRootOutput::default())
            .collect());
    };

    let manifest_names = match package_manager {
        PythonPackageManager::Pip | PythonPackageManager::UvPip => {
            vec!["pyproject.toml", "requirements.in"]
        }
        PythonPackageManager::Poetry => vec!["pyproject.toml"],
        PythonPackageManager::Uv => vec!["pyproject.toml"],
    };

    let lock_names = match package_manager {
        PythonPackageManager::Pip | PythonPackageManager::UvPip => {
            vec!["pylock.toml", "requirements.txt"]
        }
        PythonPackageManager::Poetry => vec!["poetry.lock"],
        PythonPackageManager::Uv => vec!["uv.lock"],
    };

    let mut locator = RootLocator::default();
    let mut workspace_members = DirCache::default();
    let mut roots = vec![];

    // Members are only extracted from tools (like uv workspaces)
    let load_members = |dir: &VirtualPath| {
        Ok(PyProjectToml::load(dir.join("pyproject.toml"))?.extract_members(package_manager))
    };

    for starting_dir in starting_dirs {
        let mut output = LocateDependenciesRootOutput::default();

        // First attempt: find lock files
        if let Some(root) = locator.locate(starting_dir, &lock_names) {
            output.members = workspace_members.get_or_load(&root, load_members)?.clone();
            output.root = Some(root);
        }
        // Second attempt: find workspace-compatible manifest files
        else if let Some((root, members)) =
            locator.locate_with_check(starting_dir, &manifest_names, |dir| {
                Ok(workspace_members.get_or_load(dir, load_members)?.clone())
            })?
        {
            output.members = Some(members);
            output.root = Some(root);
        }
        // Last attempt: find a manifest file (project only)
        else {
            output.root = locator.locate(starting_dir, &manifest_names);
        }

        roots.push(output);
    }

    Ok(roots)
}

#[plugin_fn]
pub fn parse_lock(Json(input): Json<ParseLockInput>) -> FnResult<Json<ParseLockOutput>> {
    let mut output = ParseLockOutput::default();

    let result = match input.path.file_name().and_then(|name| name.to_str()) {
        Some("pylock.toml") => parse_pylock_toml(&input.path, &mut output),
        Some("poetry.lock") => parse_poetry_lock(&input.path, &mut output),
        Some("requirements.txt") => parse_requirements_txt(&input.path, &mut output),
        Some("uv.lock") => parse_uv_lock(&input.path, &mut output),
        _ => Ok(()),
    };

    // ADR-0008.8
    if let Err(error) = result {
        return Err(anyhow!("Failed to parse <file>{}</file>: {error}", input.path).into());
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn parse_manifest(
    Json(input): Json<ParseManifestInput>,
) -> FnResult<Json<ParseManifestOutput>> {
    let mut output = ParseManifestOutput::default();

    match input.path.file_name().and_then(|name| name.to_str()) {
        Some("pyproject.toml") => parse_pyproject_toml(&input.path, &mut output)?,
        Some("requirements.in") => parse_requirements_in(&input.path, &mut output)?,
        _ => {}
    };

    Ok(Json(output))
}

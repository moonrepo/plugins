use crate::config::*;
use crate::infer_tasks::TasksInferrer;
use crate::lockfiles::*;
use crate::package_json::PackageJson;
use extism_pdk::*;
use lang_javascript_common::{NUB_LOCK_NAMES, SharedPackageManagerConfig, version_satisfies};
use moon_common::path::paths_are_equal;
use moon_config::DependencyScope;
use moon_pdk::{VirtualPathExt, load_toolchain_config, parse_toolchain_config_schema};
use moon_pdk_api::*;
use nodejs_package_json::{VersionProtocol, WorkspaceProtocol};
use rustc_hash::FxHashMap;
use starbase_utils::yaml;
use std::collections::BTreeMap;
use std::path::PathBuf;
use toolchain_common::{DirCache, RootLocator};

#[plugin_fn]
pub fn extend_project_graph(
    Json(input): Json<ExtendProjectGraphInput>,
) -> FnResult<Json<ExtendProjectGraphOutput>> {
    let config =
        parse_toolchain_config_schema::<JavaScriptToolchainConfig>(input.toolchain_config)?;
    let mut output = ExtendProjectGraphOutput::default();

    // First pass, gather all packages and their manifests
    let mut packages = BTreeMap::default();

    for (id, source) in input.project_sources {
        let project_root = input.context.get_project_root_from_source(&source);
        let package_path = project_root.join("package.json");

        if package_path.exists() {
            let mut manifest = PackageJson::load(package_path)?;

            // Remove fields we don't need to avoid eating a ton of memory
            manifest.browser = None;
            manifest.imports = None;
            manifest.exports = None;
            manifest.resolutions = None;
            manifest.dev_engines = None;
            manifest.engines = None;
            manifest.workspaces = None;
            manifest.catalog = None;
            manifest.catalogs = None;
            manifest.other_fields.clear();

            // We need to track all packages, even those without a name
            packages.insert(
                manifest
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("@moon-js-toolchain/{id}")),
                (id, project_root, manifest),
            );
        }
    }

    // Second pass, extract packages and their relationships
    for (id, project_root, manifest) in packages.values() {
        let mut project_output = ExtendProjectOutput::default();

        let mut extract_implicit_deps =
            |package_deps: &Option<BTreeMap<String, VersionProtocol>>,
             scope: DependencyScope|
             -> AnyResult<()> {
                let Some(deps) = package_deps else {
                    return Ok(());
                };

                for (dep_name, dep_version) in deps {
                    let Some((dep_id, dep_root, _)) = packages.get(dep_name) else {
                        continue;
                    };

                    // Only inherit if the dependency is in the local workspace
                    let is_local = match dep_version {
                        VersionProtocol::File(rel_path)
                        | VersionProtocol::Link(rel_path)
                        | VersionProtocol::Portal(rel_path) => {
                            paths_are_equal(dep_root, project_root.join(rel_path))
                        }
                        VersionProtocol::Requirement(req) if req.comparators.is_empty() => {
                            packages.contains_key(dep_name)
                        }
                        VersionProtocol::Workspace(_) => true,
                        _ => false,
                    };

                    if is_local {
                        project_output.dependencies.push(ProjectDependency {
                            id: dep_id.to_owned(),
                            scope,
                            via: Some(format!("package {dep_name}")),
                        });
                    }
                }

                Ok(())
            };

        if let Some(name) = &manifest.name {
            project_output.alias = Some(name.to_owned());
        }

        extract_implicit_deps(&manifest.dependencies, DependencyScope::Production)?;
        extract_implicit_deps(&manifest.dev_dependencies, DependencyScope::Development)?;
        extract_implicit_deps(&manifest.peer_dependencies, DependencyScope::Peer)?;
        extract_implicit_deps(&manifest.optional_dependencies, DependencyScope::Build)?;

        if config.infer_tasks_from_scripts
            && let Some(package_manager) = config.package_manager
        {
            if package_manager == JavaScriptPackageManager::Deno {
                let deno_manifest = DenoJson::load_from(project_root)?;

                project_output.tasks.extend(
                    TasksInferrer::new(&config).infer_from_deno_tasks(&deno_manifest.tasks)?,
                );
            } else if let Some(scripts) = &manifest.scripts {
                project_output.tasks.extend(
                    TasksInferrer::new(&config)
                        .infer_from_package_scripts(BTreeMap::from_iter(scripts))?,
                );
            }
        }

        output
            .extended_projects
            .insert(id.to_owned(), project_output);

        output.input_files.push(manifest.path.clone());
    }

    Ok(Json(output))
}

fn gather_shared_paths(
    context: &MoonContext,
    project: &ProjectFragment,
    paths: &mut Vec<PathBuf>,
) -> AnyResult<()> {
    // Local packages upwards to the root
    let mut current_dir = context.get_project_root(project);

    while current_dir != context.workspace_root {
        if let Some(bin_dir) = current_dir
            .join("node_modules")
            .join(".bin")
            .to_real_path()?
        {
            paths.push(bin_dir.to_path_buf());
        }

        match current_dir.parent() {
            Some(dir) => {
                current_dir = dir;
            }
            None => {
                break;
            }
        }
    }

    if let Some(bin_dir) = context
        .workspace_root
        .join("node_modules")
        .join(".bin")
        .to_real_path()?
    {
        paths.push(bin_dir.to_path_buf());
    }

    Ok(())
}

#[plugin_fn]
pub fn extend_task_command(
    Json(input): Json<ExtendTaskCommandInput>,
) -> FnResult<Json<ExtendTaskCommandOutput>> {
    let mut output = ExtendTaskCommandOutput::default();

    gather_shared_paths(&input.context, &input.project, &mut output.paths)?;

    Ok(Json(output))
}

#[plugin_fn]
pub fn extend_task_script(
    Json(input): Json<ExtendTaskScriptInput>,
) -> FnResult<Json<ExtendTaskScriptOutput>> {
    let mut output = ExtendTaskScriptOutput::default();

    gather_shared_paths(&input.context, &input.project, &mut output.paths)?;

    Ok(Json(output))
}

#[plugin_fn]
pub fn define_requirements(
    Json(input): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    let config =
        parse_toolchain_config_schema::<JavaScriptToolchainConfig>(input.toolchain_config)?;
    let mut output = DefineRequirementsOutput::default();

    if let Some(package_manager) = config.package_manager {
        let mut ids = vec![];

        if !package_manager.is_standalone() {
            ids.push("node".to_string());
        }

        ids.push(package_manager.to_string());

        // JavaScript doesn't setup a toolchain or environment, nor install
        // dependencies, as the package manager does, so they're linked through
        // its fall-throughs, which only include the requirements that run before
        output.requires = ids
            .into_iter()
            .map(|id| ToolchainRequirement {
                id: Id::raw(id),
                install_dependencies: Some(RequirementPhase::Before),
                setup_toolchain: Some(RequirementPhase::Before),
                setup_environment: Some(RequirementPhase::Before),
            })
            .collect();
    }

    Ok(Json(output))
}

fn get_var_key(prefix: &str, root: &VirtualPath) -> String {
    format!("{prefix}:{}", root.to_string().trim_end_matches('/'))
}

fn load_catalogs(root: &VirtualPath) -> AnyResult<CatalogsMap> {
    if let Some(data) = var::get::<String>(get_var_key("workspace-catalogs", root))? {
        return Ok(json::from_str(&data)?);
    }

    Ok(FxHashMap::default())
}

fn extract_workspace_members_and_catalogs(
    package_manager: JavaScriptPackageManager,
    root: &VirtualPath,
) -> AnyResult<Option<Vec<String>>> {
    let members_cache_key = get_var_key("workspace-members", root);
    let catalogs_cache_key = get_var_key("workspace-catalogs", root);
    let mut members = None;
    let mut catalogs = None;

    // Reduce the amount of file system operations for every package
    // within the workspace by caching the found members for this directory
    if let Some(cache) = var::get::<String>(&members_cache_key)? {
        let members: Vec<String> = json::from_str(&cache)?;

        return Ok(Some(members));
    }

    // Package manager specific files
    match package_manager {
        JavaScriptPackageManager::Deno => {
            let deno = DenoJson::load_from(root)?;

            catalogs = deno.extract_catalogs();
            members = deno.workspace.map(|ws| ws.get_members().to_vec());
        }
        // Nub reads `pnpm-workspace.yaml` when operating on a pnpm
        // workspace, otherwise `package.json` (handled below)
        JavaScriptPackageManager::Nub | JavaScriptPackageManager::Pnpm => {
            let workspace_file = root.join("pnpm-workspace.yaml");

            if workspace_file.exists() {
                let workspace: PnpmWorkspace = yaml::read_file(workspace_file)?;

                catalogs = workspace.extract_catalogs();
                members = workspace.packages;
            }
        }
        JavaScriptPackageManager::Yarn => {
            let yarnrc_file = root.join(".yarnrc.yml");

            if yarnrc_file.exists() {
                let yarnrc: YarnRc = yaml::read_file(yarnrc_file)?;

                catalogs = yarnrc.extract_catalogs();
            }
        }
        _ => {}
    };

    // Otherwise `package.json` itself
    if catalogs.is_none() || members.is_none() {
        let package_json = PackageJson::load(root.join("package.json"))?;

        if catalogs.is_none() {
            catalogs = package_json.extract_catalogs();
        }

        if members.is_none() {
            members = package_json.extract_members();
        }
    }

    // Cache the result!
    if let Some(catalogs) = &catalogs {
        var::set(catalogs_cache_key, json::to_string(catalogs)?)?;
    }

    if let Some(members) = &members {
        var::set(members_cache_key, json::to_string(members)?)?;
    }

    Ok(members)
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
    let config = parse_toolchain_config_schema::<JavaScriptToolchainConfig>(toolchain_config)?;

    let Some(package_manager) = config.package_manager else {
        return Ok(starting_dirs
            .iter()
            .map(|_| LocateDependenciesRootOutput::default())
            .collect());
    };

    let package_manager_config: SharedPackageManagerConfig =
        load_toolchain_config(package_manager.to_string())?;

    let manifest_names = match package_manager {
        JavaScriptPackageManager::Deno => vec!["deno.json", "deno.jsonc", "package.json"],
        _ => vec!["package.json"],
    };

    let workspace_manifest_names = match package_manager {
        JavaScriptPackageManager::Deno => vec!["deno.json", "deno.jsonc", "package.json"],
        JavaScriptPackageManager::Nub | JavaScriptPackageManager::Pnpm => {
            vec!["pnpm-workspace.yaml", "package.json"]
        }
        _ => vec!["package.json"],
    };

    let lock_names = match package_manager {
        JavaScriptPackageManager::Bun => vec!["bun.lock", "bun.lockb"],
        JavaScriptPackageManager::Deno => {
            // Deno v2.9 can seed deno.lock from existing Node package manager
            // lockfiles, so treat them as valid dependency roots for migration
            if version_satisfies(package_manager_config.version.as_ref(), ">=2.9.0") {
                vec![
                    "deno.lock",
                    "package-lock.json",
                    "npm-shrinkwrap.json",
                    "pnpm-lock.yaml",
                    "yarn.lock",
                    "bun.lock",
                ]
            } else {
                vec!["deno.lock"]
            }
        }
        JavaScriptPackageManager::Npm => vec!["package-lock.json", "npm-shrinkwrap.json"],
        JavaScriptPackageManager::Nub => NUB_LOCK_NAMES.to_vec(),
        JavaScriptPackageManager::Pnpm => vec!["pnpm-lock.yaml"],
        JavaScriptPackageManager::Yarn => vec!["yarn.lock"],
    };

    let mut locator = RootLocator::default();
    let mut workspace_members = DirCache::default();
    let mut roots = vec![];

    let load_members =
        |dir: &VirtualPath| extract_workspace_members_and_catalogs(package_manager, dir);

    for starting_dir in starting_dirs {
        let mut output = LocateDependenciesRootOutput::default();

        // First attempt: find lock files
        if let Some(root) = locator.locate(starting_dir, &lock_names) {
            output.members = workspace_members.get_or_load(&root, load_members)?.clone();
            output.root = Some(root);
        }
        // Second attempt: find workspace-compatible manifest files
        else if let Some((root, members)) =
            locator.locate_with_check(starting_dir, &workspace_manifest_names, |dir| {
                Ok(workspace_members.get_or_load(dir, load_members)?.clone())
            })?
        {
            output.members = Some(members);
            output.root = Some(root);
        }
        // Last attempt: find a manifest file (project only)
        else if let Some(root) = locator.locate(starting_dir, &manifest_names) {
            // Caches its catalogs, if the second attempt didn't already
            workspace_members.get_or_load(&root, load_members)?;

            output.root = Some(root);
        }

        roots.push(output);
    }

    Ok(roots)
}

#[plugin_fn]
pub fn parse_lock(Json(input): Json<ParseLockInput>) -> FnResult<Json<ParseLockOutput>> {
    let mut output = ParseLockOutput::default();

    let result = match input.path.file_name().and_then(|name| name.to_str()) {
        Some("bun.lock") => parse_bun_lock(&input.path, &mut output),
        Some("bun.lockb") => parse_bun_lockb(&input.path, &mut output),
        Some("deno.lock") => parse_deno_lock(&input.path, &mut output),
        Some("package-lock.json" | "npm-shrinkwrap.json") => {
            parse_package_lock_json(&input.path, &mut output)
        }
        // `nub.lock` uses the pnpm lockfile format
        Some("nub.lock") | Some("pnpm-lock.yaml") => parse_pnpm_lock_yaml(&input.path, &mut output),
        Some("yarn.lock") => parse_yarn_lock(&input.path, &mut output),
        _ => Ok(()),
    };

    // ADR-0008.8
    if let Err(error) = result {
        return Err(anyhow!("Failed to parse <file>{}</file>: {error}", input.path).into());
    }

    Ok(Json(output))
}

// ADR-0008.5: Skip a dependency whose version can't be parsed
fn parse_manifest_version(name: &str, version: impl AsRef<str>) -> Option<ManifestDependency> {
    let version = version.as_ref();

    match UnresolvedVersionSpec::parse(version) {
        Ok(spec) => Some(ManifestDependency::Version(spec)),
        Err(error) => {
            debug!("Skipping the dependency {name} {version} in package.json: {error}");

            None
        }
    }
}

fn create_manifest_dependency(
    name: &str,
    version: &VersionProtocol,
    catalogs: &CatalogsMap,
) -> Option<ManifestDependency> {
    let dep = match version {
        VersionProtocol::Alias(_)
        | VersionProtocol::Exec(_)
        | VersionProtocol::Patch(_)
        | VersionProtocol::Unknown(_)
        | VersionProtocol::CustomProtocol(_, _) => {
            return None;
        }
        VersionProtocol::Catalog(key) => {
            let catalog = match key {
                Some(key) => catalogs.get(key),
                None => catalogs.get("__default__"),
            };

            if let Some(catalog) = catalog
                && let Some(version) = catalog.get(name)
            {
                return create_manifest_dependency(name, version, catalogs);
            }

            return None;
        }
        VersionProtocol::File(path)
        | VersionProtocol::Link(path)
        | VersionProtocol::Portal(path) => ManifestDependency::path(path.to_owned()),
        VersionProtocol::Git { url, .. } => ManifestDependency::url(url.to_owned()),
        VersionProtocol::GitHub {
            reference,
            owner,
            repo,
        } => ManifestDependency::url(format!(
            "https://github.com/{owner}/{repo}.git#{}",
            reference.as_deref().unwrap_or("master")
        )),
        VersionProtocol::Range(version_reqs) => {
            return parse_manifest_version(
                name,
                version_reqs
                    .iter()
                    .map(|req| req.to_string())
                    .collect::<Vec<_>>()
                    .join(" || "),
            );
        }
        VersionProtocol::Requirement(version_req) => {
            return parse_manifest_version(name, version_req.to_string());
        }
        VersionProtocol::Tag(tag) => {
            return parse_manifest_version(name, tag);
        }
        VersionProtocol::Url(url) => ManifestDependency::url(url.to_owned()),
        VersionProtocol::Version(version) => {
            return parse_manifest_version(name, version.to_string());
        }
        VersionProtocol::Workspace(ws) => match ws {
            WorkspaceProtocol::File(path) => ManifestDependency::path(path.to_owned()),
            WorkspaceProtocol::Version(version) => {
                return parse_manifest_version(name, version.to_string());
            }
            _ => {
                return None;
            }
        },
    };

    Some(dep)
}

#[plugin_fn]
pub fn parse_manifest(
    Json(input): Json<ParseManifestInput>,
) -> FnResult<Json<ParseManifestOutput>> {
    let manifest = PackageJson::load(input.path)?;
    let catalogs = load_catalogs(&input.root)?;
    let mut output = ParseManifestOutput::default();

    let extract_deps =
        |in_deps: &BTreeMap<String, VersionProtocol>,
         out_deps: &mut BTreeMap<String, ManifestDependency>| {
            for (name, version) in in_deps {
                if let Some(dep) = create_manifest_dependency(name, version, &catalogs) {
                    out_deps.insert(name.to_owned(), dep);
                }
            }
        };

    if let Some(deps) = &manifest.dependencies {
        extract_deps(deps, &mut output.dependencies);
    }

    if let Some(deps) = &manifest.dev_dependencies {
        extract_deps(deps, &mut output.dev_dependencies);
    }

    if let Some(deps) = &manifest.peer_dependencies {
        extract_deps(deps, &mut output.peer_dependencies);
    }

    if let Some(deps) = &manifest.optional_dependencies {
        extract_deps(deps, &mut output.build_dependencies);
    }

    // ADR-0008.5
    if let Some(version) = &manifest.version {
        match Version::parse(version.to_string()) {
            Ok(version) => output.version = Some(version),
            Err(error) => debug!("Skipping the version {version} in package.json: {error}"),
        };
    }

    output.publishable = manifest.version.is_some()
        && (manifest.main.is_some() || manifest.module.is_some() || manifest.exports.is_some())
        && manifest.workspaces.is_none();

    output.name = manifest.name.clone();

    Ok(Json(output))
}

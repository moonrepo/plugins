use crate::config::NodeDepmanToolConfig;
use crate::npm_registry::parse_registry_response;
use crate::package_manager::PackageManager;
use extism_pdk::*;
use lang_javascript_common::{
    NodeDistVersion, extract_dev_engine_package_manager_version, extract_engine_version,
    extract_package_manager_version, extract_volta_version, get_dev_engine_version_error,
    insert_dev_engine_version, remove_dev_engine,
};
use nodejs_package_json::PackageJson;
use proto_pdk::*;
use rustc_hash::FxHashMap;
use schematic::SchemaBuilder;
use starbase_utils::fs;
use tool_common::{enable_tracing, ensure_stable_latest, load_git_tags, load_tool_versions};

const BASH_SHIM_TEMPLATE: &str = include_str!("../templates/bash-shim.sh");
const CMD_SHIM_TEMPLATE: &str = include_str!("../templates/cmd-shim.cmd");

#[host_fn]
extern "ExtismHost" {
    fn exec_command(input: Json<ExecCommandInput>) -> Json<ExecCommandOutput>;
    fn get_env_var(key: &str) -> String;
    fn send_request(input: Json<SendRequestInput>) -> Json<SendRequestOutput>;
}

#[plugin_fn]
pub fn register_tool(Json(_): Json<RegisterToolInput>) -> FnResult<Json<RegisterToolOutput>> {
    enable_tracing();

    let manager = PackageManager::detect()?;

    Ok(Json(RegisterToolOutput {
        name: manager.get_bin_name(),
        type_of: PluginType::DependencyManager,
        lock_options: ToolLockOptions {
            // nub, yarn v6+, and pnpm v12+ are downloaded as an os/arch specific binary,
            // so lock records must be scoped to them. Everything else is a
            // platform agnostic tarball from the npm registry. Versions are not
            // known at registration time, so scope all non-npm records.
            ignore_os_arch: manager.is_npm(),
            ..Default::default()
        },
        minimum_proto_version: Some(Version::new(0, 64, 0)),
        plugin_version: Version::parse(env!("CARGO_PKG_VERSION")).ok(),
        requires: if manager.is_nub() {
            vec![]
        } else {
            vec!["node".into()]
        },
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn define_tool_config(_: ()) -> FnResult<Json<DefineToolConfigOutput>> {
    Ok(Json(DefineToolConfigOutput {
        schema: SchemaBuilder::build_root::<NodeDepmanToolConfig>(),
    }))
}

#[plugin_fn]
pub fn detect_version_files(_: ()) -> FnResult<Json<DetectVersionOutput>> {
    Ok(Json(DetectVersionOutput {
        files: vec!["package.json".into()],
        ignore: vec!["node_modules".into()],
    }))
}

#[plugin_fn]
pub fn parse_version_file(
    Json(input): Json<ParseVersionFileInput>,
) -> FnResult<Json<ParseVersionFileOutput>> {
    let content = fs::read_file(&input.path)?;
    let mut version = None;

    if input.file == "package.json"
        && let Ok(package_json) = json::from_str::<PackageJson>(&content)
    {
        let manager_name = PackageManager::detect()?.get_bin_name();
        let mut candidates = vec![];

        if let Some(constraint) =
            extract_dev_engine_package_manager_version(&package_json, &manager_name)
        {
            candidates.push(constraint);
        }

        if let Some(constraint) = extract_package_manager_version(&package_json, &manager_name) {
            candidates.push(constraint);
        }

        if let Some(constraint) = extract_volta_version(&package_json, &input.path, &manager_name)?
        {
            candidates.push(constraint);
        }

        if let Some(constraint) = extract_engine_version(&package_json, &manager_name) {
            candidates.push(constraint);
        }

        let mut error = None;

        for candidates in candidates {
            match UnresolvedVersionSpec::parse(candidates) {
                Ok(spec) => {
                    version = Some(spec);
                    break;
                }
                Err(err) => {
                    if error.is_none() {
                        error = Some(err);
                    }
                }
            };
        }

        if version.is_none()
            && let Some(error) = error
        {
            return Err(plugin_err!("{error}"));
        }
    }

    Ok(Json(ParseVersionFileOutput {
        version,
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn pin_version(Json(input): Json<PinVersionInput>) -> FnResult<Json<PinVersionOutput>> {
    let mut output = PinVersionOutput::default();
    let manager = PackageManager::detect()?;
    let file = input.dir.join("package.json");

    if file.exists() {
        let mut package_json: json::Value = starbase_utils::json::read_file(&file)?;

        if let Some(error) = get_dev_engine_version_error(&input.version) {
            output.error = Some(error);

            return Ok(Json(output));
        }

        insert_dev_engine_version(
            &mut package_json,
            "packageManager".into(),
            manager.get_bin_name(),
            input.version.to_string(),
        )?;

        starbase_utils::json::write_file_with_config(&file, &package_json, true)?;

        output.pinned = true;
        output.file = Some(file);
    } else {
        output.error = Some("No <file>package.json</file> exists in the target directory.".into());
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn unpin_version(Json(input): Json<UnpinVersionInput>) -> FnResult<Json<UnpinVersionOutput>> {
    let mut output = UnpinVersionOutput::default();
    let manager = PackageManager::detect()?;
    let file = input.dir.join("package.json");

    if file.exists() {
        let mut package_json: json::Value = starbase_utils::json::read_file(&file)?;

        if let Some(version) = remove_dev_engine(
            &mut package_json,
            "packageManager".into(),
            manager.get_bin_name(),
        )? {
            starbase_utils::json::write_file_with_config(&file, &package_json, true)?;

            output.unpinned = true;
            output.version = Some(UnresolvedVersionSpec::parse(&version)?);
            output.file = Some(file);
        }
    } else {
        output.error = Some("No <file>package.json</file> exists in the target directory.".into());
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn load_versions(Json(input): Json<LoadVersionsInput>) -> FnResult<Json<LoadVersionsOutput>> {
    let mut output = LoadVersionsOutput::default();
    let manager = PackageManager::detect()?;
    let registry_url = get_tool_config::<NodeDepmanToolConfig>()?.registry_url;
    let package_name = manager.get_package_name();
    let headers = manager.get_http_headers(&registry_url, &input.context.working_dir)?;

    let mut fetch_versions = |url: String, is_yarn: bool| -> Result<(), Error> {
        // Versions are keyed by version
        let response = load_tool_versions(LoadToolVersionsInput::Index {
            url,
            version_key: Some("versions.*~".into()),
            headers: headers.clone(),
            include_body: true,
        })?;

        for version in response.versions {
            output.versions.push(VersionSpec::parse(version)?);
        }

        // The body isn't returned for a source configured by the user
        let Some(body) = response.body else {
            return Ok(());
        };

        let res = parse_registry_response(body, is_yarn)?;

        // Dist tags always includes latest
        for (alias, version) in res.dist_tags {
            let version = UnresolvedVersionSpec::parse(&version)?;

            if alias == "latest" {
                output.latest = Some(version.clone());

                // The berry alias only exists in the `yarn` package,
                // but not `@yarnpkg/cli-dist`, so update it here
                if is_yarn && res.name == "@yarnpkg/cli-dist" {
                    output.aliases.insert("berry".into(), version.clone());
                }
            }

            output.aliases.entry(alias).or_insert(version);
        }

        Ok(())
    };

    // Yarn is managed by 3 different sources, so we need to request versions from all of them!
    if manager.is_yarn() {
        // v1
        fetch_versions(format!("{registry_url}/yarn/"), true)?;

        // v2-5
        fetch_versions(format!("{registry_url}/@yarnpkg/cli-dist/"), true)?;

        // v6+
        let tags = load_git_tags("https://github.com/yarnpkg/zpm")?
            .into_iter()
            .filter_map(|tag| tag.strip_prefix('v').map(|tag| tag.to_owned()))
            .collect::<Vec<_>>();

        for tag in tags {
            output.versions.push(VersionSpec::parse(tag)?);
        }
    } else {
        fetch_versions(format!("{registry_url}/{package_name}/"), false)?;
    }

    ensure_stable_latest(&mut output);

    Ok(Json(output))
}

#[plugin_fn]
pub fn resolve_version(
    Json(input): Json<ResolveVersionInput>,
) -> FnResult<Json<ResolveVersionOutput>> {
    let manager = PackageManager::detect()?;
    let mut output = ResolveVersionOutput::default();

    match manager {
        // When the alias "bundled" is provided, we should install the npm
        // version that comes bundled with the current Node.js version.
        PackageManager::Npm if input.initial.is_alias("bundled") => {
            debug!("Received the bundled alias, attempting to find a version");

            let response = NodeDistVersion::parse_index(fetch_json(
                "https://nodejs.org/download/release/index.json",
            )?);
            let mut found_version = false;

            // Infer from proto's environment variable
            if let Some(node_version) = get_host_env_var("PROTO_NODE_VERSION")? {
                for node_release in &response {
                    // Theirs starts with v, ours does not
                    if node_release.version.trim_start_matches('v') == node_version
                        && node_release.npm.is_some()
                    {
                        output.version = Some(VersionSpec::parse(
                            node_release
                                .npm
                                .as_ref()
                                .expect("npm version should have been checked above"),
                        )?);
                        found_version = true;
                        break;
                    }
                }
            }

            // Otherwise call the current `node` binary and infer from that
            if !found_version {
                let result = exec_captured("node", ["--version"])?;

                // A failed `node` has no version to infer from
                if result.exit_code == 0 {
                    let node_version = result.stdout.trim();

                    for node_release in &response {
                        // Both start with v
                        if node_release.version == node_version && node_release.npm.is_some() {
                            output.version = Some(VersionSpec::parse(
                                node_release
                                    .npm
                                    .as_ref()
                                    .expect("npm version should have been checked above"),
                            )?);
                            found_version = true;
                            break;
                        }
                    }
                }
            }

            if !found_version {
                debug!("Could not find a bundled npm version for Node.js, falling back to latest");

                output.candidate = Some(UnresolvedVersionSpec::Alias("latest".into()));
            }
        }

        PackageManager::Yarn1 | PackageManager::Yarn2to5 | PackageManager::Yarn6 => {
            if input.initial == UnresolvedVersionSpec::Canary {
                output.candidate = Some(UnresolvedVersionSpec::parse("^6.0.0-rc.0")?);
            } else if let UnresolvedVersionSpec::Alias(alias) = input.initial {
                if alias == "rust" || alias == "zpm" {
                    // Only pre-releases exist for v6, and requirements
                    // don't match them unless they contain a pre-release
                    output.candidate = Some(UnresolvedVersionSpec::parse("^6.0.0-rc.0")?);
                }
                // `latest` comes from `@yarnpkg/cli-dist` instead
                else if alias == "berry" {
                    output.candidate = Some(UnresolvedVersionSpec::parse("~4")?);
                } else if alias == "legacy" || alias == "classic" {
                    output.candidate = Some(UnresolvedVersionSpec::parse("~1")?);
                }
            }
        }

        _ => {}
    };

    Ok(Json(output))
}

fn get_archive_prefix(manager: &PackageManager, spec: &VersionSpec) -> String {
    if manager == &PackageManager::Yarn1
        && let Some(version) = spec.as_version()
    {
        // Prefix was "yarn-v" from v1.0.0 until v1.22.20
        // https://github.com/yarnpkg/yarn/releases/tag/v1.22.20
        if version.major == 1 && version.minor <= 22 && version.patch <= 19 {
            return format!("yarn-v{version}");
        }
    }

    "package".into()
}

#[plugin_fn]
pub fn download_prebuilt(
    Json(input): Json<DownloadPrebuiltInput>,
) -> FnResult<Json<DownloadPrebuiltOutput>> {
    let version = &input.context.version;
    let manager = PackageManager::detect_from_version(version)?;

    if version.is_canary() {
        return Err(plugin_err!(PluginError::UnsupportedCanary {
            tool: manager.get_bin_name()
        }));
    }

    let env = get_host_environment()?;

    // Yarn v6 is Rust based and is NOT installed from the npm registry!
    // https://v6.yarnpkg.com/getting-started
    if manager == PackageManager::Yarn6 {
        let mut targets = permutations![
            HostOS::Linux => [HostArch::X64, HostArch::Arm64, HostArch::X86],
            HostOS::MacOS => [HostArch::Arm64],
        ];

        // Windows builds start at 6.0.0-rc.23
        if version
            .as_version()
            .is_some_and(|inner| inner >= &Version::parse("6.0.0-rc.23").unwrap())
        {
            targets.insert(HostOS::Windows, vec![HostArch::X64]);
        }

        check_supported_os_and_arch("yarn", env, targets)?;

        let arch = match env.arch {
            HostArch::Arm64 => "aarch64",
            HostArch::X64 => "x86_64",
            HostArch::X86 => "i686",
            _ => unreachable!(),
        };

        let os = match env.os {
            HostOS::MacOS => "apple-darwin",
            HostOS::Windows => "pc-windows-msvc",
            // Yarn only publishes musl builds for Linux, and they also run on glibc hosts.
            _ => "unknown-linux-musl",
        };

        let filename = format!("yarn-{arch}-{os}.zip");

        return Ok(Json(DownloadPrebuiltOutput {
            archive_prefix: Some(filename.replace(".zip", "")),
            download_url: format!(
                "https://github.com/yarnpkg/zpm/releases/download/v{version}/{filename}"
            ),
            download_name: Some(filename),
            ..Default::default()
        }));
    }

    // Everything else is provided by the npm registry
    let mut package_name = manager.get_package_name_for_download(env)?;

    // Version 2.4.3 was published to the wrong package. It should
    // have been published to `@yarnpkg/cli-dist` but was published
    // to `yarn`. So... we need to manually fix it.
    // https://www.npmjs.com/package/yarn?activeTab=versions
    if manager == PackageManager::Yarn2to5
        && version
            .as_version()
            .is_some_and(|inner| inner.major == 2 && inner.minor == 4 && inner.patch == 3)
    {
        package_name = "yarn".into();
    }

    let package_without_scope = if let Some(index) = package_name.find('/') {
        &package_name[index + 1..]
    } else {
        &package_name
    };

    let config = get_tool_config::<NodeDepmanToolConfig>()?;
    let registry_url = config.registry_url;
    let dist_url = config.dist_url;
    let filename = format!("{package_without_scope}-{version}.tgz");

    Ok(Json(DownloadPrebuiltOutput {
        archive_prefix: Some(get_archive_prefix(&manager, version)),
        download_url: dist_url
            .replace("{registry}", &registry_url)
            .replace("{package}", &package_name)
            .replace("{package_without_scope}", package_without_scope)
            .replace("{version}", &version.to_string())
            .replace("{file}", &filename),
        http_headers: manager.get_http_headers(&registry_url, &input.context.working_dir)?,
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn locate_executables(
    Json(input): Json<LocateExecutablesInput>,
) -> FnResult<Json<LocateExecutablesOutput>> {
    let env = get_host_environment()?;
    let config = get_tool_config::<NodeDepmanToolConfig>()?;
    let manager = PackageManager::detect_from_version(&input.context.version)?;
    let rust_based = manager.is_rust_based();
    let mut secondary = FxHashMap::<String, ExecutableConfig>::default();
    let primary;

    if !rust_based && !input.install_dir.join("shims").exists() {
        create_internal_shims(env, &input.install_dir, &manager)?;
    }

    match &manager {
        PackageManager::Npm => {
            primary = ExecutableConfig::new_primary("shims/npm");
            secondary.insert("npx".into(), ExecutableConfig::new("shims/npx"));
            secondary.insert(
                "node-gyp".into(),
                ExecutableConfig::with_parent("node_modules/node-gyp/bin/node-gyp.js", "node"),
            );
        }
        PackageManager::Nub => {
            let exe_name = env.os.get_exe_name("bin/nub");

            // Nub binaries are not executable by default within the npm package,
            // so we need to make them executable on our end!
            // https://github.com/nubjs/nub/blob/main/npm/nub/postinstall.js#L22
            primary = ExecutableConfig::new_primary(&exe_name).update_perms(true);

            // The binary picks its mode from the argv[0] file name, or this
            // variable when ran through a shim (which proto's shims are)
            // https://github.com/nubjs/nub/blob/main/npm/nub/bin/launch.js
            for verb in ["nubx", "nubr"] {
                let mut config = ExecutableConfig::new(&exe_name).update_perms(true);
                config.shim_env_vars =
                    Some(FxHashMap::from_iter([("__NUB_ARGV0".into(), verb.into())]));

                secondary.insert(verb.into(), config);
            }
        }
        PackageManager::Pnpm => {
            primary = ExecutableConfig::new_primary("shims/pnpm");
            secondary.insert("pnpx".into(), ExecutableConfig::new("shims/pnpx"));
        }
        PackageManager::Pnpm11 => {
            primary = ExecutableConfig::new_primary("shims/pnpm");
            secondary.insert("pnpx".into(), ExecutableConfig::new("shims/pnpx"));
            secondary.insert("pn".into(), ExecutableConfig::new("shims/pn"));
            secondary.insert("pnx".into(), ExecutableConfig::new("shims/pnx"));
        }
        PackageManager::Pnpm12 => {
            let exe_name = env.os.get_exe_name("pnpm");

            primary = ExecutableConfig::new_primary(&exe_name);
            secondary.insert("pn".into(), ExecutableConfig::new(&exe_name));

            let pnpx_config = ExecutableConfig::new(exe_name)
                .no_bin(true)
                .shim_before_args(StringOrVec::String("dlx".into()));

            secondary.insert("pnpx".into(), pnpx_config.clone());
            secondary.insert("pnx".into(), pnpx_config);
        }
        PackageManager::Yarn1 | PackageManager::Yarn2to5 => {
            primary = ExecutableConfig::new_primary("shims/yarn");
            secondary.insert("yarnpkg".into(), ExecutableConfig::new("shims/yarn"));
        }
        PackageManager::Yarn6 => {
            let exe_name = env.os.get_exe_name("yarn-bin");

            // The archive's `yarn` is Yarn Switch, which runs the Yarn that
            // `packageManager` asks for, and Yarn 1 without one. moon puts this
            // directory on `PATH`, so remove it while proto manages the version.
            let switch_path = input.install_dir.join(env.os.get_exe_name("yarn"));

            if switch_path.exists() && input.install_dir.join(&exe_name).exists() {
                fs::remove_file(switch_path)?;
            }

            primary = ExecutableConfig::new_primary(exe_name);
        }
    };

    // These are the directories that contain the executable binaries,
    // NOT where the packages/node modules are stored. Some package managers
    // have separate folders for the 2 processes, and then create symlinks.
    let mut globals_lookup_dirs = manager.get_global_lookup_dirs(env)?;

    // If only shared dir, clear everything else
    if config.shared_globals_dir {
        globals_lookup_dirs.clear();
    }

    // Always add this so that it's available for `get_global_dirs`
    globals_lookup_dirs.push("$PROTO_HOME/tools/node/globals/bin".into());

    let mut exes = FxHashMap::from_iter([(manager.get_bin_name(), primary)]);
    exes.extend(secondary);

    // Update the permissions of each executable since they are custom shims
    exes.iter_mut().for_each(|(name, config)| {
        if rust_based {
            return;
        }

        // Only applies to shims, not real binaries!
        config.no_bin = true;

        // A JS file ran through node, not one of our shims
        if name == "node-gyp" {
            return;
        }

        config.update_perms = true;

        // Our internal shims are .cmd scripts on Windows
        if env.os.is_windows()
            && let Some(exe_path) = &mut config.exe_path
        {
            exe_path.set_extension("cmd");
        }
    });

    Ok(Json(LocateExecutablesOutput {
        exes,
        globals_lookup_dirs,
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn activate_environment(
    Json(input): Json<ActivateEnvironmentInput>,
) -> FnResult<Json<ActivateEnvironmentOutput>> {
    let mut output = ActivateEnvironmentOutput::default();
    let config = get_tool_config::<NodeDepmanToolConfig>()?;
    let manager = PackageManager::detect_from_version(&input.context.version)?;

    if manager.is_yarn() {
        // Every Yarn hands off to a committed `yarnPath`, which `yarn set version`
        // writes, so the configured version would never run
        output.env.insert("YARN_IGNORE_PATH".into(), "1".into());

        // Ahead of the globals directories, like `~/.yarn/bin`, which can hold
        // another Yarn. Yarn 6's directory only has `yarn-bin`. A real path,
        // as proto doesn't convert these paths (ADR-0010.3).
        if manager != PackageManager::Yarn6
            && let Some(dir) = input.context.tool_dir.join("shims").to_real_path()?
        {
            output.paths.push(dir.to_path_buf());
        }
    }

    if config.shared_globals_dir
        && let Some(globals_dir) = &input.globals_dir
        && let Some(globals_dir) = globals_dir.to_real_path()?
    {
        // Includes trailing /bin folder
        let globals_bin_dir = globals_dir.to_string();
        // Parent directory, doesn't include /bin folder
        let globals_root_dir = globals_dir
            .parent()
            .expect("globals directory should end in bin")
            .to_string();

        let env = get_host_environment()?;

        match manager {
            // Unix will create a /bin directory when installing into the root,
            // while Windows installs directly into the /bin directory.
            PackageManager::Npm => {
                output.env.insert(
                    "PREFIX".into(),
                    if env.os.is_windows() {
                        globals_bin_dir
                    } else {
                        globals_root_dir
                    },
                );
            }

            // Nub and pnpm have explicit support for the bin and root dirs.
            // Nub (which never reads PREFIX) and pnpm v10 and below only
            // read them from the npm-compat env family.
            PackageManager::Nub | PackageManager::Pnpm => {
                output
                    .env
                    .insert("npm_config_global_dir".into(), globals_root_dir);
                output
                    .env
                    .insert("npm_config_global_bin_dir".into(), globals_bin_dir);
            }

            // While v11+ only reads its own env family
            PackageManager::Pnpm11 | PackageManager::Pnpm12 => {
                output
                    .env
                    .insert("pnpm_config_global_dir".into(), globals_root_dir);
                output
                    .env
                    .insert("pnpm_config_global_bin_dir".into(), globals_bin_dir);
            }

            // Both Unix and Windows will create a /bin directory,
            // when installing into the root.
            PackageManager::Yarn1 | PackageManager::Yarn2to5 | PackageManager::Yarn6 => {
                output.env.insert("PREFIX".into(), globals_root_dir);
            }
        };
    }

    Ok(Json(output))
}

fn create_internal_shim(
    env: &HostEnvironment,
    tool_dir: &VirtualPath,
    shim_name: &str,
    bin_file: &str,
) -> AnyResult<()> {
    if env.os.is_windows() {
        // ADR-0010.2 exception: the shim's content is text for `cmd.exe`, not a path in WASM
        fs::write_file(
            tool_dir.join("shims").join(format!("{shim_name}.cmd")),
            CMD_SHIM_TEMPLATE.replace("{bin_path}", &format!("..\\bin\\{bin_file}")),
        )?;
    } else {
        fs::write_file(
            tool_dir.join("shims").join(shim_name),
            BASH_SHIM_TEMPLATE.replace("{bin_path}", &format!("../bin/{bin_file}")),
        )?;
    }

    Ok(())
}

fn create_internal_shims(
    env: &HostEnvironment,
    tool_dir: &VirtualPath,
    package_manager: &PackageManager,
) -> AnyResult<()> {
    match package_manager {
        PackageManager::Npm => {
            create_internal_shim(env, tool_dir, "npm", "npm-cli.js")?;
            create_internal_shim(env, tool_dir, "npx", "npx-cli.js")?;
        }
        PackageManager::Pnpm | PackageManager::Pnpm11 => {
            create_internal_shim(env, tool_dir, "pnpm", "pnpm.cjs")?;
            create_internal_shim(env, tool_dir, "pnpx", "pnpx.cjs")?;

            if package_manager == &PackageManager::Pnpm11 {
                create_internal_shim(env, tool_dir, "pn", "pnpm.cjs")?;
                create_internal_shim(env, tool_dir, "pnx", "pnpx.cjs")?;
            }
        }
        PackageManager::Yarn1 | PackageManager::Yarn2to5 => {
            create_internal_shim(env, tool_dir, "yarn", "yarn.js")?;
        }
        // nub, yarn v6+, and pnpm v12+ are a native binary and require no shims
        PackageManager::Nub | PackageManager::Pnpm12 | PackageManager::Yarn6 => {}
    };

    Ok(())
}

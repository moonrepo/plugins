use crate::config::NodeToolConfig;
use extism_pdk::*;
use lang_javascript_common::{
    NodeDistLTS, NodeDistVersion, extract_dev_engine_runtime_version, extract_engine_version,
    extract_volta_version, get_dev_engine_version_error, insert_dev_engine_version,
    remove_dev_engine,
};
use nodejs_package_json::PackageJson;
use proto_pdk::*;
use schematic::SchemaBuilder;
use starbase_utils::fs;
use std::collections::HashMap;
use tool_common::{enable_tracing, load_tool_versions};

#[host_fn]
extern "ExtismHost" {
    fn exec_command(input: Json<ExecCommandInput>) -> Json<ExecCommandOutput>;
    fn host_log(input: Json<HostLogInput>);
    fn send_request(input: Json<SendRequestInput>) -> Json<SendRequestOutput>;
}

static NAME: &str = "Node.js";

#[plugin_fn]
pub fn register_tool(Json(_): Json<RegisterToolInput>) -> FnResult<Json<RegisterToolOutput>> {
    enable_tracing();

    Ok(Json(RegisterToolOutput {
        name: NAME.into(),
        type_of: PluginType::Language,
        minimum_proto_version: Some(Version::new(0, 64, 0)),
        plugin_version: Version::parse(env!("CARGO_PKG_VERSION")).ok(),
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn define_tool_config(_: ()) -> FnResult<Json<DefineToolConfigOutput>> {
    Ok(Json(DefineToolConfigOutput {
        schema: SchemaBuilder::build_root::<NodeToolConfig>(),
    }))
}

#[plugin_fn]
pub fn detect_version_files(_: ()) -> FnResult<Json<DetectVersionOutput>> {
    Ok(Json(DetectVersionOutput {
        files: vec![
            ".nvmrc".into(),
            ".node-version".into(),
            "package.json".into(),
        ],
        ignore: vec!["node_modules".into()],
    }))
}

#[plugin_fn]
pub fn parse_version_file(
    Json(input): Json<ParseVersionFileInput>,
) -> FnResult<Json<ParseVersionFileOutput>> {
    let content = fs::read_file(&input.path)?;
    let mut version = None;

    if input.file == "package.json" {
        let package_json = json::from_str::<PackageJson>(&content)
            // ADR-0008.8
            .inspect_err(|error| debug!("Skipping {}, as it isn't valid JSON: {error}", input.path))
            .ok();

        if let Some(package_json) = package_json {
            let mut candidates = vec![];

            if let Some(constraint) = extract_dev_engine_runtime_version(&package_json, "node") {
                candidates.push(constraint);
            }

            if let Some(constraint) = extract_volta_version(&package_json, &input.path, "node")? {
                candidates.push(constraint);
            }

            if let Some(constraint) = extract_engine_version(&package_json, "node") {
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
    } else if let Some(constraint) = extract_version_from_text(&content) {
        // nvm's and fnm's latest LTS, which proto can't parse as an alias
        let constraint = match constraint {
            "lts/*" | "lts-*" => "lts",
            other => other,
        };

        version = Some(UnresolvedVersionSpec::parse(constraint)?);
    }

    Ok(Json(ParseVersionFileOutput {
        version,
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn pin_version(Json(input): Json<PinVersionInput>) -> FnResult<Json<PinVersionOutput>> {
    let mut output = PinVersionOutput::default();
    let file = input.dir.join("package.json");

    if file.exists() {
        let mut package_json: json::Value = starbase_utils::json::read_file(&file)?;

        if let Some(error) = get_dev_engine_version_error(&input.version) {
            output.error = Some(error);

            return Ok(Json(output));
        }

        insert_dev_engine_version(
            &mut package_json,
            "runtime".into(),
            "node".into(),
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
    let file = input.dir.join("package.json");

    if file.exists() {
        let mut package_json: json::Value = starbase_utils::json::read_file(&file)?;

        if let Some(version) =
            remove_dev_engine(&mut package_json, "runtime".into(), "node".into())?
        {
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
pub fn load_versions(Json(_): Json<LoadVersionsInput>) -> FnResult<Json<LoadVersionsOutput>> {
    let config = get_tool_config::<NodeToolConfig>()?;
    let response = load_tool_versions(LoadToolVersionsInput::Index {
        url: config.index_url.replace("{channel}", "release"),
        version_key: Some("*.version".into()),
        headers: Default::default(),
        include_body: true,
    })?;
    let mut output = LoadVersionsOutput::from(response.versions)?;

    // The body isn't returned for a source configured by the user
    let items = match response.body {
        Some(body) => NodeDistVersion::parse_index(json::from_str(&body)?),
        None => vec![],
    };

    for item in items {
        if let NodeDistLTS::Name(alias) = &item.lts {
            let alias = alias.to_lowercase();
            let version = UnresolvedVersionSpec::parse(item.version.trim_start_matches('v'))?;

            // The first encounter of an lts is the latest stable
            if !output.aliases.contains_key("stable") {
                output.aliases.insert("stable".into(), version.clone());
            }

            // The first encounter of an lts is the latest version for that alias
            output.aliases.entry(alias).or_insert(version);
        }
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn resolve_version(
    Json(input): Json<ResolveVersionInput>,
) -> FnResult<Json<ResolveVersionOutput>> {
    let mut output = ResolveVersionOutput::default();

    if let UnresolvedVersionSpec::Alias(alias) = input.initial {
        let candidate = if alias == "node" {
            "latest"
        } else if alias == "lts" || alias == "lts-latest" || alias == "lts-*" || alias == "lts/*" {
            "stable"
        } else if alias.starts_with("lts-") || alias.starts_with("lts/") {
            &alias[4..]
        } else {
            return Ok(Json(output));
        };

        output.candidate = UnresolvedVersionSpec::parse(candidate).ok();
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn build_instructions(
    Json(input): Json<BuildInstructionsInput>,
) -> FnResult<Json<BuildInstructionsOutput>> {
    let env = get_host_environment()?;

    check_supported_os_and_arch(
        NAME,
        env,
        permutations! [
            HostOS::Linux => [HostArch::X64, HostArch::Arm64, HostArch::Arm, HostArch::Powerpc64, HostArch::S390x],
            HostOS::MacOS => [HostArch::X64, HostArch::Arm64],
            HostOS::Windows => [HostArch::X64, HostArch::X86, HostArch::Arm64],
        ],
    )?;

    let version = input.context.version;

    let mut output = BuildInstructionsOutput {
        help_url: Some("https://github.com/nodejs/node/blob/main/BUILDING.md".into()),
        source: Some(SourceLocation::Archive(ArchiveSource {
            url: format!("https://github.com/nodejs/node/archive/refs/tags/v{version}.tar.gz"),
            prefix: Some(format!("node-{version}")),
        })),
        // The distribution's default compiler is used (or `CXX` when set),
        // which `configure` checks against the version's requirements. On
        // macOS, this is the Xcode toolchain.
        system_dependencies: vec![
            SystemDependency::for_pm(HostPackageManager::Apt, ["python3", "g++", "make"]),
            SystemDependency::for_pm(HostPackageManager::Dnf, ["python3", "gcc-c++", "make"]),
            SystemDependency::for_pm(HostPackageManager::Yum, ["python3", "gcc-c++", "make"]),
            SystemDependency::for_pm(HostPackageManager::Pacman, ["python", "gcc", "make"]),
        ],
        requirements: vec![
            BuildRequirement::XcodeCommandLineTools,
            BuildRequirement::CommandExistsOnPath("python3".into()),
            BuildRequirement::CommandExistsOnPath("make".into()),
        ],
        ..Default::default()
    };

    if env.os.is_windows() {
        output.requirements.push(BuildRequirement::ManualIntercept(
            "https://github.com/nodejs/node/blob/main/BUILDING.md#windows-prerequisites".into(),
        ));
        output.instructions.extend(vec![
            // ADR-0010.2 exception: a Windows command that the host runs, not a path in WASM
            BuildInstruction::RunCommand(Box::new(CommandInstruction::new(
                ".\\vcbuild",
                ["full-icu"],
            ))),
            BuildInstruction::MoveFile("out/Release/node.exe".into(), "node.exe".into()),
            BuildInstruction::RemoveAllExcept(vec!["node.exe".into()]),
        ]);
    } else {
        output.instructions.extend(vec![
            BuildInstruction::RunCommand(Box::new(CommandInstruction::new(
                "./configure",
                ["--with-intl", "full-icu"],
            ))),
            BuildInstruction::RunCommand(Box::new(CommandInstruction::new("make", ["-j4"]))),
            // Stage the same layout as the pre-built archives (with npm and corepack),
            // as the source has its own `lib` directory
            BuildInstruction::RunCommand(Box::new(CommandInstruction::new(
                "make",
                ["install", "DESTDIR=out/install", "PREFIX=/"],
            ))),
            BuildInstruction::RemoveAllExcept(vec!["out".into()]),
            BuildInstruction::MoveFile("out/install/bin".into(), "bin".into()),
            BuildInstruction::MoveFile("out/install/include".into(), "include".into()),
            BuildInstruction::MoveFile("out/install/lib".into(), "lib".into()),
            BuildInstruction::RemoveDir("out".into()),
        ]);
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn download_prebuilt(
    Json(input): Json<DownloadPrebuiltInput>,
) -> FnResult<Json<DownloadPrebuiltOutput>> {
    let env = get_host_environment()?;

    check_supported_os_and_arch(
        NAME,
        env,
        permutations! [
            HostOS::Linux => [
                HostArch::X64, HostArch::Arm64, HostArch::Arm, HostArch::Powerpc64, HostArch::S390x,
                HostArch::Riscv64, HostArch::LongArm64
            ],
            HostOS::MacOS => [HostArch::X64, HostArch::Arm64],
            HostOS::Windows => [HostArch::X64, HostArch::X86, HostArch::Arm64],
        ],
    )?;

    let config = get_tool_config::<NodeToolConfig>()?;
    let mut version = input.context.version;
    let mut channel = "release";

    // Only built by https://github.com/nodejs/unofficial-builds
    let mut unofficial = matches!(env.arch, HostArch::Riscv64 | HostArch::LongArm64);

    let mut arch: String = match env.arch {
        HostArch::Arm => "armv7l".into(),
        HostArch::Arm64 => "arm64".into(),
        HostArch::LongArm64 => "loong64".into(),
        HostArch::Powerpc64 => {
            if env.os.is_linux() {
                "ppc64le".into()
            } else {
                "ppc64".into()
            }
        }
        HostArch::Riscv64 => "riscv64".into(),
        HostArch::S390x => "s390x".into(),
        HostArch::X64 => "x64".into(),
        HostArch::X86 => "x86".into(),
        _ => unreachable!(),
    };

    // Arm64 builds start at v16 for macOS and v20 for Windows, but both
    // can run x64 builds through Rosetta or emulation. Linux can't!
    if env.arch == HostArch::Arm64
        && let Some(version) = version.as_version()
        && ((env.os.is_mac() && version.major < 16) || (env.os.is_windows() && version.major < 20))
    {
        arch = "x64".into();
    }

    // ARMv7 builds don't run on ARMv6 (like the Raspberry Pi Zero and 1), which
    // Node.js built until v11, and unofficial builds until v22. Foreign platforms
    // have no details, so use the ARMv7 build.
    let armv6 = env.arch == HostArch::Arm
        && env
            .details
            .as_ref()
            .and_then(|details| details.arm_version)
            .is_some_and(|arm_version| arm_version < 7);

    if armv6 && let Some(version) = version.as_version() {
        if version.major >= 23 {
            return Err(plugin_err!(
                "No pre-built Node.js archive is available for ARMv6 from v23, use v22 or earlier."
            ));
        }

        arch = "armv6l".into();
        unofficial = version.major >= 12;
    }

    if env.os.is_linux() && env.libc == HostLibc::Musl {
        if !matches!(env.arch, HostArch::X64 | HostArch::Arm64) {
            return Err(plugin_err!(
                "No pre-built Node.js archive is available for musl Linux on {}.",
                env.arch
            ));
        }

        arch.push_str("-musl");
        unofficial = true;
    }

    // When canary, extract the latest version from the index
    if version.is_canary() {
        let response = NodeDistVersion::parse_index(fetch_json(
            config.index_url.replace("{channel}", "nightly"),
        )?);
        let file_to_match = match env.os {
            HostOS::Linux => format!("linux-{arch}"),
            HostOS::MacOS => format!("osx-{arch}-tar"),
            HostOS::Windows => format!("win-{arch}-zip"),
            _ => unreachable!(),
        };

        let entry = response
            .iter()
            .find(|row| row.files.iter().any(|file| file == &file_to_match))
            .or(response.first())
            .ok_or_else(|| plugin_err!("No Node.js nightly versions were found in the index."))?;

        channel = "nightly";
        version = VersionSpec::parse(&entry.version)?;

        // Found in the official index, so it doesn't exist on the unofficial host
        unofficial = false;
    }

    let host = if unofficial {
        config.dist_url_unofficial
    } else {
        config.dist_url
    };

    let prefix = match env.os {
        HostOS::Linux => format!("node-v{version}-linux-{arch}"),
        HostOS::MacOS => format!("node-v{version}-darwin-{arch}"),
        HostOS::Windows => format!("node-v{version}-win-{arch}"),
        _ => unreachable!(),
    };

    let filename = if env.os.is_windows() {
        format!("{prefix}.zip")
    } else {
        format!("{prefix}.tar.xz")
    };

    Ok(Json(DownloadPrebuiltOutput {
        archive_prefix: Some(prefix),
        download_url: host
            .replace("{version}", &version.to_string())
            .replace("{file}", &filename)
            .replace("{channel}", channel),
        download_name: Some(filename),
        checksum_url: Some(
            host.replace("{version}", &version.to_string())
                .replace("{file}", "SHASUMS256.txt")
                .replace("{channel}", channel),
        ),
        variant: (arch == "armv6l").then(|| arch.clone()),
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn locate_executables(
    Json(_): Json<LocateExecutablesInput>,
) -> FnResult<Json<LocateExecutablesOutput>> {
    let env = get_host_environment()?;

    Ok(Json(LocateExecutablesOutput {
        exes: HashMap::from_iter([(
            "node".into(),
            ExecutableConfig::new_primary(if env.os.is_windows() {
                "node.exe"
            } else {
                "bin/node"
            }),
        )]),
        exes_dirs: vec![if env.os.is_windows() {
            ".".into()
        } else {
            "bin".into()
        }],
        globals_lookup_dirs: vec!["$PROTO_HOME/tools/node/globals/bin".into()],
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn post_install(Json(input): Json<InstallHook>) -> FnResult<()> {
    let config = get_tool_config::<NodeToolConfig>()?;

    if !config.bundled_npm
        || input
            .passthrough_args
            .iter()
            .any(|arg| arg == "--no-bundled-npm")
    {
        return Ok(());
    }

    debug!("Installing npm that comes bundled with Node.js");

    let mut args = vec!["install", "npm", "bundled"];

    if input.forced {
        args.push("--force");
    }

    if input.quiet {
        args.push("--quiet");
    }

    let passthrough_args = input
        .passthrough_args
        .iter()
        .filter_map(|arg| {
            if arg.as_str() == "--no-bundled-npm" {
                None
            } else {
                Some(arg.as_str())
            }
        })
        .collect::<Vec<_>>();

    if !passthrough_args.is_empty() {
        args.push("--");
        args.extend(passthrough_args);
    }

    // The `bundled` alias resolves against this variable, and otherwise
    // the `node` that's detected in the working directory
    let mut command = ExecCommandInput::inherit("proto", args);

    command.env.insert(
        "PROTO_NODE_VERSION".into(),
        input.context.version.to_string(),
    );

    let result = exec(command)?;

    // Node.js still works without it, so don't fail the install
    if result.exit_code != 0 {
        host_log!(
            warn,
            "Failed to install the npm that comes bundled with Node.js, as <shell>proto install npm bundled</shell> returned a {} exit code.",
            result.exit_code
        );
    }

    Ok(())
}

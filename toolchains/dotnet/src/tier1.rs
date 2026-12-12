use crate::config::DotnetToolchainConfig;
use crate::docker::get_sdk_image_tag;
use crate::tier2_env::configured_version;
use extism_pdk::*;
use moon_config::LanguageType;
use moon_pdk_api::*;
use schematic::SchemaBuilder;
use starbase_utils::fs;
use toolchain_common::enable_tracing;

#[plugin_fn]
pub fn register_toolchain(
    Json(_): Json<RegisterToolchainInput>,
) -> FnResult<Json<RegisterToolchainOutput>> {
    enable_tracing();

    Ok(Json(RegisterToolchainOutput {
        name: ".NET".into(),
        description: Some(
            "Provides .NET SDK project-graph extraction, dependency install (dotnet restore), and Docker support for SDK-style C#/F#/VB projects.".into(),
        ),
        plugin_version: env!("CARGO_PKG_VERSION").into(),
        language: Some(LanguageType::DotNet),
        exe_names: vec!["dotnet".into()],
        config_file_globs: vec![
            "*.{csproj,fsproj,vbproj}".into(),
            // Traversal projects (`dirs.proj`, `Build.proj`) mark a directory as
            // .NET without being buildable projects themselves.
            "*.proj".into(),
            "*.{sln,slnx}".into(),
            "global.json".into(),
            "Directory.Build.props".into(),
            "Directory.Build.targets".into(),
            "Directory.Build.rsp".into(),
            "Directory.Packages.props".into(),
            // NuGet accepts any casing; cover the ones seen in the wild so
            // case-sensitive filesystems still match.
            "{nuget,NuGet}.{config,Config}".into(),
            // `packages.<project>.lock.json` via NuGetLockFilePath; the
            // default name lives in lock_file_names (exact match only there).
            "packages.*.lock.json".into(),
        ],
        // Project files (*.csproj) have variable names, which moon's
        // literal-name manifest matching cannot express; their detection is
        // covered by config_file_globs instead. Directory.Packages.props is
        // the one fixed-name .NET manifest: registering it makes CPM version
        // bumps re-trigger dependency installs via parse_manifest.
        manifest_file_names: vec!["Directory.Packages.props".into()],
        lock_file_names: vec!["packages.lock.json".into()],
        // NuGet uses a global package cache, not an in-repo vendor dir.
        vendor_dir_name: None,
        inject_task_inputs: true,
    }))
}

#[plugin_fn]
pub fn define_toolchain_config() -> FnResult<Json<DefineToolchainConfigOutput>> {
    Ok(Json(DefineToolchainConfigOutput {
        schema: SchemaBuilder::build_root::<DotnetToolchainConfig>(),
    }))
}

#[plugin_fn]
pub fn initialize_toolchain(
    Json(_): Json<InitializeToolchainInput>,
) -> FnResult<Json<InitializeToolchainOutput>> {
    // There is nothing to prompt for: every setting has a working default, and
    // the SDK version is read from `global.json` rather than configured here.
    Ok(Json(InitializeToolchainOutput::default()))
}

#[plugin_fn]
pub fn define_docker_metadata(
    Json(input): Json<DefineDockerMetadataInput>,
) -> FnResult<Json<DefineDockerMetadataOutput>> {
    let version = configured_version(&input.toolchain_config);
    let global_json = fs::read_file(input.context.workspace_root.join("global.json")).ok();

    Ok(Json(DefineDockerMetadataOutput {
        default_image: Some(format!(
            "mcr.microsoft.com/dotnet/sdk:{}",
            get_sdk_image_tag(version.as_ref(), global_json.as_deref())
        )),
        scaffold_globs: vec![
            "**/*.{csproj,fsproj,vbproj}".into(),
            "**/*.proj".into(),
            "**/*.{sln,slnx}".into(),
            "**/*.props".into(),
            "**/*.targets".into(),
            "**/Directory.Build.rsp".into(),
            "**/{nuget,NuGet}.{config,Config}".into(),
            "**/packages.lock.json".into(),
            "**/packages.*.lock.json".into(),
            "**/global.json".into(),
            // `setup_environment` restores local tools from these, which
            // `moon docker setup` runs before sources are copied.
            "**/.config/dotnet-tools.json".into(),
            "**/dotnet-tools.json".into(),
            // bin/obj contain generated *.props (obj/*.nuget.g.props) and
            // must never end up in the restore layer.
            "!**/bin/**".into(),
            "!**/obj/**".into(),
        ],
    }))
}

// No `prune_docker`. NuGet packages live in a global cache outside the
// repository, so there's no vendor directory to delete. `moon docker prune` runs
// after the build task, and deleting `bin` and `obj` there removed the build
// output and restore assets the start stage needs.

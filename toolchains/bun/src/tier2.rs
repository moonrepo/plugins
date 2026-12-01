// Note: The dependencies root is located by the JavaScript toolchain!

use crate::config::BunToolchainConfig;
use extism_pdk::*;
use lang_javascript_common::{SharedJavaScriptConfig, version_satisfies};
use moon_pdk::{
    get_host_environment, load_project_toolchain_config, load_toolchain_config,
    parse_toolchain_config, parse_toolchain_config_schema,
};
use moon_pdk_api::*;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        inherits_root_from: Some(Id::raw("javascript")),
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn extend_task_command(
    Json(input): Json<ExtendTaskCommandInput>,
) -> FnResult<Json<ExtendTaskCommandOutput>> {
    let mut output = ExtendTaskCommandOutput::default();
    let config = parse_toolchain_config::<BunToolchainConfig>(input.toolchain_config)?;

    if input.command == "bun" && !config.execute_args.is_empty() {
        output.args = Some(Extend::Prepend(config.execute_args));
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn install_dependencies(
    Json(input): Json<InstallDependenciesInput>,
) -> FnResult<Json<InstallDependenciesOutput>> {
    let js_config: SharedJavaScriptConfig = match &input.project {
        Some(project) => load_project_toolchain_config(&project.id, "javascript")?,
        None => load_toolchain_config("javascript")?,
    };
    let mut output = InstallDependenciesOutput::default();

    if !js_config.is_package_manager("bun") {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config_schema::<BunToolchainConfig>(input.toolchain_config)?;
    let version = config.version.as_ref();
    let env = get_host_environment()?;

    // Unlike other package managers, bun does not enable frozen
    // lockfiles in CI automatically. `bun ci` (an alias for
    // `bun install --frozen-lockfile`) was introduced in v1.2.20,
    // while `--production` implies frozen already.
    let use_ci = env.ci
        && !input.production
        && input.root.join("bun.lock").exists()
        && version_satisfies(version, ">=1.2.20");

    let mut command = if use_ci {
        ExecCommandInput::new("bun", ["ci"])
    } else {
        ExecCommandInput::new("bun", ["install"])
    };

    if input.production {
        command.args.push("--production".into());
    }

    for package_name in input.packages {
        command.args.push("--filter".into());

        // Dependency relation patterns were introduced in v1.4,
        // and are required to also install workspace dependencies
        // https://bun.com/docs/pm/filter
        command.args.push(if version_satisfies(version, ">=1.4.0") {
            format!("{package_name}...")
        } else {
            package_name
        });
    }

    command.args.extend(config.install_args);
    command.cwd = Some(input.root.clone());

    output.install_command = Some(command.into());

    // `bun dedupe` was introduced in v1.4
    if js_config.dedupe_on_lockfile_change && version_satisfies(version, ">=1.4.0") {
        output.dedupe_command = Some(
            ExecCommandInput::new("bun", ["dedupe"])
                .cwd(input.root)
                .into(),
        );
    }

    Ok(Json(output))
}

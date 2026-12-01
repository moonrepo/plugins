// Note: The dependencies root is located by the Python toolchain!

use crate::config::PipToolchainConfig;
use extism_pdk::*;
use lang_python_common::{SharedPythonConfig, append_pip_install_sources, should_create_venv};
use moon_pdk::{
    load_project_toolchain_config, load_toolchain_config, parse_toolchain_config_schema,
};
use moon_pdk_api::*;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        // Requires python to run pip
        requires: vec![ToolchainRequirement {
            id: Id::raw("unstable_python"),
            install_dependencies: Some(RequirementPhase::Before),
            setup_toolchain: Some(RequirementPhase::Before),
            setup_environment: Some(RequirementPhase::Before),
        }],
        inherits_root_from: Some(Id::raw("unstable_python")),
    }))
}

fn load_python_config(project: Option<&ProjectFragment>) -> AnyResult<SharedPythonConfig> {
    Ok(match project {
        Some(project) => load_project_toolchain_config(&project.id, "python")?,
        None => load_toolchain_config("python")?,
    })
}

#[plugin_fn]
pub fn install_dependencies(
    Json(input): Json<InstallDependenciesInput>,
) -> FnResult<Json<InstallDependenciesOutput>> {
    let python_config = load_python_config(input.project.as_ref())?;
    let mut output = InstallDependenciesOutput::default();

    // `uv-pip` is installed by the uv toolchain
    if !python_config.is_package_manager("pip") {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config_schema::<PipToolchainConfig>(input.toolchain_config)?;
    let mut command = ExecCommandInput::new("python", ["-m", "pip", "install"]);

    if !append_pip_install_sources(
        &input.root,
        false,
        input.production,
        &input.root.join(&python_config.venv_name),
        &mut command.args,
    )? {
        return Ok(Json(output));
    }

    command.args.extend(config.install_args);
    command.cwd = Some(input.root);

    output.install_command = Some(command.into());

    Ok(Json(output))
}

#[plugin_fn]
pub fn setup_environment(
    Json(input): Json<SetupEnvironmentInput>,
) -> FnResult<Json<SetupEnvironmentOutput>> {
    let python_config = load_python_config(input.project.as_ref())?;
    let mut output = SetupEnvironmentOutput::default();

    // `uv-pip` creates the venv with the uv toolchain
    if !python_config.is_package_manager("pip") {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config_schema::<PipToolchainConfig>(input.toolchain_config)?;
    let mut command = ExecCommandInput::new("python", ["-m", "venv", &python_config.venv_name]);

    command.args.extend(config.venv_args);

    if should_create_venv(
        &input.root.join(&python_config.venv_name),
        python_config.version.as_ref(),
        &command.args,
    )? {
        command.cwd = Some(input.root);
        output.commands.push(command.into());
    }

    Ok(Json(output))
}

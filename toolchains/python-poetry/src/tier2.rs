// Note: The dependencies root is located by the Python toolchain!

use crate::config::PoetryToolchainConfig;
use extism_pdk::*;
use lang_python_common::{SharedPythonConfig, should_create_venv};
use moon_pdk::{
    load_project_toolchain_config, load_toolchain_config, parse_toolchain_config_schema,
};
use moon_pdk_api::*;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        // Requires python to run poetry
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

/// Poetry 1.x has no `sync` command. Without a version, assume Poetry 2.
fn is_poetry_v1(version: Option<&UnresolvedVersionSpec>) -> bool {
    match version {
        Some(UnresolvedVersionSpec::Version(version)) => version.major == 1,
        Some(UnresolvedVersionSpec::Requirement(req)) => {
            // ADR-0005.1
            req.major == Some(1) && !req.matches(&Version::parse("2.0.0").unwrap())
        }
        _ => false,
    }
}

#[plugin_fn]
pub fn install_dependencies(
    Json(input): Json<InstallDependenciesInput>,
) -> FnResult<Json<InstallDependenciesOutput>> {
    let python_config = load_python_config(input.project.as_ref())?;
    let mut output = InstallDependenciesOutput::default();

    if !python_config.is_package_manager("poetry") {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config_schema::<PoetryToolchainConfig>(input.toolchain_config)?;

    // Unlike `install`, `sync` removes the packages it excludes
    let mut command = if input.production {
        if is_poetry_v1(config.version.as_ref()) {
            ExecCommandInput::new("poetry", ["install", "--sync", "--only", "main"])
        } else {
            ExecCommandInput::new("poetry", ["sync", "--only", "main"])
        }
    } else {
        ExecCommandInput::new("poetry", ["install"])
    };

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

    if !python_config.is_package_manager("poetry") {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config_schema::<PoetryToolchainConfig>(input.toolchain_config)?;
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

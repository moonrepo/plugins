// Note: The dependencies root is located by the Python toolchain!

use crate::config::UvToolchainConfig;
use extism_pdk::*;
use lang_python_common::{
    PyProject, SharedPythonConfig, append_pip_install_sources, has_arg, should_create_venv,
};
use moon_pdk::{
    get_host_env_var, get_host_environment, load_project_toolchain_config, load_toolchain_config,
    parse_toolchain_config_schema,
};
use moon_pdk_api::*;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        // Aligns with other package managers
        requires: vec![ToolchainRequirement {
            id: Id::raw("unstable_python"),
            install_dependencies: Some(RequirementPhase::Before),
            setup_toolchain: Some(RequirementPhase::Before),
            setup_environment: Some(RequirementPhase::Before),
        }],
        inherits_root_from: Some(Id::raw("unstable_python")),
    }))
}

// The settings of the pip toolchain that `uv pip` installs with (D1)
config_struct!(
    #[derive(Default)]
    struct SharedPipConfig {
        pub install_args: Vec<String>,
    }
);

fn load_config<T: serde::de::DeserializeOwned>(
    project: Option<&ProjectFragment>,
    id: &str,
) -> AnyResult<T> {
    Ok(match project {
        Some(project) => load_project_toolchain_config(&project.id, id)?,
        None => load_toolchain_config(id)?,
    })
}

/// Whether uv is configured as the package manager, as `uv` itself, or `uv-pip`.
fn is_uv(python_config: &SharedPythonConfig) -> bool {
    python_config.is_package_manager("uv") || python_config.is_package_manager("uv-pip")
}

/// Whether uv already checks or skips the lockfile, as it rejects `--locked`
/// twice, or with `--frozen`, including from `UV_LOCKED` and `UV_FROZEN`.
fn has_uv_lock_mode(args: &[String]) -> AnyResult<bool> {
    if has_arg(args, "--locked") || has_arg(args, "--frozen") {
        return Ok(true);
    }

    // ADR-0004
    for name in ["UV_LOCKED", "UV_FROZEN"] {
        if get_host_env_var(name)?.is_some_and(|value| !value.is_empty()) {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Append the args that keep uv on moon's Python, after the configured ones.
/// uv rejects some flags when they're repeated, or combined with others.
fn append_uv_fallback_args(version: Option<&UnresolvedVersionSpec>, args: &mut Vec<String>) {
    let mut fallback_args = vec![];

    // The user opted into uv's own Python
    let uses_uv_python = has_arg(args, "--managed-python") || has_arg(args, "--python-preference");

    if version.is_some() && !uses_uv_python {
        for arg in ["--no-managed-python", "--no-python-downloads"] {
            if !has_arg(args, arg) {
                fallback_args.push(arg.to_owned());
            }
        }
    }

    if !has_arg(args, "--no-progress") {
        fallback_args.push("--no-progress".into());
    }

    args.extend(fallback_args);
}

#[plugin_fn]
pub fn install_dependencies(
    Json(input): Json<InstallDependenciesInput>,
) -> FnResult<Json<InstallDependenciesOutput>> {
    let python_config: SharedPythonConfig = load_config(input.project.as_ref(), "python")?;
    let mut output = InstallDependenciesOutput::default();

    if !is_uv(&python_config) {
        return Ok(Json(output));
    }

    let mut command = if python_config.is_package_manager("uv-pip") {
        let mut cmd = ExecCommandInput::new("uv", ["pip", "install"]);

        if !append_pip_install_sources(
            &input.root,
            true,
            input.production,
            &input.root.join(&python_config.venv_name),
            &mut cmd.args,
        )? {
            return Ok(Json(output));
        }

        let pip_config: SharedPipConfig = load_config(input.project.as_ref(), "pip")?;

        cmd.args.extend(pip_config.install_args);
        cmd
    } else {
        let config = parse_toolchain_config_schema::<UvToolchainConfig>(input.toolchain_config)?;
        let mut cmd = ExecCommandInput::new("uv", ["sync"]);

        if input.packages.is_empty() {
            // A plain `uv sync` only syncs the root package, and uninstalls
            // the other members, when the workspace root is a package itself
            if !has_arg(&config.sync_args, "--all-packages")
                && !has_arg(&config.sync_args, "--package")
                && PyProject::load(input.root.join("pyproject.toml"))?.is_uv_workspace()
            {
                cmd.args.push("--all-packages".into());
            }
        } else {
            for package_name in input.packages {
                cmd.args.push("--package".into());
                cmd.args.push(package_name);
            }
        }

        // Every default group, not only `dev`
        if input.production {
            cmd.args.push("--no-default-groups".into());
        }

        // Fail on a stale lockfile in CI, instead of silently re-locking it (D3)
        if get_host_environment()?.ci
            && input.root.join("uv.lock").exists()
            && !has_uv_lock_mode(&config.sync_args)?
        {
            cmd.args.push("--locked".into());
        }

        cmd.args.extend(config.sync_args);
        cmd
    };

    append_uv_fallback_args(python_config.version.as_ref(), &mut command.args);

    command.cwd = Some(input.root);

    output.install_command = Some(command.into());

    Ok(Json(output))
}

#[plugin_fn]
pub fn setup_environment(
    Json(input): Json<SetupEnvironmentInput>,
) -> FnResult<Json<SetupEnvironmentOutput>> {
    let python_config: SharedPythonConfig = load_config(input.project.as_ref(), "python")?;
    let mut output = SetupEnvironmentOutput::default();

    if !is_uv(&python_config) {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config_schema::<UvToolchainConfig>(input.toolchain_config)?;
    let mut command = ExecCommandInput::new("uv", ["venv", &python_config.venv_name]);

    command.args.extend(config.venv_args);

    append_uv_fallback_args(python_config.version.as_ref(), &mut command.args);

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

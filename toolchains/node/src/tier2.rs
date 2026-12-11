// Note: Most tier 2 is implemented in the JavaScript toolchain!

use crate::config::*;
use extism_pdk::*;
use moon_pdk::{VirtualPathExt, parse_toolchain_config};
use moon_pdk_api::*;
use starbase_utils::fs;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        // Sets up its environment in the JavaScript toolchain's dependencies root
        inherits_root_from: Some(Id::raw("javascript")),
        ..Default::default()
    }))
}

#[plugin_fn]
pub fn setup_environment(
    Json(input): Json<SetupEnvironmentInput>,
) -> FnResult<Json<SetupEnvironmentOutput>> {
    let config = parse_toolchain_config::<NodeToolchainConfig>(input.toolchain_config)?;
    let mut output = SetupEnvironmentOutput::default();

    // Sync version manager
    if let Some(version_manager) = config.sync_version_manager_config
        && let Some(version) = config.version
    {
        let rc_path = input.root.join(match version_manager {
            NodeVersionManager::Nodenv => ".node-version",
            NodeVersionManager::Nvm => ".nvmrc",
        });
        let content = version.to_partial_string();

        let (op, changed) = Operation::track("sync-version-manager", || {
            if rc_path.exists() && fs::read_file(&rc_path)?.trim() == content {
                return Ok(false);
            }

            fs::write_file(&rc_path, &content)?;

            Ok(true)
        })?;

        // An operation changes the fingerprint that moon skips setup with,
        // so only return it when the file changed
        if changed {
            output.operations.push(op);
            output.changed_files.push(rc_path);
        }
    }

    Ok(Json(output))
}

#[plugin_fn]
pub fn extend_task_command(
    Json(input): Json<ExtendTaskCommandInput>,
) -> FnResult<Json<ExtendTaskCommandOutput>> {
    let mut output = ExtendTaskCommandOutput::default();
    let config = parse_toolchain_config::<NodeToolchainConfig>(input.toolchain_config)?;

    if input.command == "node" || input.command == "nodejs" {
        let mut args = config.execute_args;
        let project_root = input.context.get_project_root(&input.project);

        if let Some(profile) = &config.profile_execution
            && let Some(prof_dir) = project_root.join(".moon").to_real_path()?
        {
            match profile {
                NodeProfileType::Cpu => {
                    args.extend(vec![
                        "--cpu-prof".into(),
                        "--cpu-prof-name".into(),
                        "snapshot.cpuprofile".into(),
                        "--cpu-prof-dir".into(),
                        prof_dir.to_string(),
                    ]);
                }
                NodeProfileType::Heap => {
                    args.extend(vec![
                        "--heap-prof".into(),
                        "--heap-prof-name".into(),
                        "snapshot.heapprofile".into(),
                        "--heap-prof-dir".into(),
                        prof_dir.to_string(),
                    ]);
                }
            };
        }

        if !args.is_empty() {
            output.args = Some(Extend::Prepend(args));
        }
    }

    Ok(Json(output))
}

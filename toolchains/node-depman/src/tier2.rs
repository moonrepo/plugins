// Note: The dependencies root is located by the JavaScript toolchain!

use crate::config::YarnToolchainConfig;
use extism_pdk::*;
use lang_javascript_common::{
    NUB_LOCK_NAMES, SharedJavaScriptConfig, SharedPackageManagerConfig, version_satisfies,
};
use moon_pdk::{
    get_host_environment, load_project_toolchain_config, load_toolchain_config,
    parse_toolchain_config, parse_toolchain_config_schema,
};
use moon_pdk_api::*;
use node_depman_tool::PackageManager;
use starbase_utils::json::{self, JsonValue};

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        // Nub is a standalone binary that can manage Node.js itself,
        // while the other package managers are Node.js scripts
        requires: if PackageManager::detect()?.is_nub() {
            vec![]
        } else {
            vec![ToolchainRequirement {
                id: Id::raw("node"),
                install_dependencies: Some(RequirementPhase::Before),
                setup_toolchain: Some(RequirementPhase::Before),
                setup_environment: Some(RequirementPhase::Before),
            }]
        },
        inherits_root_from: Some(Id::raw("javascript")),
    }))
}

fn load_javascript_config(project: Option<&ProjectFragment>) -> AnyResult<SharedJavaScriptConfig> {
    Ok(match project {
        Some(project) => load_project_toolchain_config(&project.id, "javascript")?,
        None => load_toolchain_config("javascript")?,
    })
}

#[plugin_fn]
pub fn install_dependencies(
    Json(input): Json<InstallDependenciesInput>,
) -> FnResult<Json<InstallDependenciesOutput>> {
    let manager = PackageManager::detect()?;
    let js_config = load_javascript_config(input.project.as_ref())?;
    let mut output = InstallDependenciesOutput::default();

    if !js_config.is_package_manager(&manager.get_bin_name()) {
        return Ok(Json(output));
    }

    let config = parse_toolchain_config::<SharedPackageManagerConfig>(input.toolchain_config)?;
    let version = config.version.as_ref();
    let env = get_host_environment()?;
    let mut inherit_install_args = true;

    // Install
    let mut command = match manager {
        PackageManager::Npm => {
            let mut cmd = ExecCommandInput::new(
                "npm",
                if env.ci
                    && (input.root.join("package-lock.json").exists()
                        || input.root.join("npm-shrinkwrap.json").exists())
                {
                    ["ci"]
                } else {
                    ["install"]
                },
            );

            if input.production {
                cmd.args.push("--production".into());
            }

            for package_name in input.packages {
                cmd.args.push("--workspace".into());
                cmd.args.push(package_name);
            }

            cmd
        }
        PackageManager::Nub => {
            // `nub ci` installs strictly from the lockfile, but has no
            // `--prod` flag, so fall back to `nub install` for production
            // installs, which is frozen by default in CI anyways
            let use_ci = env.ci
                && !input.production
                && NUB_LOCK_NAMES
                    .iter()
                    .any(|name| input.root.join(name).exists());

            let mut cmd = if use_ci {
                ExecCommandInput::new("nub", ["ci"])
            } else {
                ExecCommandInput::new("nub", ["install"])
            };

            if input.production {
                cmd.args.push("--prod".into());
            }

            for package_name in input.packages {
                cmd.args.push(if input.production {
                    "--filter-prod".into()
                } else {
                    "--filter".into()
                });

                // https://nubjs.com/docs/install#nub-install
                cmd.args.push(format!("{package_name}..."));
            }

            cmd
        }
        PackageManager::Pnpm | PackageManager::Pnpm11 | PackageManager::Pnpm12 => {
            let mut cmd = ExecCommandInput::new("pnpm", ["install"]);

            if input.production {
                cmd.args.push("--prod".into());
            }

            for package_name in input.packages {
                cmd.args.push(if input.production {
                    "--filter-prod".into()
                } else {
                    "--filter".into()
                });

                // https://pnpm.io/filtering#--filter-package_name-1
                cmd.args.push(format!("{package_name}..."));
            }

            cmd
        }
        PackageManager::Yarn1 | PackageManager::Yarn2to5 | PackageManager::Yarn6 => {
            let mut cmd = ExecCommandInput::new("yarn", ["install"]);

            if !input.packages.is_empty() && version_satisfies(version, ">=2.0.0") {
                cmd = ExecCommandInput::new("yarn", ["workspaces", "focus"]);
                cmd.args.extend(input.packages);

                inherit_install_args = false;
            };

            if input.production {
                cmd.args.push("--production".into());
            }

            cmd
        }
    };

    if inherit_install_args {
        command.args.extend(config.install_args);
    }

    command.cwd = Some(input.root.clone());

    output.install_command = Some(command.into());

    // Dedupe
    if js_config.dedupe_on_lockfile_change {
        output.dedupe_command = Some(
            match manager {
                PackageManager::Npm => ExecCommandInput::new("npm", ["dedupe"]),
                PackageManager::Nub => ExecCommandInput::new("nub", ["dedupe"]),
                PackageManager::Pnpm | PackageManager::Pnpm11 | PackageManager::Pnpm12 => {
                    if version_satisfies(version, "<7.26.0") {
                        ExecCommandInput::new(
                            "npx",
                            [
                                "--quiet",
                                "--package",
                                "pnpm-deduplicate",
                                "--",
                                "pnpm-deduplicate",
                            ],
                        )
                    } else {
                        ExecCommandInput::new("pnpm", ["dedupe"])
                    }
                }
                PackageManager::Yarn1 | PackageManager::Yarn2to5 | PackageManager::Yarn6 => {
                    if version_satisfies(version, "<2.0.0") {
                        ExecCommandInput::new(
                            "npx",
                            [
                                "--quiet",
                                "--package",
                                "yarn-deduplicate",
                                "--",
                                "yarn-deduplicate",
                                "yarn.lock",
                            ],
                        )
                    } else {
                        ExecCommandInput::new("yarn", ["dedupe"])
                    }
                }
            }
            .cwd(input.root)
            .into(),
        );
    }

    Ok(Json(output))
}

/// Set the `packageManager` field, and return the file if it changed.
fn sync_package_manager_field(path: VirtualPath, value: String) -> AnyResult<Option<VirtualPath>> {
    let mut data: JsonValue = json::read_file(&path)?;

    let Some(root) = data.as_object_mut() else {
        return Ok(None);
    };

    if root
        .get("packageManager")
        .is_some_and(|current| current.as_str() == Some(&value))
    {
        return Ok(None);
    }

    root.insert("packageManager".into(), JsonValue::String(value));

    json::write_file_with_config(&path, &data, true)?;

    Ok(Some(path))
}

#[plugin_fn]
pub fn setup_environment(
    Json(input): Json<SetupEnvironmentInput>,
) -> FnResult<Json<SetupEnvironmentOutput>> {
    let manager = PackageManager::detect()?;
    let js_config = load_javascript_config(input.project.as_ref())?;
    let mut output = SetupEnvironmentOutput::default();

    // Sync `packageManager` field
    let package_path = input.root.join("package.json");

    if js_config.sync_package_manager_field
        && js_config.is_package_manager(&manager.get_bin_name())
        && package_path.exists()
        && let Some(version) =
            parse_toolchain_config::<SharedPackageManagerConfig>(input.toolchain_config.clone())?
                .version
        && matches!(version, UnresolvedVersionSpec::Version(_))
    {
        let (op, file) = Operation::track("sync-package-manager", || {
            sync_package_manager_field(
                package_path,
                format!("{}@{version}", manager.get_bin_name()),
            )
        })?;

        output.operations.push(op);

        if let Some(file) = file {
            output.changed_files.push(file);
        }
    }

    // Yarn plugins
    if manager.is_yarn() {
        let config = parse_toolchain_config_schema::<YarnToolchainConfig>(input.toolchain_config)?;

        if let Some(compat_version) = &config.version {
            let compat_spec = match compat_version {
                UnresolvedVersionSpec::Range(_) => None,
                UnresolvedVersionSpec::Requirement(req) => {
                    VersionSpec::parse(format!("{}.0.0", req.major.unwrap_or_default())).ok()
                }
                other => Some(other.to_resolved_spec()),
            };

            if let Some(compat_spec) = compat_spec
                && PackageManager::detect_from_version(&compat_spec)? == PackageManager::Yarn2to5
            {
                for plugin in config.plugins {
                    output.commands.push(ExecCommand::new(
                        ExecCommandInput::new("yarn", ["plugin", "import", &plugin])
                            .cwd(input.root.clone()),
                    ));
                }
            }
        }
    }

    Ok(Json(output))
}

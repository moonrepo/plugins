use moon_pdk_api::*;
use moon_pdk_test_utils::{MoonWasmSandbox, create_empty_moon_sandbox};
use serde_json::json;

mod python_uv_toolchain_tier2 {
    use super::*;

    // The plugin loads the Python toolchain's config from the host, and for `uv-pip`,
    // the pip toolchain's config too, as `uv pip` installs with its args (D1)
    fn mock_configs(
        sandbox: &mut MoonWasmSandbox,
        python_config: serde_json::Value,
        pip_config: serde_json::Value,
    ) {
        sandbox
            .host_funcs
            .mock_load_toolchain_config(move |id, _| match id.as_str() {
                "python" => python_config.clone(),
                "pip" => pip_config.clone(),
                _ => json!({}),
            });
    }

    fn mock_python_config(sandbox: &mut MoonWasmSandbox, python_config: serde_json::Value) {
        mock_configs(sandbox, python_config, json!({}));
    }

    mod install_dependencies {
        use super::*;

        async fn get_install_args(
            sandbox: &mut MoonWasmSandbox,
            python_config: serde_json::Value,
            toolchain_config: serde_json::Value,
            production: bool,
            packages: Vec<String>,
        ) -> Option<Vec<String>> {
            mock_python_config(sandbox, python_config);

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config,
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    production,
                    packages,
                })
                .await;

            output
                .install_command
                .map(|cmd| [vec![cmd.command.command], cmd.command.args].concat())
        }

        fn strings(values: &[&str]) -> Vec<String> {
            values.iter().map(|value| value.to_string()).collect()
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_syncs_all_packages_at_a_workspace_root() {
            for root in [
                "[project]\nname = \"root\"\n\n[tool.uv.workspace]\nmembers = [\"a\"]\n",
                // Virtual roots install every member anyways
                "[tool.uv.workspace]\nmembers = [\"a\"]\n",
            ] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pyproject.toml", root);

                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": "uv" }),
                        json!({}),
                        false,
                        vec![]
                    )
                    .await,
                    Some(strings(&["uv", "sync", "--all-packages", "--no-progress"]))
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_doesnt_sync_all_packages_outside_a_workspace() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("pyproject.toml", "[project]\nname = \"a\"\n");

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&["uv", "sync", "--no-progress"]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_doesnt_sync_all_packages_with_package_args() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("pyproject.toml", "[tool.uv.workspace]\nmembers = [\"a\"]\n");

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv" }),
                    json!({ "syncArgs": ["--package=a"] }),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&["uv", "sync", "--package=a", "--no-progress"]))
            );

            // Or for focused projects
            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv" }),
                    json!({ "syncArgs": ["--package=a"] }),
                    true,
                    vec!["b".into()]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "sync",
                    "--package",
                    "b",
                    "--no-default-groups",
                    "--package=a",
                    "--no-progress"
                ]))
            );
        }

        async fn get_uv_sync_args(
            sandbox: &mut MoonWasmSandbox,
            ci: bool,
            sync_args: &[&str],
        ) -> Vec<String> {
            mock_python_config(sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox
                .create_toolchain_with_config("uv", |config| {
                    config.host_environment(HostEnvironment {
                        ci,
                        ..Default::default()
                    });
                })
                .await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "syncArgs": sync_args }),
                    ..Default::default()
                })
                .await;

            output.install_command.unwrap().command.args
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_checks_the_lockfile_in_ci() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("uv.lock", "version = 1\n");

            assert_eq!(
                get_uv_sync_args(&mut sandbox, true, &[]).await,
                strings(&["sync", "--locked", "--no-progress"])
            );
            assert_eq!(
                get_uv_sync_args(&mut sandbox, false, &[]).await,
                strings(&["sync", "--no-progress"])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_doesnt_check_a_missing_lockfile_in_ci() {
            let mut sandbox = create_empty_moon_sandbox();

            assert_eq!(
                get_uv_sync_args(&mut sandbox, true, &[]).await,
                strings(&["sync", "--no-progress"])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_keeps_the_lock_mode_the_user_passed_in_ci() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("uv.lock", "version = 1\n");

            for arg in ["--frozen", "--locked"] {
                assert_eq!(
                    get_uv_sync_args(&mut sandbox, true, &[arg]).await,
                    strings(&["sync", arg, "--no-progress"])
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_keeps_the_lock_mode_from_env_vars_in_ci() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("uv.lock", "version = 1\n");

            for name in ["UV_FROZEN", "UV_LOCKED"] {
                // Each test runs in its own process with nextest
                unsafe { std::env::set_var(name, "1") };

                assert_eq!(
                    get_uv_sync_args(&mut sandbox, true, &[]).await,
                    strings(&["sync", "--no-progress"])
                );

                unsafe { std::env::remove_var(name) };
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_keeps_fallback_args_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv", "version": "3.14.6" }),
                    json!({ "syncArgs": ["--all-extras"] }),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "sync",
                    "--all-extras",
                    "--no-managed-python",
                    "--no-python-downloads",
                    "--no-progress"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uv_skips_fallback_args_the_user_passed() {
            for (args, expected) in [
                (
                    vec!["--no-progress", "--managed-python"],
                    vec!["uv", "sync", "--no-progress", "--managed-python"],
                ),
                (
                    vec!["--python-preference=managed"],
                    vec!["uv", "sync", "--python-preference=managed", "--no-progress"],
                ),
                (
                    vec!["--no-python-downloads"],
                    vec![
                        "uv",
                        "sync",
                        "--no-python-downloads",
                        "--no-managed-python",
                        "--no-progress",
                    ],
                ),
            ] {
                let mut sandbox = create_empty_moon_sandbox();

                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": "uv", "version": "3.14.6" }),
                        json!({ "syncArgs": args }),
                        false,
                        vec![]
                    )
                    .await,
                    Some(strings(&expected))
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_gets_fallback_args() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("requirements.txt", "");

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip", "version": "3.14.6" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-r",
                    "requirements.txt",
                    "--no-managed-python",
                    "--no-python-downloads",
                    "--no-progress"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_installs_a_built_project() {
            for manifest in [
                "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n",
                "[project]\nname = \"a\"\ndynamic = [\"dependencies\"]\n",
            ] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pyproject.toml", manifest);

                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": "uv-pip" }),
                        json!({}),
                        false,
                        vec![]
                    )
                    .await,
                    Some(strings(&[
                        "uv",
                        "pip",
                        "install",
                        "-e",
                        ".",
                        "--no-progress"
                    ]))
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_installs_only_dependencies_without_a_build_system() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[project]\nname = \"a\"\ndependencies = [\"six>=1\", \"idna\"]\n",
            );
            sandbox.create_file("constraints.txt", "");

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-r",
                    "pyproject.toml",
                    "-c",
                    "constraints.txt",
                    "--no-progress"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_does_nothing_without_dependencies() {
            for manifest in [
                "[project]\nname = \"a\"\n",
                // Only configures tools
                "[tool.ruff]\nline-length = 100\n",
            ] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pyproject.toml", manifest);
                sandbox.create_file("constraints.txt", "");

                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": "uv-pip" }),
                        json!({}),
                        false,
                        vec![]
                    )
                    .await,
                    None
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_installs_from_pylock_toml() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n\n[dependency-groups]\ndev = [\"pytest\"]\n",
            );
            sandbox.create_file("pylock.toml", "lock-version = \"1.0\"\n");
            sandbox.create_file("constraints.txt", "");

            let expected = Some(strings(&[
                "uv",
                "pip",
                "install",
                "-r",
                "pylock.toml",
                "-c",
                "constraints.txt",
                "--no-progress",
            ]));

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                expected
            );

            // The lock wins over an exported requirements file
            sandbox.create_file("requirements.txt", "six\n");

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                expected
            );
        }

        const DEV_GROUP_MANIFEST: &str = "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n\n[dependency-groups]\nDev = [\"pytest\"]\n";

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_installs_the_dev_group() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("pyproject.toml", DEV_GROUP_MANIFEST);

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-e",
                    ".",
                    "--group",
                    "dev",
                    "--no-progress"
                ]))
            );

            // Not in production
            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    true,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-e",
                    ".",
                    "--no-progress"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_installs_only_the_dev_group_without_dependencies() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[project]\nname = \"a\"\n\n[dependency-groups]\ndev = [\"pytest\"]\n",
            );

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-r",
                    "pyproject.toml",
                    "--group",
                    "dev",
                    "--no-progress"
                ]))
            );

            // Nothing is left to install in production
            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    true,
                    vec![]
                )
                .await,
                None
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uvpip_skips_other_groups_and_requirements_files() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n\n[dependency-groups]\ntest = [\"pytest\"]\n",
            );

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-e",
                    ".",
                    "--no-progress"
                ]))
            );

            sandbox.create_file("pyproject.toml", DEV_GROUP_MANIFEST);
            sandbox.create_file("requirements.txt", "six\n");

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "uv-pip" }),
                    json!({}),
                    false,
                    vec![]
                )
                .await,
                Some(strings(&[
                    "uv",
                    "pip",
                    "install",
                    "-r",
                    "requirements.txt",
                    "--no-progress"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_not_the_package_manager() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("requirements.txt", "");

            for package_manager in [json!(null), json!("pip"), json!("poetry")] {
                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": package_manager }),
                        json!({}),
                        false,
                        vec![]
                    )
                    .await,
                    None
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/bin/activate", "");
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand::new(
                ExecCommandInput::new("uv", ["sync", "--no-progress"])
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv_production() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/bin/activate", "");
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    production: true,
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand::new(
                ExecCommandInput::new("uv", ["sync", "--no-default-groups", "--no-progress"])
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv_with_version() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/bin/activate", "");
            mock_python_config(
                &mut sandbox,
                json!({
                    "packageManager": "uv",
                    "version": "1.2.3"
                }),
            );

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand::new(
                ExecCommandInput::new(
                    "uv",
                    [
                        "sync",
                        "--no-managed-python",
                        "--no-python-downloads",
                        "--no-progress",
                    ],
                )
                .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/bin/activate", "");
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;
            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "syncArgs": ["-a", "b", "--c"] }),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand::new(
                ExecCommandInput::new("uv", ["sync", "-a", "b", "--c", "--no-progress"])
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv_with_focused_projects() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;
            sandbox.create_file(".venv/bin/activate", "");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    packages: vec!["foo".into(), "bar".into()],
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand {
                command: ExecCommandInput {
                    command: "uv".into(),
                    args: vec![
                        "sync".into(),
                        "--package".into(),
                        "foo".into(),
                        "--package".into(),
                        "bar".into(),
                        "--no-progress".into(),
                    ],
                    stream: true,
                    cwd: Some(plugin.plugin.to_virtual_path(sandbox.path())),
                    ..Default::default()
                },
                ..Default::default()
            };

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uvpip() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv-pip" }));

            let plugin = sandbox.create_toolchain("uv").await;
            sandbox.create_file(".venv/bin/activate", "");
            sandbox.create_file("requirements.txt", "");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand {
                command: ExecCommandInput {
                    command: "uv".into(),
                    args: vec![
                        "pip".into(),
                        "install".into(),
                        "-r".into(),
                        "requirements.txt".into(),
                        "--no-progress".into(),
                    ],
                    cwd: Some(plugin.plugin.to_virtual_path(sandbox.path())),
                    stream: true,
                    ..Default::default()
                },
                ..Default::default()
            };

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uvpip_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            // Install args come from the pip toolchain (D1)
            mock_configs(
                &mut sandbox,
                json!({ "packageManager": "uv-pip" }),
                json!({ "installArgs": ["-a", "b", "--c"] }),
            );
            let plugin = sandbox.create_toolchain("uv").await;
            sandbox.create_file(".venv/bin/activate", "");
            sandbox.create_file("requirements.txt", "");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    // Only for `uv sync`
                    toolchain_config: json!({ "syncArgs": ["--all-extras"] }),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand::new(
                ExecCommandInput::new(
                    "uv",
                    [
                        "pip",
                        "install",
                        "-r",
                        "requirements.txt",
                        "-a",
                        "b",
                        "--c",
                        "--no-progress",
                    ],
                )
                .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uvpip_with_requirements_and_constraints() {
            let mut sandbox = create_empty_moon_sandbox();
            // Add requirement & constraint files so the tool injects -r / -c
            sandbox.create_file("requirements.txt", "");
            sandbox.create_file("constraints.txt", "");
            sandbox.create_file(".venv/bin/activate", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "uv-pip" }));

            let plugin = sandbox.create_toolchain("uv").await;
            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            let actual = output.install_command.unwrap();
            let expected = ExecCommand::new(
                ExecCommandInput::new(
                    "uv",
                    [
                        "pip",
                        "install",
                        "-r",
                        "requirements.txt",
                        "-c",
                        "constraints.txt",
                        "--no-progress",
                    ],
                )
                .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }
    }

    mod setup_environment {
        use super::*;

        async fn get_setup_commands(
            sandbox: &mut MoonWasmSandbox,
            python_config: serde_json::Value,
        ) -> Vec<Vec<String>> {
            mock_python_config(sandbox, python_config);

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            output
                .commands
                .into_iter()
                .map(|cmd| [vec![cmd.command.command], cmd.command.args].concat())
                .collect()
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn recreates_the_venv_when_its_python_changed() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/pyvenv.cfg", "home = /python/bin\nversion = 3.14.6\n");
            sandbox.create_file(".venv/bin/python", "");

            let commands = get_setup_commands(
                &mut sandbox,
                json!({ "packageManager": "uv", "version": "3.14.7" }),
            )
            .await;

            assert_eq!(
                commands,
                [[
                    "uv",
                    "venv",
                    ".venv",
                    "--no-managed-python",
                    "--no-python-downloads",
                    "--no-progress"
                ]]
            );
            assert!(!sandbox.path().join(".venv").exists());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn keeps_the_venv_when_its_python_matches() {
            for version in [json!("3.14.6"), json!("3.14"), json!("latest"), json!(null)] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file(".venv/pyvenv.cfg", "version_info = 3.14.6\n");

                let commands = get_setup_commands(
                    &mut sandbox,
                    json!({ "packageManager": "uv", "version": version }),
                )
                .await;

                assert!(commands.is_empty());
                assert!(sandbox.path().join(".venv/pyvenv.cfg").exists());
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn keeps_the_venv_without_a_pyvenv_cfg() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/bin/python", "");

            let commands = get_setup_commands(
                &mut sandbox,
                json!({ "packageManager": "uv", "version": "3.14.7" }),
            )
            .await;

            assert!(commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_not_the_package_manager() {
            let mut sandbox = create_empty_moon_sandbox();

            for package_manager in [json!(null), json!("pip"), json!("poetry")] {
                assert!(
                    get_setup_commands(&mut sandbox, json!({ "packageManager": package_manager }))
                        .await
                        .is_empty()
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn can_customize_dir_name() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(
                &mut sandbox,
                json!({
                    "packageManager": "uv",
                    "venvName": ".virtual-env"
                }),
            );

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new("uv", ["venv", ".virtual-env", "--no-progress"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new("uv", ["venv", ".venv", "--no-progress"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv_with_version() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(
                &mut sandbox,
                json!({
                    "packageManager": "uv",
                    "version": "1.2.3"
                }),
            );

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new(
                        "uv",
                        [
                            "venv",
                            ".venv",
                            "--no-managed-python",
                            "--no-python-downloads",
                            "--no-progress"
                        ]
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uv_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;
            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "venvArgs": ["--clear"] }),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new("uv", ["venv", ".venv", "--clear", "--no-progress"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uses_proto_python_when_version_defined() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(
                &mut sandbox,
                json!({
                    "packageManager": "uv",
                    "version": "3.12.0"
                }),
            );

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new(
                        "uv",
                        [
                            "venv",
                            ".venv",
                            "--no-managed-python",
                            "--no-python-downloads",
                            "--no-progress",
                        ]
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_uvpip() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "uv-pip" }));

            let plugin = sandbox.create_toolchain("uv").await;
            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;
            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new("uv", ["venv", ".venv", "--no-progress"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uses_proto_python_when_version_defined_uvpip() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(
                &mut sandbox,
                json!({ "packageManager": "uv-pip", "version": "3.12.0" }),
            );

            let plugin = sandbox.create_toolchain("uv").await;
            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;
            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new(
                        "uv",
                        [
                            "venv",
                            ".venv",
                            "--no-managed-python",
                            "--no-python-downloads",
                            "--no-progress",
                        ]
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_setup_if_venv_already_exists() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/pyvenv.cfg", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_setup_if_venv_already_exists_with_uvpip() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/pyvenv.cfg", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "uv-pip" }));

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_setup_if_custom_venv_already_exists() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".virtual-env/pyvenv.cfg", "");

            mock_python_config(
                &mut sandbox,
                json!({
                    "packageManager": "uv",
                    "venvName": ".virtual-env"
                }),
            );

            let plugin = sandbox.create_toolchain("uv").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_not_skip_setup_if_clear_arg_is_passed() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/pyvenv.cfg", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "uv" }));

            let plugin = sandbox.create_toolchain("uv").await;
            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "venvArgs": ["--clear"] }),
                    project: Some(ProjectFragment {
                        id: Id::raw("workspace"),
                        source: ".".into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                vec![ExecCommand::new(
                    ExecCommandInput::new("uv", ["venv", ".venv", "--clear", "--no-progress"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }
    }
}

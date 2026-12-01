use moon_pdk_api::*;
use moon_pdk_test_utils::{MoonWasmSandbox, create_empty_moon_sandbox};
use serde_json::json;

mod python_pip_toolchain_tier2 {
    use super::*;

    // The plugin loads the Python toolchain's config from the host
    fn mock_python_config(sandbox: &mut MoonWasmSandbox, python_config: serde_json::Value) {
        sandbox.host_funcs.mock_load_toolchain_config(move |id, _| {
            if id == "python" {
                python_config.clone()
            } else {
                json!({})
            }
        });
    }

    mod install_dependencies {
        use super::*;

        async fn get_install_args(
            sandbox: &mut MoonWasmSandbox,
            python_config: serde_json::Value,
            production: bool,
        ) -> Option<Vec<String>> {
            mock_python_config(sandbox, python_config);

            let plugin = sandbox.create_toolchain("pip").await;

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
                    production,
                    ..Default::default()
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
        async fn pip_installs_a_built_project() {
            for manifest in [
                "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n",
                "[project]\nname = \"a\"\ndynamic = [\"dependencies\"]\n",
            ] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pyproject.toml", manifest);

                assert_eq!(
                    get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                    Some(strings(&["python", "-m", "pip", "install", "-e", "."]))
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pip_installs_only_dependencies_without_a_build_system() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[project]\nname = \"a\"\ndependencies = [\"six>=1\", \"idna\"]\n",
            );
            sandbox.create_file("constraints.txt", "");

            assert_eq!(
                get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                Some(strings(&[
                    "python",
                    "-m",
                    "pip",
                    "install",
                    "six>=1",
                    "idna",
                    "-c",
                    "constraints.txt"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pip_does_nothing_without_dependencies() {
            for manifest in [
                "[project]\nname = \"a\"\n",
                // Only configures tools
                "[tool.ruff]\nline-length = 100\n",
            ] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pyproject.toml", manifest);
                sandbox.create_file("constraints.txt", "");

                assert_eq!(
                    get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                    None
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pip_prefers_requirements_over_the_project() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n",
            );
            sandbox.create_file("requirements.txt", "six\n");

            assert_eq!(
                get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                Some(strings(&[
                    "python",
                    "-m",
                    "pip",
                    "install",
                    "-r",
                    "requirements.txt"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pip_ignores_pylock_toml() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pyproject.toml",
                "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n",
            );
            sandbox.create_file("pylock.toml", "lock-version = \"1.0\"\n");

            assert_eq!(
                get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                Some(strings(&["python", "-m", "pip", "install", "-e", "."]))
            );

            sandbox.create_file("requirements.txt", "six\n");

            assert_eq!(
                get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                Some(strings(&[
                    "python",
                    "-m",
                    "pip",
                    "install",
                    "-r",
                    "requirements.txt"
                ]))
            );
        }

        const DEV_GROUP_MANIFEST: &str = "[build-system]\nrequires = [\"hatchling\"]\n\n[project]\nname = \"a\"\n\n[dependency-groups]\nDev = [\"pytest\"]\n";

        #[tokio::test(flavor = "multi_thread")]
        async fn pip_installs_the_dev_group_with_pip_25_1() {
            for site_packages in [
                ".venv/lib/python3.14/site-packages",
                // Windows
                ".venv/Lib/site-packages",
            ] {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pyproject.toml", DEV_GROUP_MANIFEST);
                sandbox.create_file(format!("{site_packages}/pip-25.1.dist-info/METADATA"), "");
                sandbox.create_file(
                    format!("{site_packages}/pip_tools-7.4.1.dist-info/METADATA"),
                    "",
                );

                assert_eq!(
                    get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                    Some(strings(&[
                        "python", "-m", "pip", "install", "-e", ".", "--group", "dev"
                    ]))
                );
                assert_eq!(
                    get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), true).await,
                    Some(strings(&["python", "-m", "pip", "install", "-e", "."]))
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pip_skips_the_dev_group_with_an_older_or_missing_pip() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("pyproject.toml", DEV_GROUP_MANIFEST);

            // No venv yet
            assert_eq!(
                get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                Some(strings(&["python", "-m", "pip", "install", "-e", "."]))
            );

            sandbox.create_file(
                ".venv/lib/python3.12/site-packages/pip-24.0.dist-info/METADATA",
                "",
            );

            assert_eq!(
                get_install_args(&mut sandbox, json!({ "packageManager": "pip" }), false).await,
                Some(strings(&["python", "-m", "pip", "install", "-e", "."]))
            );

            // A custom venv name
            sandbox.create_file(
                "venv/lib/python3.14/site-packages/pip-26.1.2.dist-info/METADATA",
                "",
            );

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "pip", "venvName": "venv" }),
                    false
                )
                .await,
                Some(strings(&[
                    "python", "-m", "pip", "install", "-e", ".", "--group", "dev"
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_not_the_package_manager() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("requirements.txt", "");

            // `uv-pip` is installed by the uv toolchain
            for package_manager in [json!(null), json!("poetry"), json!("uv"), json!("uv-pip")] {
                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": package_manager }),
                        false
                    )
                    .await,
                    None
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_for_pip_without_requirements_or_project() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;

            // Simulate the virtual environment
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
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_pip_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/bin/activate", "");
            sandbox.create_file("requirements.txt", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;
            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    context: MoonContext {
                        working_dir: plugin.plugin.to_virtual_path(sandbox.path()),
                        ..Default::default()
                    },
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "installArgs": ["-a", "b", "--c"] }),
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
                    "python",
                    [
                        "-m",
                        "pip",
                        "install",
                        "-r",
                        "requirements.txt",
                        "-a",
                        "b",
                        "--c",
                    ],
                )
                .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_pip_with_requirements() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("requirements.txt", "");
            sandbox.create_file(".venv/bin/activate", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;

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
                ExecCommandInput::new("python", ["-m", "pip", "install", "-r", "requirements.txt"])
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_pip_with_constraints() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox.create_file("requirements.txt", "");
            sandbox.create_file("constraints.txt", "");
            sandbox.create_file(".venv/bin/activate", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;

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
                    "python",
                    [
                        "-m",
                        "pip",
                        "install",
                        "-r",
                        "requirements.txt",
                        "-c",
                        "constraints.txt",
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

            let plugin = sandbox.create_toolchain("pip").await;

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
            sandbox.create_file(".venv/pyvenv.cfg", "version_info = 3.14.6\n");

            let commands = get_setup_commands(
                &mut sandbox,
                json!({ "packageManager": "pip", "version": "3.13.0" }),
            )
            .await;

            assert_eq!(commands, [["python", "-m", "venv", ".venv"]]);
            assert!(!sandbox.path().join(".venv").exists());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_not_the_package_manager() {
            let mut sandbox = create_empty_moon_sandbox();

            // `uv-pip` creates the venv with the uv toolchain
            for package_manager in [json!(null), json!("poetry"), json!("uv"), json!("uv-pip")] {
                assert!(
                    get_setup_commands(&mut sandbox, json!({ "packageManager": package_manager }))
                        .await
                        .is_empty()
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_pip() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;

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
                    ExecCommandInput::new("python", ["-m", "venv", ".venv"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_pip_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;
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
                    ExecCommandInput::new("python", ["-m", "venv", ".venv", "--clear"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_setup_if_venv_already_exists_with_pip() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/pyvenv.cfg", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;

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
        async fn does_not_skip_setup_if_clear_arg_is_passed_with_pip() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".venv/pyvenv.cfg", "");

            mock_python_config(&mut sandbox, json!({ "packageManager": "pip" }));

            let plugin = sandbox.create_toolchain("pip").await;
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
                    ExecCommandInput::new("python", ["-m", "venv", ".venv", "--clear"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )]
            );
        }
    }
}

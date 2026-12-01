use moon_pdk_api::*;
use moon_pdk_test_utils::{MoonWasmSandbox, create_empty_moon_sandbox};
use serde_json::json;

mod python_poetry_toolchain_tier2 {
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
            toolchain_config: serde_json::Value,
            production: bool,
        ) -> Option<Vec<String>> {
            mock_python_config(sandbox, python_config);

            let plugin = sandbox.create_toolchain("poetry").await;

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
        async fn poetry_1_syncs_with_install() {
            let mut sandbox = create_empty_moon_sandbox();

            assert_eq!(
                get_install_args(
                    &mut sandbox,
                    json!({ "packageManager": "poetry" }),
                    json!({ "version": "1.8.5" }),
                    true
                )
                .await,
                Some(strings(&["poetry", "install", "--sync", "--only", "main"]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_not_the_package_manager() {
            let mut sandbox = create_empty_moon_sandbox();

            for package_manager in [json!(null), json!("pip"), json!("uv"), json!("uv-pip")] {
                assert_eq!(
                    get_install_args(
                        &mut sandbox,
                        json!({ "packageManager": package_manager }),
                        json!({}),
                        false
                    )
                    .await,
                    None
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_poetry() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "poetry" }));

            let plugin = sandbox.create_toolchain("poetry").await;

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
                ExecCommandInput::new("poetry", ["install"])
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_poetry_production() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "poetry" }));

            let plugin = sandbox.create_toolchain("poetry").await;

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
                ExecCommandInput::new("poetry", ["sync", "--only", "main"])
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path())),
            );

            assert_eq!(actual, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_poetry_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "poetry" }));

            let plugin = sandbox.create_toolchain("poetry").await;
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
                ExecCommandInput::new("poetry", ["install", "-a", "b", "--c"])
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

            let plugin = sandbox.create_toolchain("poetry").await;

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
        async fn does_nothing_if_not_the_package_manager() {
            let mut sandbox = create_empty_moon_sandbox();

            for package_manager in [json!(null), json!("pip"), json!("uv"), json!("uv-pip")] {
                assert!(
                    get_setup_commands(&mut sandbox, json!({ "packageManager": package_manager }))
                        .await
                        .is_empty()
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_poetry() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "poetry" }));

            let plugin = sandbox.create_toolchain("poetry").await;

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
        async fn supports_poetry_with_custom_args() {
            let mut sandbox = create_empty_moon_sandbox();
            mock_python_config(&mut sandbox, json!({ "packageManager": "poetry" }));

            let plugin = sandbox.create_toolchain("poetry").await;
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

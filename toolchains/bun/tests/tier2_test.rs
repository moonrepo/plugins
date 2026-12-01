use moon_pdk_api::*;
use moon_pdk_test_utils::create_empty_moon_sandbox;
use serde_json::json;

mod bun_toolchain_tier2 {
    use super::*;

    mod extend_task_command {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn prepends_exec_args_when_bun() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "bun".into(),
                    toolchain_config: json!({
                        "executeArgs": ["--test", "-abc"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.args.unwrap(),
                Extend::Prepend(vec!["--test".into(), "-abc".into()])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_prepend_exec_args_when_not_bun() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "npm".into(),
                    toolchain_config: json!({
                        "executeArgs": ["--test", "-abc"]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.args.is_none(),);
        }
    }

    mod install_dependencies {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_if_pm_is_not_bun() {
            // Not configured
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
            assert!(output.dedupe_command.is_none());

            // Another package manager
            let mut sandbox = create_empty_moon_sandbox();

            sandbox
                .host_funcs
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "npm" }));

            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "1.4.0" }),
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn default_commands() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                json!({
                    "packageManager": "bun",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["install"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn focused_commands() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                json!({
                    "packageManager": "bun",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    packages: vec!["foo".into(), "@scope/bar".into()],
                    production: true,
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new(
                        "bun",
                        [
                            "install",
                            "--production",
                            "--filter",
                            "foo",
                            "--filter",
                            "@scope/bar"
                        ]
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn focused_commands_v140() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                json!({
                    "packageManager": "bun",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "1.4.0" }),
                    packages: vec!["foo".into(), "@scope/bar".into()],
                    ..Default::default()
                })
                .await;

            // Dependency relations available on v1.4+
            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new(
                        "bun",
                        ["install", "--filter", "foo...", "--filter", "@scope/bar..."]
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert_eq!(
                output.dedupe_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["dedupe"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn switches_to_ci_in_ci() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox
                .host_funcs
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "bun" }));

            let plugin = sandbox
                .create_toolchain_with_config("bun", |cfg| {
                    cfg.host_environment(HostEnvironment {
                        ci: true,
                        ..Default::default()
                    });
                })
                .await;

            // No lockfile — stays as `bun install`
            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "1.4.0" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["install"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );

            sandbox.create_file("bun.lock", "{}");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "1.4.0" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["ci"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_ci_on_older_versions_and_production() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox
                .host_funcs
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "bun" }));

            let plugin = sandbox
                .create_toolchain_with_config("bun", |cfg| {
                    cfg.host_environment(HostEnvironment {
                        ci: true,
                        ..Default::default()
                    });
                })
                .await;

            sandbox.create_file("bun.lock", "{}");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "1.2.19" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["install"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );

            // `--production` implies `--frozen-lockfile`
            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "1.4.0" }),
                    production: true,
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["install", "--production"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn inherits_args_from_bun_toolchain() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                json!({
                    "packageManager": "bun",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("bun").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "installArgs": ["-a", "b", "--c"] }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("bun", ["install", "-a", "b", "--c"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }
    }
}

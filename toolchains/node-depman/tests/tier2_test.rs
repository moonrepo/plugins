use moon_pdk_api::*;
use moon_pdk_test_utils::{create_empty_moon_sandbox, create_moon_sandbox};
use serde_json::json;
use starbase_utils::fs;

mod node_depman_toolchain_tier2 {
    use super::*;

    mod install_dependencies {
        use super::*;

        mod npm {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn returns_nothing_if_pm_is_not_npm() {
                // Not configured
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("npm").await;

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
                    .mock_load_toolchain_config(|_, _| json!({ "packageManager": "pnpm" }));

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "10.0.0" }),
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
                        "packageManager": "npm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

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
                        ExecCommandInput::new("npm", ["install"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("npm", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn focused_commands() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "npm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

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
                            "npm",
                            [
                                "install",
                                "--production",
                                "--workspace",
                                "foo",
                                "--workspace",
                                "@scope/bar"
                            ]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("npm", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_npm_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "npm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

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
                        ExecCommandInput::new("npm", ["install", "-a", "b", "--c"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("npm", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn switches_to_ci_in_ci() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox
                    .host_funcs
                    .mock_load_toolchain_config(|_, _| json!({ "packageManager": "npm" }));

                let plugin = sandbox
                    .create_toolchain_with_config("npm", |cfg| {
                        cfg.host_environment(HostEnvironment {
                            ci: true,
                            ..Default::default()
                        });
                    })
                    .await;

                // Doesn't work without the lockfile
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
                        ExecCommandInput::new("npm", ["install"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );

                // Now works!
                sandbox.create_file("package-lock.json", "{}");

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
                        ExecCommandInput::new("npm", ["ci"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }
        }

        mod nub {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn returns_nothing_if_pm_is_not_nub() {
                // Not configured
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("nub").await;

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

                let plugin = sandbox.create_toolchain("nub").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "0.9.0" }),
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
                        "packageManager": "nub",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("nub").await;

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
                        ExecCommandInput::new("nub", ["install"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );

                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("nub", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn focused_commands() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "nub",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("nub").await;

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
                            "nub",
                            [
                                "install",
                                "--prod",
                                "--filter-prod",
                                "foo...",
                                "--filter-prod",
                                "@scope/bar..."
                            ]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_nub_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "nub",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("nub").await;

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
                        ExecCommandInput::new("nub", ["install", "-a", "b", "--c"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn switches_to_ci_in_ci() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox
                    .host_funcs
                    .mock_load_toolchain_config(|_, _| json!({ "packageManager": "nub" }));

                let plugin = sandbox
                    .create_toolchain_with_config("nub", |cfg| {
                        cfg.host_environment(HostEnvironment {
                            ci: true,
                            ..Default::default()
                        });
                    })
                    .await;

                // Doesn't work without the lockfile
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
                        ExecCommandInput::new("nub", ["install"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );

                // Now works!
                sandbox.create_file("nub.lock", "");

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
                        ExecCommandInput::new("nub", ["ci"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );

                // But not for production, since `nub ci` has no `--prod`
                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({}),
                        production: true,
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("nub", ["install", "--prod"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn switches_to_ci_with_other_pm_lock() {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pnpm-lock.yaml", "");

                sandbox
                    .host_funcs
                    .mock_load_toolchain_config(|_, _| json!({ "packageManager": "nub" }));

                let plugin = sandbox
                    .create_toolchain_with_config("nub", |cfg| {
                        cfg.host_environment(HostEnvironment {
                            ci: true,
                            ..Default::default()
                        });
                    })
                    .await;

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
                        ExecCommandInput::new("nub", ["ci"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }
        }

        mod pnpm {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn returns_nothing_if_pm_is_not_pnpm() {
                // Not configured
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("pnpm").await;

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
                    .mock_load_toolchain_config(|_, _| json!({ "packageManager": "yarn" }));

                let plugin = sandbox.create_toolchain("pnpm").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "10.0.0" }),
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
                        "packageManager": "pnpm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("pnpm").await;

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
                        ExecCommandInput::new("pnpm", ["install"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn focused_commands() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "pnpm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("pnpm").await;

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
                            "pnpm",
                            [
                                "install",
                                "--prod",
                                "--filter-prod",
                                "foo...",
                                "--filter-prod",
                                "@scope/bar..."
                            ]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_pnpm_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "pnpm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("pnpm").await;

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
                        ExecCommandInput::new("pnpm", ["install", "-a", "b", "--c"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn legacy_dedupe_for_older_versions() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "pnpm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("pnpm").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "6" }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "npx",
                            [
                                "--quiet",
                                "--package",
                                "pnpm-deduplicate",
                                "--",
                                "pnpm-deduplicate"
                            ]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn modern_dedupe_for_newer_versions() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "pnpm",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("pnpm").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "8" }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("pnpm", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }
        }

        mod yarn {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn returns_nothing_if_pm_is_not_yarn() {
                // Not configured
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("yarn").await;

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
                    .mock_load_toolchain_config(|_, _| json!({ "packageManager": "pnpm" }));

                let plugin = sandbox.create_toolchain("yarn").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "4.0.0" }),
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
                        "packageManager": "yarn",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("yarn").await;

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
                        ExecCommandInput::new("yarn", ["install"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn focused_commands() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "yarn",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("yarn").await;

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
                        ExecCommandInput::new("yarn", ["install", "--production"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn focused_commands_for_berry() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "yarn",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("yarn").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "2" }),
                        packages: vec!["foo".into(), "@scope/bar".into()],
                        production: true,
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "yarn",
                            ["workspaces", "focus", "foo", "@scope/bar", "--production"]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_bun_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "yarn",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("yarn").await;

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
                        ExecCommandInput::new("yarn", ["install", "-a", "b", "--c"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn legacy_dedupe_for_older_versions() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "yarn",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("yarn").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1" }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "npx",
                            [
                                "--quiet",
                                "--package",
                                "yarn-deduplicate",
                                "--",
                                "yarn-deduplicate",
                                "yarn.lock"
                            ]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn modern_dedupe_for_newer_versions() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "packageManager": "yarn",
                        "dedupeOnLockfileChange": true
                    })
                });

                let plugin = sandbox.create_toolchain("yarn").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "2" }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("yarn", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }
        }
    }

    mod setup_environment {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_for_npm() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("npm").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_for_nub() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("nub").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_for_pnpm() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("pnpm").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_for_yarn_if_plugins_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("yarn").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "plugins": [],
                        "version": "^2"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "version": "^2"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_for_yarn1_even_with_plugins() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("yarn").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "plugins": ["example"],
                        "version": "^1"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_plugin_commands_for_yarn2() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("yarn").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "plugins": ["foo", "bar"],
                        "version": "^2"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [
                    ExecCommand::new(
                        ExecCommandInput::new("yarn", ["plugin", "import", "foo"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    ),
                    ExecCommand::new(
                        ExecCommandInput::new("yarn", ["plugin", "import", "bar"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                ]
            );
        }

        mod sync_package_manager_field {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn does_nothing_if_not_enabled() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": false,
                        "packageManager": "npm"
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1.2.3" }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.operations.is_empty());
                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains("packageManager")
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn does_nothing_if_no_pm() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": null
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1.2.3" }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.operations.is_empty());
                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains("packageManager")
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn does_nothing_if_no_pm_version() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": "npm"
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({}),
                        ..Default::default()
                    })
                    .await;

                assert!(output.operations.is_empty());
                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains("packageManager")
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn does_nothing_if_pm_version_not_semantic() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": "npm"
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1" }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.operations.is_empty());
                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains("packageManager")
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn does_nothing_if_bun() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": "bun"
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1.2.3" }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.operations.is_empty());
                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains("packageManager")
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn does_nothing_if_deno() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": "deno"
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1.2.3" }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.operations.is_empty());
                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains("packageManager")
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn sets_field_for_nub() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": "nub"
                    })
                });

                let plugin = sandbox.create_toolchain("nub").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1.2.3" }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.changed_files,
                    [VirtualPath::new("/workspace/package.json")]
                );
                assert!(
                    fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains(r#""packageManager": "nub@1.2.3""#)
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn sets_field() {
                let mut sandbox = create_moon_sandbox("files");

                sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                    json!({
                        "syncPackageManagerField": true,
                        "packageManager": "npm"
                    })
                });

                let plugin = sandbox.create_toolchain("npm").await;

                let output = plugin
                    .setup_environment(SetupEnvironmentInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "version": "1.2.3" }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.changed_files,
                    [VirtualPath::new("/workspace/package.json")]
                );
                assert!(
                    fs::read_file(sandbox.path().join("package.json"))
                        .unwrap()
                        .contains(r#""packageManager": "npm@1.2.3""#)
                );
            }
        }
    }
}

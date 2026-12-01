use moon_pdk_api::*;
use moon_pdk_test_utils::{create_empty_moon_sandbox, create_moon_sandbox};
use serde_json::json;
use std::collections::BTreeMap;
use std::env;

mod deno_toolchain_tier2 {
    use super::*;

    mod extend_task_command {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn prepends_exec_args_when_deno() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "deno".into(),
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
        async fn doesnt_prepend_exec_args_when_not_deno() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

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

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_inherit_paths_if_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "unknown".into(),
                    globals_dir: Some(VirtualPath::new(sandbox.path())),
                    ..Default::default()
                })
                .await;

            assert!(output.paths.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn fallsback_to_deno_dir_when_no_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            unsafe {
                env::remove_var("DENO_INSTALL_ROOT");
                env::remove_var("DENO_HOME");
            }

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "unknown".into(),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.paths,
                [sandbox.path().join(".home").join(".deno").join("bin")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn uses_install_root_as_is_when_a_bin_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;
            let root = sandbox.path().join("deno").join("bin");

            unsafe { env::set_var("DENO_INSTALL_ROOT", &root) };

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "unknown".into(),
                    ..Default::default()
                })
                .await;

            unsafe { env::remove_var("DENO_INSTALL_ROOT") };

            assert_eq!(output.paths, [root]);
        }
    }

    mod extend_task_script {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn fallsback_to_deno_dir_when_no_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            unsafe {
                env::remove_var("DENO_INSTALL_ROOT");
                env::remove_var("DENO_HOME");
            }

            let output = plugin
                .extend_task_script(ExtendTaskScriptInput {
                    script: "unknown".into(),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.paths,
                [sandbox.path().join(".home").join(".deno").join("bin")]
            );
        }
    }

    mod install_dependencies {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_if_pm_is_not_deno() {
            // Not configured
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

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
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "bun" }));

            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "2.8.0" }),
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
                    "packageManager": "deno",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("deno").await;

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
                    ExecCommandInput::new("deno", ["install"])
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
                    "packageManager": "deno",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "2.8.0" }),
                    packages: vec!["foo".into(), "@scope/bar".into()],
                    production: true,
                    ..Default::default()
                })
                .await;

            // Does not support focusing; `--prod` available on v2.8+.
            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("deno", ["install", "--prod"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_prod_flag_on_older_versions() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox
                .host_funcs
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "deno" }));

            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "2.7.0" }),
                    production: true,
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("deno", ["install"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn switches_to_ci_in_ci() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox
                .host_funcs
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "deno" }));

            let plugin = sandbox
                .create_toolchain_with_config("deno", |cfg| {
                    cfg.host_environment(HostEnvironment {
                        ci: true,
                        ..Default::default()
                    });
                })
                .await;

            // No lockfile — stays as `deno install`
            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "2.8.0" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("deno", ["install"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );

            sandbox.create_file("deno.lock", "{}");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "2.8.0" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("deno", ["ci"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_ci_on_older_versions() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox
                .host_funcs
                .mock_load_toolchain_config(|_, _| json!({ "packageManager": "deno" }));

            let plugin = sandbox
                .create_toolchain_with_config("deno", |cfg| {
                    cfg.host_environment(HostEnvironment {
                        ci: true,
                        ..Default::default()
                    });
                })
                .await;

            sandbox.create_file("deno.lock", "{}");

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({ "version": "2.7.0" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("deno", ["install"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn inherits_args_from_deno_toolchain() {
            let mut sandbox = create_empty_moon_sandbox();

            sandbox.host_funcs.mock_load_toolchain_config(|_, _| {
                json!({
                    "packageManager": "deno",
                    "dedupeOnLockfileChange": true
                })
            });

            let plugin = sandbox.create_toolchain("deno").await;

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
                    ExecCommandInput::new("deno", ["install", "-a", "b", "--c"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }
    }

    mod parse_manifest {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_package() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("deno.json")),
                    ..Default::default()
                })
                .await;

            assert!(output.version.is_none());
            assert!(output.dev_dependencies.is_empty());
            assert!(output.build_dependencies.is_empty());
            assert!(output.peer_dependencies.is_empty());
            assert!(!output.publishable);

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "a".into(),
                        ManifestDependency::Config(ManifestDependencyConfig {
                            version: Some(UnresolvedVersionSpec::parse("^1.2.3").unwrap()),
                            reference: Some("jsr:@scope/package".into()),
                            ..Default::default()
                        })
                    ),
                    (
                        "b".into(),
                        ManifestDependency::Config(ManifestDependencyConfig {
                            version: Some(UnresolvedVersionSpec::parse("~4.5.6").unwrap()),
                            reference: Some("npm:package".into()),
                            ..Default::default()
                        })
                    ),
                    (
                        "c".into(),
                        ManifestDependency::Config(ManifestDependencyConfig {
                            url: Some("https://deno.land/x/c/mod.ts".into()),
                            ..Default::default()
                        })
                    ),
                    (
                        "d".into(),
                        ManifestDependency::Config(ManifestDependencyConfig {
                            path: Some("./some/long/path/d.ts".into()),
                            ..Default::default()
                        })
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn can_mark_as_publishable() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("deno-publish.json")),
                    ..Default::default()
                })
                .await;

            assert!(output.publishable);
        }
    }

    mod setup_env_bins {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_add_command_if_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": []
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_commands_if_not_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            "jsr:@std/http/file-server",
                            {
                                "bin": "https://examples.deno.land/color-logging.ts"
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "deno",
                            [
                                "install",
                                "--global",
                                "--allow-net",
                                "--allow-read",
                                "jsr:@std/http/file-server"
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("deno-bin-jsr:@std/http/file-server"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "deno",
                            [
                                "install",
                                "--global",
                                "--allow-net",
                                "--allow-read",
                                "https://examples.deno.land/color-logging.ts"
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("deno-bin-https://examples.deno.land/color-logging.ts"),
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn can_customize_name() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "jsr:@std/http/file-server",
                                "name": "fs"
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new(
                        "deno",
                        [
                            "install",
                            "--global",
                            "--allow-net",
                            "--allow-read",
                            "--name",
                            "fs",
                            "jsr:@std/http/file-server"
                        ],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("deno-bin-jsr:@std/http/file-server")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn can_force() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "jsr:@std/http/file-server",
                                "force": true
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new(
                        "deno",
                        [
                            "install",
                            "--global",
                            "--allow-net",
                            "--allow-read",
                            "--force",
                            "jsr:@std/http/file-server"
                        ],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("deno-bin-jsr:@std/http/file-server")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn can_pass_args() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("deno").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "jsr:@std/http/file-server",
                                "args": ["--allow-env", "--allow-sys"]
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new(
                        "deno",
                        [
                            "install",
                            "--global",
                            "--allow-net",
                            "--allow-read",
                            "--allow-env",
                            "--allow-sys",
                            "jsr:@std/http/file-server"
                        ],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("deno-bin-jsr:@std/http/file-server")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_local_bins_when_ci() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox
                .create_toolchain_with_config("deno", |config| {
                    config.host_environment(HostEnvironment {
                        ci: true,
                        ..Default::default()
                    });
                })
                .await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "jsr:@std/http/file-server",
                                "local": true
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }
    }
}

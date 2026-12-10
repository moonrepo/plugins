use moon_pdk_api::*;
use moon_pdk_test_utils::{MoonWasmSandbox, create_empty_moon_sandbox, create_moon_sandbox};
use serde_json::json;
use std::fs;

mod rust_toolchain_tier2 {
    use super::*;

    mod add_msrv_constraint {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_no_version() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "addMsrvConstraint": true,
                        "version": null
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.operations.is_empty());
            assert!(output.changed_files.is_empty());
            assert!(
                !fs::read_to_string(sandbox.path().join("Cargo.toml"))
                    .unwrap()
                    .contains("rust-version")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_disabled() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "addMsrvConstraint": false,
                        "version": "1.69.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.operations.is_empty());
            assert!(output.changed_files.is_empty());
            assert!(
                !fs::read_to_string(sandbox.path().join("Cargo.toml"))
                    .unwrap()
                    .contains("rust-version")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn writes_version() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "addMsrvConstraint": true,
                        "version": "1.69.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(
                output
                    .operations
                    .iter()
                    .any(|op| op.id == "add-msrv-constraint")
            );
            assert_eq!(
                output.changed_files,
                [VirtualPath::new("/workspace/Cargo.toml")]
            );
            assert!(
                fs::read_to_string(sandbox.path().join("Cargo.toml"))
                    .unwrap()
                    .contains("rust-version = \"1.69.0\"")
            );
        }

        async fn sync_msrv(sandbox: &MoonWasmSandbox, version: &str) -> SetupEnvironmentOutput {
            let plugin = sandbox.create_toolchain("rust").await;

            plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "addMsrvConstraint": true,
                        "version": version
                    }),
                    ..Default::default()
                })
                .await
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn writes_partial_version() {
            for version in ["1.80", "~1.80"] {
                let sandbox = create_moon_sandbox("files");
                let output = sync_msrv(&sandbox, version).await;

                assert_eq!(
                    output.changed_files,
                    [VirtualPath::new("/workspace/Cargo.toml")]
                );
                assert!(
                    fs::read_to_string(sandbox.path().join("Cargo.toml"))
                        .unwrap()
                        .contains("rust-version = \"1.80\"")
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_channels() {
            for version in ["stable", "nightly", "nightly-2024-01-01"] {
                let sandbox = create_moon_sandbox("files");
                let output = sync_msrv(&sandbox, version).await;

                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_to_string(sandbox.path().join("Cargo.toml"))
                        .unwrap()
                        .contains("rust-version")
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn writes_workspace_and_package_versions() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "Cargo.toml",
                "[workspace]\nmembers = []\n\n[package]\nname = \"root\"\nversion = \"1.0.0\"\n",
            );

            let output = sync_msrv(&sandbox, "1.80.0").await;

            assert_eq!(
                output.changed_files,
                [VirtualPath::new("/workspace/Cargo.toml")]
            );

            let manifest: toml::Table =
                toml::from_str(&fs::read_to_string(sandbox.path().join("Cargo.toml")).unwrap())
                    .unwrap();

            assert_eq!(
                manifest["workspace"]["package"]["rust-version"].as_str(),
                Some("1.80.0")
            );
            assert_eq!(manifest["package"]["rust-version"].as_str(), Some("1.80.0"));
        }
    }

    mod sync_toolchain_config {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_no_version() {
            let sandbox = create_moon_sandbox("tc-cfg");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": true,
                        "version": null
                    }),
                    ..Default::default()
                })
                .await;

            assert!(!output.operations.is_empty()); // Always runs
            assert!(output.changed_files.is_empty());
            assert!(
                !fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                    .unwrap()
                    .contains("channel")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_disabled() {
            let sandbox = create_moon_sandbox("tc-cfg");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": false,
                        "version": "1.69.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.operations.is_empty());
            assert!(output.changed_files.is_empty());
            assert!(
                !fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                    .unwrap()
                    .contains("channel")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn writes_version() {
            let sandbox = create_moon_sandbox("tc-cfg");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": true,
                        "version": "1.69.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(
                output
                    .operations
                    .iter()
                    .any(|op| op.id == "sync-toolchain-config")
            );
            assert_eq!(
                output.changed_files,
                [VirtualPath::new("/workspace/rust-toolchain.toml")]
            );
            assert!(
                fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                    .unwrap()
                    .contains("channel = \"1.69.0\"")
            );
        }

        async fn sync_channel(sandbox: &MoonWasmSandbox, version: &str) -> SetupEnvironmentOutput {
            let plugin = sandbox.create_toolchain("rust").await;

            plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": true,
                        "version": version
                    }),
                    ..Default::default()
                })
                .await
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn writes_channels() {
            for version in ["stable", "beta", "nightly", "nightly-2024-01-01"] {
                let sandbox = create_moon_sandbox("tc-cfg");
                let output = sync_channel(&sandbox, version).await;

                assert_eq!(
                    output.changed_files,
                    [VirtualPath::new("/workspace/rust-toolchain.toml")]
                );
                assert!(
                    fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                        .unwrap()
                        .contains(&format!("channel = \"{version}\""))
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_partial_versions() {
            for version in ["1.80", "~1.80"] {
                let sandbox = create_moon_sandbox("tc-cfg");
                let output = sync_channel(&sandbox, version).await;

                assert!(output.changed_files.is_empty());
                assert!(
                    !fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                        .unwrap()
                        .contains("channel")
                );
            }
        }

        fn read_toolchain(sandbox: &MoonWasmSandbox) -> toml::Table {
            toml::from_str(&fs::read_to_string(sandbox.path().join("rust-toolchain.toml")).unwrap())
                .unwrap()
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn merges_components_and_targets() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "rust-toolchain.toml",
                "[toolchain]\nchannel = \"1.70.0\"\ncomponents = [\"rustfmt\"]\n",
            );

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "components": ["clippy", "rustfmt"],
                        "syncToolchainConfig": true,
                        "targets": ["wasm32-wasip1"],
                        "version": "1.80.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.changed_files,
                [VirtualPath::new("/workspace/rust-toolchain.toml")]
            );

            let toolchain = read_toolchain(&sandbox);

            assert_eq!(toolchain["toolchain"]["channel"].as_str(), Some("1.80.0"));
            assert_eq!(
                toolchain["toolchain"]["components"],
                toml::Value::Array(vec!["rustfmt".into(), "clippy".into()])
            );
            assert_eq!(
                toolchain["toolchain"]["targets"],
                toml::Value::Array(vec!["wasm32-wasip1".into()])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn merges_components_without_version() {
            let sandbox = create_moon_sandbox("tc-cfg");
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "components": ["clippy"],
                        "syncToolchainConfig": true
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.changed_files,
                [VirtualPath::new("/workspace/rust-toolchain.toml")]
            );

            let toolchain = read_toolchain(&sandbox);

            assert!(toolchain["toolchain"].get("channel").is_none());
            assert_eq!(
                toolchain["toolchain"]["components"],
                toml::Value::Array(vec!["clippy".into()])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_create_file_without_version() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "components": ["clippy"],
                        "syncToolchainConfig": true
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.changed_files.is_empty());
            assert!(!sandbox.path().join("rust-toolchain.toml").exists());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn creates_file_with_version() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": true,
                        "version": "1.80.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.changed_files,
                [VirtualPath::new("/workspace/rust-toolchain.toml")]
            );
            assert_eq!(
                read_toolchain(&sandbox)["toolchain"]["channel"].as_str(),
                Some("1.80.0")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn converts_legacy_config() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("rust-toolchain", "1.0.0");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": true,
                        "version": null
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.changed_files,
                [
                    VirtualPath::new("/workspace/rust-toolchain.toml"),
                    VirtualPath::new("/workspace/rust-toolchain")
                ]
            );
            assert!(
                fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                    .unwrap()
                    .contains("channel = \"1.0.0\"")
            );
            assert!(!sandbox.path().join("rust-toolchain").exists());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn converts_legacy_config_with_channel() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("rust-toolchain", "[toolchain]\nchannel = \"1.0.0\"");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "syncToolchainConfig": true,
                        "version": null
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.changed_files,
                [
                    VirtualPath::new("/workspace/rust-toolchain.toml"),
                    VirtualPath::new("/workspace/rust-toolchain")
                ]
            );
            assert!(
                fs::read_to_string(sandbox.path().join("rust-toolchain.toml"))
                    .unwrap()
                    .contains("channel = \"1.0.0\"")
            );
            assert!(!sandbox.path().join("rust-toolchain").exists());
        }
    }

    mod components {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_add_command_if_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "components": []
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_command_if_not_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "components": ["rustfmt", "clippy"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new("rustup", ["component", "add", "rustfmt", "clippy"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("rustup-component-add")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn targets_configured_toolchain() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            unsafe {
                std::env::remove_var("RUSTUP_TOOLCHAIN");
            }

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "components": ["clippy"],
                        "targets": ["wasm32-wasip1"],
                        "version": "1.80.0"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output
                    .commands
                    .iter()
                    .map(|cmd| cmd.command.args.join(" "))
                    .collect::<Vec<_>>(),
                [
                    "component add --toolchain 1.80.0 clippy",
                    "target add --toolchain 1.80.0 wasm32-wasip1"
                ]
            );
        }
    }

    mod targets {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_add_command_if_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "targets": []
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_command_if_not_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "targets": ["wasm32-wasi", "nightly"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new("rustup", ["target", "add", "wasm32-wasi", "nightly"],)
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("rustup-target-add")]
            );
        }
    }

    mod bins {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_add_command_if_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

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
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            "cargo-nextest",
                            {
                                "bin": "just@1"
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
                            "cargo",
                            ["install", "cargo-binstall", "--force", "--locked"],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-binstall"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            [
                                "binstall",
                                "--no-confirm",
                                "--log-level",
                                "info",
                                "cargo-nextest",
                                "just@1",
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bins")
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn separates_forced_and_non_forced_bins() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            "cargo-nextest",
                            {
                                "bin": "just",
                                "force": true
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
                            "cargo",
                            ["install", "cargo-binstall", "--force", "--locked"],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-binstall"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            [
                                "binstall",
                                "--no-confirm",
                                "--log-level",
                                "info",
                                "--force",
                                "just",
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bins-forced"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            [
                                "binstall",
                                "--no-confirm",
                                "--log-level",
                                "info",
                                "cargo-nextest",
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bins")
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_local_bins_when_ci() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox
                .create_toolchain_with_config("rust", |config| {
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
                                "bin": "just",
                                "local": true
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            // no binstall command either, since there's nothing to install
            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn can_set_binstall_version() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "binstallVersion": "1.2.3",
                        "bins": ["cargo-nextest"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            ["install", "cargo-binstall@1.2.3", "--force", "--locked"],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-binstall"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            [
                                "binstall",
                                "--no-confirm",
                                "--log-level",
                                "info",
                                "cargo-nextest",
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bins")
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_install_binstall_if_a_cargo_bin_exists() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo-bins/cargo-binstall", "");
            sandbox.create_file(".cargo-bins/cargo-binstall.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo-bins"))),
                    toolchain_config: json!({
                        "bins": ["cargo-nextest"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new(
                        "cargo",
                        [
                            "binstall",
                            "--no-confirm",
                            "--log-level",
                            "info",
                            "cargo-nextest",
                        ],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("cargo-bins")]
            );
        }

        // https://github.com/moonrepo/plugins/issues/137

        #[tokio::test(flavor = "multi_thread")]
        async fn only_installs_missing_bins() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo/bin/cargo-binstall", "");
            sandbox.create_file(".cargo/bin/cargo-binstall.exe", "");
            sandbox.create_file(".cargo/bin/cargo-nextest", "");
            sandbox.create_file(".cargo/bin/cargo-nextest.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "bins": ["cargo-nextest", "just"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands,
                [ExecCommand::new(
                    ExecCommandInput::new(
                        "cargo",
                        ["binstall", "--no-confirm", "--log-level", "info", "just"],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("cargo-bins")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn installs_prebuilt_binstall() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "binstallVersion": "1.26.2",
                        "bins": ["just"]
                    }),
                    ..Default::default()
                })
                .await;

            let bin_dir = sandbox.path().join(".cargo/bin");

            assert!(
                bin_dir
                    .join(if cfg!(windows) {
                        "cargo-binstall.exe"
                    } else {
                        "cargo-binstall"
                    })
                    .exists()
            );
            assert!(
                !bin_dir
                    .join(if cfg!(windows) {
                        "cargo-binstall-partial.exe"
                    } else {
                        "cargo-binstall-partial"
                    })
                    .exists()
            );

            let op = output
                .operations
                .iter()
                .find(|op| op.id == "install-cargo-binstall")
                .unwrap();

            assert_eq!(op.status, OperationStatus::Passed);
            assert!(
                output
                    .commands
                    .iter()
                    .all(|cmd| cmd.label.as_deref() != Some("cargo-binstall"))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn falls_back_to_cargo_install_if_prebuilt_fails() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("rust").await;

            // This release does not exist
            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "binstallVersion": "0.0.1",
                        "bins": ["just"]
                    }),
                    ..Default::default()
                })
                .await;

            let op = output
                .operations
                .iter()
                .find(|op| op.id == "install-cargo-binstall")
                .unwrap();

            // Without an error, as moon would fail the action for it
            assert_eq!(op.status, OperationStatus::Failed);
            assert!(op.error.is_none());
            assert_eq!(
                output.commands[0],
                ExecCommand::new(
                    ExecCommandInput::new(
                        "cargo",
                        ["install", "cargo-binstall@0.0.1", "--force", "--locked"],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("cargo-binstall")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_no_commands_if_all_bins_installed() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo/bin/cargo-nextest", "");
            sandbox.create_file(".cargo/bin/cargo-nextest.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "bins": ["cargo-nextest"]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_installed_versioned_bins() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo/bin/cargo-nextest", "");
            sandbox.create_file(".cargo/bin/cargo-nextest.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "bins": ["cargo-nextest@0.9.52"]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn always_installs_forced_bins() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo/bin/cargo-binstall", "");
            sandbox.create_file(".cargo/bin/cargo-binstall.exe", "");
            sandbox.create_file(".cargo/bin/cargo-nextest", "");
            sandbox.create_file(".cargo/bin/cargo-nextest.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "cargo-nextest",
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
                        "cargo",
                        [
                            "binstall",
                            "--no-confirm",
                            "--log-level",
                            "info",
                            "--force",
                            "cargo-nextest",
                        ],
                    )
                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
                .cache(CacheStrategy::Memory)
                .label("cargo-bins-forced")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn installs_bins_with_args_individually() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo/bin/cargo-binstall", "");
            sandbox.create_file(".cargo/bin/cargo-binstall.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "bins": [
                            "just",
                            {
                                "bin": "cargo-nextest",
                                "args": ["--locked"]
                            },
                            {
                                "bin": "cargo-insta",
                                "args": ["--locked", "--min-tls-version", "1.3"],
                                "force": true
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
                            "cargo",
                            ["binstall", "--no-confirm", "--log-level", "info", "just"],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bins"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            [
                                "binstall",
                                "--no-confirm",
                                "--log-level",
                                "info",
                                "--locked",
                                "cargo-nextest",
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bin-cargo-nextest"),
                    ExecCommand::new(
                        ExecCommandInput::new(
                            "cargo",
                            [
                                "binstall",
                                "--no-confirm",
                                "--log-level",
                                "info",
                                "--force",
                                "--locked",
                                "--min-tls-version",
                                "1.3",
                                "cargo-insta",
                            ],
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                    .cache(CacheStrategy::Memory)
                    .label("cargo-bin-cargo-insta"),
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_installed_bins_with_args() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".cargo/bin/cargo-nextest", "");
            sandbox.create_file(".cargo/bin/cargo-nextest.exe", "");

            let plugin = sandbox.create_toolchain("rust").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".cargo/bin"))),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "cargo-nextest",
                                "args": ["--locked"]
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

use moon_pdk_api::*;
use moon_pdk_test_utils::{MoonWasmSandbox, create_empty_moon_sandbox};
use serde_json::json;

mod dotnet_toolchain_tier1 {
    use super::*;

    mod register_toolchain {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn registers_metadata() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("dotnet").await;

            let output = plugin
                .register_toolchain(RegisterToolchainInput {
                    id: Id::raw("dotnet"),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.name, ".NET");
            assert_eq!(output.exe_names, vec!["dotnet".to_string()]);
            assert_eq!(
                output.lock_file_names,
                vec!["packages.lock.json".to_string()]
            );
            assert_eq!(
                output.manifest_file_names,
                vec!["Directory.Packages.props".to_string()]
            );
            assert!(output.vendor_dir_name.is_none());
            assert!(
                output
                    .config_file_globs
                    .contains(&"*.{csproj,fsproj,vbproj}".to_string())
            );
            assert!(
                output
                    .config_file_globs
                    .contains(&"Directory.Build.targets".to_string())
            );
            assert!(
                output
                    .config_file_globs
                    .contains(&"{nuget,NuGet}.{config,Config}".to_string())
            );
            assert!(
                output
                    .config_file_globs
                    .contains(&"packages.*.lock.json".to_string())
            );
        }
    }

    mod define_docker_metadata {
        use super::*;

        async fn default_image(
            sandbox: &MoonWasmSandbox,
            toolchain_config: serde_json::Value,
        ) -> String {
            let plugin = sandbox.create_toolchain("dotnet").await;

            plugin
                .define_docker_metadata(DefineDockerMetadataInput {
                    toolchain_config,
                    ..Default::default()
                })
                .await
                .default_image
                .unwrap()
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn docker_metadata_defaults() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("dotnet").await;

            let output = plugin
                .define_docker_metadata(DefineDockerMetadataInput {
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.default_image.unwrap(),
                "mcr.microsoft.com/dotnet/sdk:latest"
            );

            for glob in [
                "**/*.{csproj,fsproj,vbproj}",
                "**/packages.lock.json",
                "**/packages.*.lock.json",
                "**/*.targets",
                "**/global.json",
                // `moon docker setup` restores local tools from these.
                "**/.config/dotnet-tools.json",
                "**/dotnet-tools.json",
            ] {
                assert!(
                    output.scaffold_globs.contains(&glob.to_string()),
                    "missing {glob}"
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn tags_the_image_with_the_configured_version() {
            let sandbox = create_empty_moon_sandbox();

            assert_eq!(
                default_image(&sandbox, json!({ "version": "8.0.404" })).await,
                "mcr.microsoft.com/dotnet/sdk:8.0.404"
            );
            // The image has no major-only tags.
            assert_eq!(
                default_image(&sandbox, json!({ "version": "8" })).await,
                "mcr.microsoft.com/dotnet/sdk:8.0"
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn tags_the_image_with_the_global_json_pin() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("global.json", r#"{"sdk": {"version": "8.0.404"}}"#);

            // `latest` can't satisfy the host's default, band-locked policy.
            assert_eq!(
                default_image(&sandbox, json!({})).await,
                "mcr.microsoft.com/dotnet/sdk:8.0.404"
            );
        }
    }
}

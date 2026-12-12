use moon_pdk_api::*;
use moon_pdk_test_utils::create_empty_moon_sandbox;
use serde_json::json;

mod bun_toolchain_tier2 {
    use super::*;

    mod define_requirements {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn inherits_the_javascript_root() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("bun").await;

            let output: DefineRequirementsOutput = plugin
                .plugin
                .call_func_with("define_requirements", DefineRequirementsInput::default())
                .await
                .unwrap();

            assert!(output.requires.is_empty());
            assert_eq!(output.inherits_root_from, Some(Id::raw("javascript")));
        }
    }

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
}

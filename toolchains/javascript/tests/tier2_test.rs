use moon_common::Id;
use moon_config::{
    DependencyScope, OneOrMany, Output, PartialTaskArgs, PartialTaskConfig, PartialTaskDependency,
    PartialTaskOptionsConfig, TaskOptionCache, TaskOptionRunInCI, TaskPreset,
};
use moon_pdk_api::*;
use moon_pdk_test_utils::{MoonWasmSandbox, create_empty_moon_sandbox, create_moon_sandbox};
use moon_target::Target;
use serde_json::json;
use starbase_utils::fs;
use std::collections::BTreeMap;

mod javascript_toolchain_tier2 {
    use super::*;

    mod define_requirements {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn requires_the_package_manager_toolchains() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("javascript").await;

            for (package_manager, expected) in [
                (json!("bun"), vec!["bun"]),
                (json!("deno"), vec!["deno"]),
                (json!("npm"), vec!["node", "npm"]),
                // moon only configures Nub as `unstable_nub`, and nub provisions Node itself
                (json!("nub"), vec!["unstable_nub"]),
                (json!("pnpm"), vec!["node", "pnpm"]),
                (json!("yarn"), vec!["node", "yarn"]),
                (json!(null), vec![]),
            ] {
                let output: DefineRequirementsOutput = plugin
                    .plugin
                    .call_func_with(
                        "define_requirements",
                        DefineRequirementsInput {
                            toolchain_config: json!({ "packageManager": package_manager }),
                            ..Default::default()
                        },
                    )
                    .await
                    .unwrap();

                assert_eq!(
                    output.requires,
                    expected
                        .into_iter()
                        .map(|id| ToolchainRequirement {
                            id: Id::raw(id),
                            install_dependencies: Some(RequirementPhase::Before),
                            setup_toolchain: Some(RequirementPhase::After),
                            setup_environment: Some(RequirementPhase::After),
                        })
                        .collect::<Vec<_>>(),
                    "{package_manager}"
                );
            }
        }
    }

    mod extend_project_graph {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn loads_for_all_sources() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());
            input.project_sources.insert(Id::raw("b"), "b".into());
            input.project_sources.insert(Id::raw("c"), "c".into());

            let mut output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects,
                BTreeMap::from_iter([
                    (
                        Id::raw("a"),
                        ExtendProjectOutput {
                            alias: Some("a".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("b"),
                        ExtendProjectOutput {
                            alias: Some("@b/lib".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("c"),
                        ExtendProjectOutput {
                            alias: Some("@org/c".into()),
                            dependencies: vec![
                                ProjectDependency {
                                    id: Id::raw("a"),
                                    scope: DependencyScope::Production,
                                    via: Some("package a".into()),
                                },
                                ProjectDependency {
                                    id: Id::raw("b"),
                                    scope: DependencyScope::Development,
                                    via: Some("package @b/lib".into()),
                                }
                            ],
                            ..Default::default()
                        }
                    ),
                ])
            );

            output.input_files.sort_by(|a, d| a.cmp(d));

            assert_eq!(
                output.input_files,
                [
                    VirtualPath::new("/workspace/a/package.json"),
                    VirtualPath::new("/workspace/b/package.json"),
                    VirtualPath::new("/workspace/c/package.json"),
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn ignores_projects_not_in_sources() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects,
                BTreeMap::from_iter([(
                    Id::raw("a"),
                    ExtendProjectOutput {
                        alias: Some("a".into()),
                        ..Default::default()
                    }
                ),])
            );

            assert_eq!(
                output.input_files,
                [VirtualPath::new("/workspace/a/package.json")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_projects_without_a_manifest() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            let mut input = ExtendProjectGraphInput::default();
            input
                .project_sources
                .insert(Id::raw("no-manifest"), "no-manifest".into());

            let output = plugin.extend_project_graph(input).await;

            assert!(output.extended_projects.is_empty());
            assert!(output.input_files.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_infer_scripts_when_disbled() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());
            input.project_sources.insert(Id::raw("b"), "b".into());
            input.project_sources.insert(Id::raw("c"), "c".into());
            input.toolchain_config = json!({
                "inferTasksFromScripts": false,
            });

            let output = plugin.extend_project_graph(input).await;

            assert!(output.extended_projects.get("a").unwrap().tasks.is_empty());
            assert!(output.extended_projects.get("b").unwrap().tasks.is_empty());
            assert!(output.extended_projects.get("c").unwrap().tasks.is_empty());
        }

        #[allow(deprecated)]
        #[tokio::test(flavor = "multi_thread")]
        async fn infers_package_scripts_when_enabled() {
            use starbase_sandbox::pretty_assertions::assert_eq;

            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());
            input.project_sources.insert(Id::raw("b"), "b".into());
            input.project_sources.insert(Id::raw("c"), "c".into());
            input.toolchain_config = json!({
                "inferTasksFromScripts": true,
                "packageManager": "npm"
            });

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects.get("a").unwrap().tasks,
                BTreeMap::from_iter([(
                    Id::raw("release"),
                    PartialTaskConfig {
                        description: Some("Inherited from `release` package.json script.".into()),
                        command: Some(PartialTaskArgs::List(vec![
                            "npm".into(),
                            "run".into(),
                            "release".into(),
                            "--".into(),
                        ])),
                        toolchains: Some(OneOrMany::Many(vec![
                            Id::raw("javascript"),
                            Id::raw("npm"),
                            Id::raw("node"),
                        ])),
                        ..Default::default()
                    }
                )])
            );

            assert_eq!(
                output.extended_projects.get("b").unwrap().tasks,
                BTreeMap::from_iter([
                    (
                        Id::raw("build"),
                        PartialTaskConfig {
                            description: Some("Inherited from `build` package.json script.".into()),
                            command: Some(PartialTaskArgs::List(vec![
                                "npm".into(),
                                "run".into(),
                                "build".into(),
                                "--".into(),
                            ])),
                            outputs: Some(vec![Output::parse("build").unwrap()]),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("npm"),
                                Id::raw("node"),
                            ])),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("build-vite"),
                        PartialTaskConfig {
                            description: Some(
                                "Inherited from `build:vite` package.json script.".into()
                            ),
                            command: Some(PartialTaskArgs::List(vec![
                                "npm".into(),
                                "run".into(),
                                "build:vite".into(),
                                "--".into(),
                            ])),
                            outputs: Some(vec![Output::parse("out").unwrap()]),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("npm"),
                                Id::raw("node"),
                            ])),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("info"),
                        PartialTaskConfig {
                            description: Some("Inherited from `info` package.json script.".into()),
                            command: Some(PartialTaskArgs::List(vec![
                                "npm".into(),
                                "run".into(),
                                "info".into(),
                                "--".into(),
                            ])),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("npm"),
                                Id::raw("node"),
                            ])),
                            options: Some(PartialTaskOptionsConfig {
                                run_in_ci: Some(TaskOptionRunInCI::Enabled(false)),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }
                    )
                ])
            );

            assert_eq!(
                output.extended_projects.get("c").unwrap().tasks,
                BTreeMap::from_iter([
                    (
                        Id::raw("astro-serve"),
                        PartialTaskConfig {
                            description: Some(
                                "Inherited from `astro:serve` package.json script.".into()
                            ),
                            command: Some(PartialTaskArgs::List(vec![
                                "npm".into(),
                                "run".into(),
                                "astro:serve".into(),
                                "--".into(),
                            ])),
                            preset: Some(TaskPreset::Server),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("npm"),
                                Id::raw("node"),
                            ])),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("dev"),
                        PartialTaskConfig {
                            description: Some("Inherited from `dev` package.json script.".into()),
                            command: Some(PartialTaskArgs::List(vec![
                                "npm".into(),
                                "run".into(),
                                "dev".into(),
                                "--".into(),
                            ])),
                            preset: None,
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("npm"),
                                Id::raw("node"),
                            ])),
                            options: Some(PartialTaskOptionsConfig {
                                cache: Some(TaskOptionCache::Enabled(false)),
                                persistent: Some(true),
                                run_in_ci: Some(TaskOptionRunInCI::Enabled(false)),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("start-vite"),
                        PartialTaskConfig {
                            description: Some(
                                "Inherited from `start:vite` package.json script.".into()
                            ),
                            command: Some(PartialTaskArgs::List(vec![
                                "npm".into(),
                                "run".into(),
                                "start:vite".into(),
                                "--".into(),
                            ])),
                            preset: Some(TaskPreset::Server),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("npm"),
                                Id::raw("node"),
                            ])),
                            ..Default::default()
                        }
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn infers_toolchains_for_each_package_manager() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            for (package_manager, expected) in [
                ("bun", vec!["javascript", "bun"]),
                ("npm", vec!["javascript", "npm", "node"]),
                // nub runs scripts on the `node` on `PATH` (NUB.md D1)
                ("nub", vec!["javascript", "unstable_nub", "node"]),
                ("pnpm", vec!["javascript", "pnpm", "node"]),
                ("yarn", vec!["javascript", "yarn", "node"]),
            ] {
                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "a".into());
                input.toolchain_config = json!({
                    "inferTasksFromScripts": true,
                    "packageManager": package_manager
                });

                let output = plugin.extend_project_graph(input).await;
                let project = output.extended_projects.get("a").unwrap();

                assert_eq!(
                    project.tasks.get("release").unwrap().toolchains,
                    Some(OneOrMany::Many(expected.into_iter().map(Id::raw).collect())),
                    "{package_manager}"
                );
            }
        }

        #[allow(deprecated)]
        #[tokio::test(flavor = "multi_thread")]
        async fn infers_deno_tasks_when_enabled() {
            use starbase_sandbox::pretty_assertions::assert_eq;

            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("javascript").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());
            input.project_sources.insert(Id::raw("b"), "b".into());
            input.project_sources.insert(Id::raw("c"), "c".into());
            input.toolchain_config = json!({
                "inferTasksFromScripts": true,
                "packageManager": "deno"
            });

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects.get("a").unwrap().tasks,
                BTreeMap::from_iter([
                    (
                        Id::raw("build"),
                        PartialTaskConfig {
                            description: Some("Inherited from `build` deno.json task.".into()),
                            command: Some(PartialTaskArgs::List(vec![
                                "deno".into(),
                                "task".into(),
                                "build".into(),
                            ])),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("deno"),
                            ])),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("release"),
                        PartialTaskConfig {
                            description: Some(
                                "Inherited from `release` package.json script.".into()
                            ),
                            command: Some(PartialTaskArgs::List(vec![
                                "deno".into(),
                                "task".into(),
                                "release".into(),
                            ])),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("deno"),
                            ])),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("start"),
                        PartialTaskConfig {
                            description: Some("Inherited from `start` deno.json task.".into()),
                            // moon runs `build`, which `deno task start` would run again
                            command: Some(PartialTaskArgs::List(vec![
                                "deno".into(),
                                "task".into(),
                                "--eval".into(),
                                "deno run -RN server.ts".into(),
                            ])),
                            deps: Some(vec![PartialTaskDependency::Target(
                                Target::parse("~:build").unwrap()
                            )]),

                            preset: Some(TaskPreset::Server),
                            toolchains: Some(OneOrMany::Many(vec![
                                Id::raw("javascript"),
                                Id::raw("deno"),
                            ])),
                            ..Default::default()
                        }
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn includes_deno_json_projects() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "app/deno.json",
                json!({
                    "name": "@x/app",
                    "imports": {
                        "@x/lib": "jsr:@x/lib@^1.0.0",
                        "@std/path": "jsr:@std/path@^1.0.0",
                        "self": "jsr:@x/app"
                    },
                    "tasks": { "start": "deno run main.ts" }
                })
                .to_string(),
            );
            sandbox.create_file(
                "lib/deno.jsonc",
                "// Comments are allowed\n{ \"name\": \"@x/lib\", \"exports\": \"./mod.ts\" }",
            );
            sandbox.create_file(
                "web/package.json",
                r#"{ "name": "web", "scripts": { "build": "vite build", "start": "vite" } }"#,
            );
            sandbox.create_file(
                "web/deno.json",
                r#"{ "tasks": { "start": "deno run dev.ts" } }"#,
            );

            let output = extend_graph(
                &sandbox,
                &["app", "lib", "web"],
                json!({ "inferTasksFromScripts": true, "packageManager": "deno" }),
            )
            .await;

            assert_eq!(
                output.extended_projects["app"].alias.as_deref(),
                Some("@x/app")
            );
            assert_eq!(
                output.extended_projects["lib"].alias.as_deref(),
                Some("@x/lib")
            );
            assert_eq!(
                output.extended_projects["web"].alias.as_deref(),
                Some("web")
            );
            assert_eq!(get_dep_ids(&output, "app"), ["lib"]);
            assert_eq!(get_task_ids(&output, "app"), ["start"]);

            // `deno.json` tasks win over `package.json` scripts with the same name
            let web = &output.extended_projects["web"].tasks;

            assert_eq!(get_task_ids(&output, "web"), ["build", "start"]);
            assert_eq!(
                web["build"].description.as_deref(),
                Some("Inherited from `build` package.json script.")
            );
            assert_eq!(
                web["start"].description.as_deref(),
                Some("Inherited from `start` deno.json task.")
            );

            // Other package managers only use `package.json`
            let output = extend_graph(
                &sandbox,
                &["app", "lib", "web"],
                json!({ "packageManager": "npm" }),
            )
            .await;

            assert_eq!(
                output
                    .extended_projects
                    .keys()
                    .map(|id| id.as_str())
                    .collect::<Vec<_>>(),
                ["web"]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn infers_deno_tasks_named_like_hooks_and_without_commands() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/deno.json",
                json!({
                    "tasks": {
                        "build": "deno run build.ts",
                        "prebuild": "deno run clean.ts",
                        "preview": "deno run preview.ts",
                        "install": "deno run setup.ts",
                        "all": { "dependencies": ["build", "preview"] }
                    }
                })
                .to_string(),
            );
            sandbox.create_file("a/package.json", r#"{ "name": "a" }"#);

            let output = extend_graph(
                &sandbox,
                &["a"],
                json!({ "inferTasksFromScripts": true, "packageManager": "deno" }),
            )
            .await;

            let tasks = &output.extended_projects["a"].tasks;

            assert_eq!(
                tasks.keys().map(|id| id.as_str()).collect::<Vec<_>>(),
                ["all", "build", "install", "prebuild", "preview"]
            );
            assert_eq!(
                tasks["all"].command,
                Some(PartialTaskArgs::String("noop".into()))
            );
            assert_eq!(tasks["all"].deps.as_ref().map(|deps| deps.len()), Some(2));
        }

        async fn extend_graph(
            sandbox: &MoonWasmSandbox,
            ids: &[&str],
            config: serde_json::Value,
        ) -> ExtendProjectGraphOutput {
            let plugin = sandbox.create_toolchain("javascript").await;
            let mut input = ExtendProjectGraphInput::default();

            for id in ids {
                input.project_sources.insert(Id::raw(*id), (*id).into());
            }

            input.toolchain_config = config;

            plugin.extend_project_graph(input).await
        }

        fn get_dep_ids(output: &ExtendProjectGraphOutput, id: &str) -> Vec<String> {
            output.extended_projects[id]
                .dependencies
                .iter()
                .map(|dep| dep.id.to_string())
                .collect()
        }

        fn get_task_ids(output: &ExtendProjectGraphOutput, id: &str) -> Vec<String> {
            output.extended_projects[id]
                .tasks
                .keys()
                .map(|id| id.to_string())
                .collect()
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn loads_manifests_with_fields_it_doesnt_read() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/package.json",
                json!({
                    "name": "a",
                    "version": "1.0",
                    "bundleDependencies": true,
                    "engines": ["node >= 0.10"],
                    "dependencies": { "b": "workspace:^1", "c": "workspace:^not-a-range" }
                })
                .to_string(),
            );
            sandbox.create_file("b/package.json", r#"{ "name": "b", "version": "1.2.0" }"#);

            let output = extend_graph(&sandbox, &["a", "b"], json!({})).await;

            assert_eq!(output.extended_projects["a"].alias.as_deref(), Some("a"));
            assert_eq!(get_dep_ids(&output, "a"), ["b"]);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn keeps_projects_with_the_same_name() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "ex1/package.json",
                r#"{ "name": "example", "dependencies": { "b": "*" } }"#,
            );
            sandbox.create_file(
                "ex2/package.json",
                r#"{ "name": "example", "dependencies": { "b": "*" } }"#,
            );
            sandbox.create_file("b/package.json", r#"{ "name": "b" }"#);

            let output = extend_graph(&sandbox, &["b", "ex1", "ex2"], json!({})).await;

            assert_eq!(get_dep_ids(&output, "ex1"), ["b"]);
            assert_eq!(get_dep_ids(&output, "ex2"), ["b"]);
            assert_eq!(output.input_files.len(), 3);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn links_local_paths() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/package.json",
                r#"{ "name": "a", "dependencies": { "b": "../b", "c": "file:../c" } }"#,
            );
            sandbox.create_file("b/package.json", r#"{ "name": "b" }"#);
            sandbox.create_file("c/package.json", r#"{ "name": "c" }"#);

            let output = extend_graph(&sandbox, &["a", "b", "c"], json!({})).await;

            assert_eq!(get_dep_ids(&output, "a"), ["b", "c"]);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn links_ranges_that_the_version_satisfies() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/package.json",
                r#"{ "name": "a", "dependencies": { "b": "^1.0.0", "c": "^2.0.0", "d": "1.0.0" } }"#,
            );
            sandbox.create_file("b/package.json", r#"{ "name": "b", "version": "1.2.0" }"#);
            sandbox.create_file("c/package.json", r#"{ "name": "c", "version": "1.0.0" }"#);
            sandbox.create_file("d/package.json", r#"{ "name": "d", "version": "1.0.0" }"#);

            for pm in ["bun", "npm", "yarn"] {
                let output = extend_graph(
                    &sandbox,
                    &["a", "b", "c", "d"],
                    json!({ "packageManager": pm }),
                )
                .await;

                assert_eq!(get_dep_ids(&output, "a"), ["b", "d"], "{pm}");
            }

            let output = extend_graph(
                &sandbox,
                &["a", "b", "c", "d"],
                json!({ "packageManager": "pnpm" }),
            )
            .await;

            assert!(get_dep_ids(&output, "a").is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_scripts_that_cant_be_tasks() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/package.json",
                json!({
                    "name": "a",
                    "scripts": {
                        "//": "Run build before test",
                        "build": "tsc --outDir dist",
                        "clean": "echo 'unbalanced",
                        "build:js": "babel src",
                        "build-js": "esbuild src"
                    }
                })
                .to_string(),
            );

            let output = extend_graph(
                &sandbox,
                &["a"],
                json!({ "inferTasksFromScripts": true, "packageManager": "pnpm" }),
            )
            .await;

            assert_eq!(get_task_ids(&output, "a"), ["build", "build-js", "clean"]);

            // The first script wins when IDs collide
            assert_eq!(
                output.extended_projects["a"].tasks[&Id::raw("build-js")].command,
                Some(PartialTaskArgs::List(vec![
                    "pnpm".into(),
                    "run".into(),
                    "build-js".into(),
                ]))
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn detects_watch_options_as_arguments() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/package.json",
                json!({
                    "name": "a",
                    "scripts": {
                        "lint": "eslint . --max-warnings 0",
                        "format": "prettier --write .",
                        "web": "node build-web.js",
                        "test-ci": "jest --watchAll=false",
                        "build-ui": "npm run build -w ui",
                        "helpers": "node --helpers",
                        "types": "tsc -w",
                        "bundle": "npm run build && vite build --watch",
                        "test": "jest --watchAll",
                        "info": "node --version"
                    }
                })
                .to_string(),
            );

            let output = extend_graph(
                &sandbox,
                &["a"],
                json!({ "inferTasksFromScripts": true, "packageManager": "npm" }),
            )
            .await;
            let tasks = &output.extended_projects["a"].tasks;

            for id in ["lint", "format", "web", "test-ci", "build-ui", "helpers"] {
                assert_eq!(tasks[&Id::raw(id)].options, None, "{id}");
            }

            for id in ["types", "bundle", "test", "info"] {
                assert_eq!(
                    tasks[&Id::raw(id)].options.as_ref().unwrap().run_in_ci,
                    Some(TaskOptionRunInCI::Enabled(false)),
                    "{id}"
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn only_skips_hooks_of_existing_scripts() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "a/package.json",
                json!({
                    "name": "a",
                    "scripts": {
                        "build": "tsc",
                        "prebuild": "rimraf dist",
                        "postinstall": "patch-package",
                        "prepare": "husky",
                        "prettier": "prettier --check .",
                        "preview": "vite preview",
                        "postcss": "postcss src -d dist"
                    }
                })
                .to_string(),
            );

            let output = extend_graph(
                &sandbox,
                &["a"],
                json!({ "inferTasksFromScripts": true, "packageManager": "npm" }),
            )
            .await;

            assert_eq!(
                get_task_ids(&output, "a"),
                ["build", "postcss", "prettier", "preview"]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_scripts_that_run_moon() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "package.json",
                json!({
                    "name": "root",
                    "scripts": {
                        "check": "moon run :check",
                        "ci": "CI=1 moonx ci",
                        "beam": "moonbeam build"
                    }
                })
                .to_string(),
            );

            let plugin = sandbox.create_toolchain("javascript").await;
            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("root"), ".".into());
            input.toolchain_config =
                json!({ "inferTasksFromScripts": true, "packageManager": "npm" });

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(get_task_ids(&output, "root"), ["beam"]);
        }
    }

    mod extend_task_command {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn inherits_node_module_bins_for_each_parent_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "unknown".into(),
                    project: ProjectFragment {
                        id: Id::raw("project"),
                        source: "some/nested/path".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.paths,
                [
                    sandbox.path().join("some/nested/path/node_modules/.bin"),
                    sandbox.path().join("some/nested/node_modules/.bin"),
                    sandbox.path().join("some/node_modules/.bin"),
                    sandbox.path().join("node_modules/.bin")
                ]
            );
        }
    }

    mod extend_task_script {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn inherits_node_module_bins_for_each_parent_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .extend_task_script(ExtendTaskScriptInput {
                    script: "unknown".into(),
                    project: ProjectFragment {
                        id: Id::raw("project"),
                        source: "some/nested/path".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.paths,
                [
                    sandbox.path().join("some/nested/path/node_modules/.bin"),
                    sandbox.path().join("some/nested/node_modules/.bin"),
                    sandbox.path().join("some/node_modules/.bin"),
                    sandbox.path().join("node_modules/.bin")
                ]
            );
        }
    }

    mod locate_dependencies_root {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_if_nothing_found() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert!(output.root.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_if_pm_not_configured() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package")),
                    toolchain_config: json!({
                        "packageManager": null
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert!(output.root.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_without_lock() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_bun_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/bun.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "bun"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_deno_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/deno.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_node_lock_when_using_deno() {
            let mut sandbox = create_empty_moon_sandbox();
            sandbox.create_file("package/package-lock.json", "{}");
            sandbox.create_file("package/package.json", "{}");
            sandbox.create_file("package/nested/app/package.json", "{}");

            sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                assert_eq!(id, "deno");
                json!({ "version": "2.9.0" })
            });

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested/app")),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_npm_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/package-lock.json", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_nub_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/nub.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "nub"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_other_pm_lock_when_using_nub() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/pnpm-lock.yaml", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "nub"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_pnpm_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/pnpm-lock.yaml", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "pnpm"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_yarn_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("package/yarn.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    toolchain_config: json!({
                        "packageManager": "yarn"
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_without_lock() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_bun_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/bun.lockb", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "bun"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_deno_json() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/deno.json", r#"{ "workspace": ["packages/*"] }"#);

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn merges_deno_and_package_json_members() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("deno.json", r#"{ "workspace": ["./a", "c"] }"#);
            sandbox.create_file("package.json", r#"{ "workspaces": ["b", "c"] }"#);
            sandbox.create_file("b/package.json", "{}");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("b")),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["./a", "c", "b"]);
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_deno_jsonc() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file(
                "workspace/deno.jsonc",
                r#"{
    "workspace": {
        # Test nested object!
        "members": ["packages/*"],
    },
}"#,
            );

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_deno_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/deno.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_npm_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/npm-shrinkwrap.json", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_nub_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/nub.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "nub"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_pnpm_workspace_when_using_nub() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/pnpm-workspace.yaml", "packages: ['apps/*']");
            sandbox.create_file("workspace/pnpm-lock.yaml", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "nub"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["apps/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        // nub only reads `pnpm-workspace.yaml` in repos that pnpm owns
        #[tokio::test(flavor = "multi_thread")]
        async fn ignores_pnpm_workspace_when_nub_owns_the_repo() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/pnpm-workspace.yaml", "packages: ['apps/*']");
            sandbox.create_file("workspace/nub.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "nub"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_pnpm() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/pnpm-workspace.yaml", "packages: ['apps/*']");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "pnpm"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["apps/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_pnpm_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/pnpm-lock.yaml", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "pnpm"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace_with_yarn_lock() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/yarn.lock", "");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/packages/a/nested"),
                    ),
                    toolchain_config: json!({
                        "packageManager": "yarn"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["packages/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }
    }

    mod locate_dependencies_roots {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn locates_each_dir_in_order() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_roots(LocateDependenciesRootsInput {
                    starting_dirs: vec![
                        VirtualPath::new(sandbox.path().join("workspace/packages/a/nested")),
                        VirtualPath::new(sandbox.path()),
                        VirtualPath::new(sandbox.path().join("package/nested")),
                    ],
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.roots,
                vec![
                    LocateDependenciesRootOutput {
                        members: Some(vec!["packages/*".into()]),
                        root: Some(VirtualPath::new("/workspace/workspace")),
                    },
                    LocateDependenciesRootOutput::default(),
                    LocateDependenciesRootOutput {
                        members: None,
                        root: Some(VirtualPath::new("/workspace/package")),
                    },
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_for_each_dir_if_pm_not_configured() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_roots(LocateDependenciesRootsInput {
                    starting_dirs: vec![
                        VirtualPath::new(sandbox.path().join("package")),
                        VirtualPath::new(sandbox.path().join("workspace")),
                    ],
                    toolchain_config: json!({
                        "packageManager": null
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.roots,
                vec![LocateDependenciesRootOutput::default(); 2]
            );
        }

        // Directories that share a root reuse its cached manifest
        #[tokio::test(flavor = "multi_thread")]
        async fn shares_roots_between_dirs() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_roots(LocateDependenciesRootsInput {
                    starting_dirs: vec![
                        VirtualPath::new(sandbox.path().join("workspace/packages/a/nested")),
                        VirtualPath::new(sandbox.path().join("workspace")),
                        VirtualPath::new(sandbox.path().join("package/nested")),
                        VirtualPath::new(sandbox.path().join("package")),
                    ],
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            let workspace = LocateDependenciesRootOutput {
                members: Some(vec!["packages/*".into()]),
                root: Some(VirtualPath::new("/workspace/workspace")),
            };
            let package = LocateDependenciesRootOutput {
                members: None,
                root: Some(VirtualPath::new("/workspace/package")),
            };

            assert_eq!(
                output.roots,
                [vec![workspace; 2], vec![package; 2]].concat()
            );
        }

        // Directories that share a root reuse its cached manifest
        #[tokio::test(flavor = "multi_thread")]
        async fn shares_lock_roots_between_dirs() {
            let sandbox = create_moon_sandbox("locate");
            sandbox.create_file("workspace/pnpm-lock.yaml", "");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .locate_dependencies_roots(LocateDependenciesRootsInput {
                    starting_dirs: vec![
                        VirtualPath::new(sandbox.path().join("workspace/packages/a/nested")),
                        VirtualPath::new(sandbox.path().join("workspace/packages/a")),
                        VirtualPath::new(sandbox.path().join("workspace")),
                    ],
                    toolchain_config: json!({
                        "packageManager": "pnpm"
                    }),
                    ..Default::default()
                })
                .await;

            let workspace = LocateDependenciesRootOutput {
                members: Some(vec!["packages/*".into()]),
                root: Some(VirtualPath::new("/workspace/workspace")),
            };

            assert_eq!(output.roots, vec![workspace; 3]);
        }
    }

    mod install_dependencies {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_if_no_pm() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "packageManager": null
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
            assert!(output.dedupe_command.is_none());
        }

        mod bun {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn default_commands() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "bun",
                            "dedupeOnLockfileChange": true
                        }),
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
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "bun",
                            "dedupeOnLockfileChange": true
                        }),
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "bun");
                    json!({ "version": "1.4.0" })
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "bun",
                            "dedupeOnLockfileChange": true
                        }),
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

                // v1.4.0's dedupe can't read `bun.lockb`
                assert!(output.dedupe_command.is_none());
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn dedupes_on_v141() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "bun");
                    json!({ "version": "1.4.1" })
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "bun",
                            "dedupeOnLockfileChange": true
                        }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.dedupe_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("bun", ["dedupe"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn freezes_the_lockfile_in_ci() {
                for (version, lockfile) in [
                    (None, "bun.lock"),
                    (None, "bun.lockb"),
                    (Some("1.2.19"), "bun.lock"),
                    (Some("latest"), "bun.lock"),
                ] {
                    let mut sandbox = create_empty_moon_sandbox();

                    sandbox.host_funcs.mock_load_toolchain_config(move |id, _| {
                        assert_eq!(id, "bun");
                        json!({ "version": version })
                    });

                    let plugin = sandbox
                        .create_toolchain_with_config("javascript", |cfg| {
                            cfg.host_environment(HostEnvironment {
                                ci: true,
                                ..Default::default()
                            });
                        })
                        .await;

                    // Nothing to freeze without a lockfile
                    for has_lockfile in [false, true] {
                        if has_lockfile {
                            sandbox.create_file(lockfile, "{}");
                        }

                        let output = plugin
                            .install_dependencies(InstallDependenciesInput {
                                root: VirtualPath::new(sandbox.path()),
                                toolchain_config: json!({
                                    "packageManager": "bun",
                                }),
                                ..Default::default()
                            })
                            .await;

                        let mut args = vec!["install"];

                        if has_lockfile {
                            args.push("--frozen-lockfile");
                        }

                        assert_eq!(
                            output.install_command.unwrap(),
                            ExecCommand::new(
                                ExecCommandInput::new("bun", args)
                                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                            ),
                            "{version:?} {lockfile}"
                        );
                    }
                }
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn production_implies_frozen_in_ci() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox
                    .create_toolchain_with_config("javascript", |cfg| {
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
                        toolchain_config: json!({
                            "packageManager": "bun",
                        }),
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "bun");
                    json!({ "installArgs": ["-a", "b", "--c"]})
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "bun",
                            "dedupeOnLockfileChange": true
                        }),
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

        mod deno {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn reports_installed_without_node_modules_outside_ci() {
                for (files, ci, expected) in [
                    (&[][..], false, Some(true)),
                    (&[][..], true, Some(false)),
                    // Otherwise moon checks for `node_modules`
                    (&["package.json"][..], false, None),
                    (&["node_modules/.deno/.setup-cache.bin"][..], false, None),
                ] {
                    let sandbox = create_empty_moon_sandbox();

                    for file in files {
                        sandbox.create_file(file, "{}");
                    }

                    let plugin = sandbox
                        .create_toolchain_with_config("javascript", |cfg| {
                            cfg.host_environment(HostEnvironment {
                                ci,
                                ..Default::default()
                            });
                        })
                        .await;

                    let output = plugin
                        .install_dependencies(InstallDependenciesInput {
                            root: VirtualPath::new(sandbox.path()),
                            toolchain_config: json!({ "packageManager": "deno" }),
                            ..Default::default()
                        })
                        .await;

                    assert_eq!(output.installed, expected, "{files:?}, ci: {ci}");
                }
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn default_commands() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "deno",
                            "dedupeOnLockfileChange": true
                        }),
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "deno");
                    json!({ "version": "2.8.0" })
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "deno",
                            "dedupeOnLockfileChange": true
                        }),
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "deno");
                    json!({ "version": "2.7.0" })
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "deno",
                        }),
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
            async fn freezes_the_lockfile_in_ci() {
                for version in [None, Some("2.7.0"), Some("2.8.0"), Some("latest")] {
                    let mut sandbox = create_empty_moon_sandbox();

                    sandbox.host_funcs.mock_load_toolchain_config(move |id, _| {
                        assert_eq!(id, "deno");
                        json!({ "version": version, "installArgs": ["--allow-scripts"] })
                    });

                    let plugin = sandbox
                        .create_toolchain_with_config("javascript", |cfg| {
                            cfg.host_environment(HostEnvironment {
                                ci: true,
                                ..Default::default()
                            });
                        })
                        .await;

                    // Nothing to freeze without a lockfile
                    for has_lockfile in [false, true] {
                        if has_lockfile {
                            sandbox.create_file("deno.lock", "{}");
                        }

                        let output = plugin
                            .install_dependencies(InstallDependenciesInput {
                                root: VirtualPath::new(sandbox.path()),
                                toolchain_config: json!({
                                    "packageManager": "deno",
                                }),
                                ..Default::default()
                            })
                            .await;

                        let mut args = vec!["install"];

                        if has_lockfile {
                            args.push("--frozen");
                        }

                        args.push("--allow-scripts");

                        assert_eq!(
                            output.install_command.unwrap(),
                            ExecCommand::new(
                                ExecCommandInput::new("deno", args)
                                    .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                            ),
                            "{version:?}"
                        );
                    }
                }
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn freezes_production_installs_in_ci() {
                for (version, expected) in [
                    ("2.8.0", vec!["install", "--frozen", "--prod"]),
                    ("2.7.0", vec!["install", "--frozen"]),
                ] {
                    let mut sandbox = create_empty_moon_sandbox();

                    sandbox.host_funcs.mock_load_toolchain_config(move |id, _| {
                        assert_eq!(id, "deno");
                        json!({ "version": version })
                    });

                    let plugin = sandbox
                        .create_toolchain_with_config("javascript", |cfg| {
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
                            toolchain_config: json!({
                                "packageManager": "deno",
                            }),
                            production: true,
                            ..Default::default()
                        })
                        .await;

                    assert_eq!(
                        output.install_command.unwrap(),
                        ExecCommand::new(
                            ExecCommandInput::new("deno", expected)
                                .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                        ),
                        "{version}"
                    );
                }
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_deno_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "deno");
                    json!({ "installArgs": ["-a", "b", "--c"]})
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "deno",
                            "dedupeOnLockfileChange": true
                        }),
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

        mod npm {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn default_commands() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "npm",
                            "dedupeOnLockfileChange": true
                        }),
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
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "npm",
                            "dedupeOnLockfileChange": true
                        }),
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
                                "--omit=dev",
                                "--workspace",
                                "foo",
                                "--workspace",
                                "@scope/bar",
                                "--include-workspace-root"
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "npm");
                    json!({ "installArgs": ["-a", "b", "--c"]})
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "npm",
                            "dedupeOnLockfileChange": true
                        }),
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
                        ExecCommandInput::new("npm", ["dedupe", "-a", "b", "--c"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn leaves_the_root_package_out_of_focused_installs() {
                let sandbox = create_empty_moon_sandbox();
                sandbox.create_file("package.json", r#"{ "name": "root" }"#);

                let plugin = sandbox.create_toolchain("javascript").await;

                // Only the root
                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "packageManager": "npm" }),
                        packages: vec!["root".into()],
                        production: true,
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("npm", ["install", "--omit=dev"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );

                // The root and a member
                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({ "packageManager": "npm" }),
                        packages: vec!["root".into(), "a".into()],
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
                                "--omit=dev",
                                "--workspace",
                                "a",
                                "--include-workspace-root"
                            ]
                        )
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn switches_to_ci_in_ci() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox
                    .create_toolchain_with_config("javascript", |cfg| {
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
                        toolchain_config: json!({
                            "packageManager": "npm",
                        }),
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
                        toolchain_config: json!({
                            "packageManager": "npm",
                        }),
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
            async fn default_commands() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                            "dedupeOnLockfileChange": true
                        }),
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
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                            "dedupeOnLockfileChange": true
                        }),
                        packages: vec!["foo".into(), "@scope/bar".into()],
                        production: true,
                        ..Default::default()
                    })
                    .await;

                let mut command = ExecCommandInput::new(
                    "nub",
                    [
                        "install",
                        "--prod",
                        "--filter-prod",
                        "foo...",
                        "--filter-prod",
                        "@scope/bar...",
                    ],
                )
                .cwd(plugin.plugin.to_virtual_path(sandbox.path()));

                // A project-local store, as Docker images don't have the machine's
                command.env.insert(
                    "npm_config_enable_global_virtual_store".into(),
                    "false".into(),
                );

                assert_eq!(output.install_command.unwrap(), ExecCommand::new(command));
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_nub_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "unstable_nub");
                    json!({ "installArgs": ["-a", "b", "--c"]})
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                            "dedupeOnLockfileChange": true
                        }),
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
            async fn freezes_the_lockfile_in_ci() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox
                    .create_toolchain_with_config("javascript", |cfg| {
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
                        toolchain_config: json!({
                            "packageManager": "nub",
                        }),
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
                        toolchain_config: json!({
                            "packageManager": "nub",
                        }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("nub", ["install", "--frozen-lockfile"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );

                // Production installs too
                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                        }),
                        production: true,
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap().command.args,
                    ["install", "--frozen-lockfile", "--prod"]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn doesnt_freeze_the_lockfile_against_install_args() {
                let mut sandbox = create_empty_moon_sandbox();
                sandbox.create_file("nub.lock", "");

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "unstable_nub");
                    json!({ "installArgs": ["--no-frozen-lockfile"]})
                });

                let plugin = sandbox
                    .create_toolchain_with_config("javascript", |cfg| {
                        cfg.host_environment(HostEnvironment {
                            ci: true,
                            ..Default::default()
                        });
                    })
                    .await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                        }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap().command.args,
                    ["install", "--no-frozen-lockfile"]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn skips_dedupe_in_yarn_repos() {
                let sandbox = create_empty_moon_sandbox();
                sandbox.create_file("yarn.lock", "");

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                            "dedupeOnLockfileChange": true
                        }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.install_command.is_some());
                assert!(output.dedupe_command.is_none());

                // Unless nub owns it
                sandbox.create_file("package.json", r#"{ "packageManager": "nub@0.11.1" }"#);

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                            "dedupeOnLockfileChange": true
                        }),
                        ..Default::default()
                    })
                    .await;

                assert!(output.dedupe_command.is_some());
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn freezes_the_lockfile_with_other_pm_lock() {
                let sandbox = create_empty_moon_sandbox();
                sandbox.create_file("pnpm-lock.yaml", "");

                let plugin = sandbox
                    .create_toolchain_with_config("javascript", |cfg| {
                        cfg.host_environment(HostEnvironment {
                            ci: true,
                            ..Default::default()
                        });
                    })
                    .await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "nub",
                        }),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.install_command.unwrap(),
                    ExecCommand::new(
                        ExecCommandInput::new("nub", ["install", "--frozen-lockfile"])
                            .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                    )
                );
            }
        }

        mod pnpm {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn default_commands() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "pnpm",
                            "dedupeOnLockfileChange": true
                        }),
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
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "pnpm",
                            "dedupeOnLockfileChange": true
                        }),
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
                                "--config.confirmModulesPurge=false",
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "pnpm");
                    json!({ "installArgs": ["-a", "b", "--c"]})
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "pnpm",
                            "dedupeOnLockfileChange": true
                        }),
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "pnpm");
                    json!({ "version": "6" })
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "pnpm",
                            "dedupeOnLockfileChange": true
                        }),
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

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "pnpm");
                    json!({ "version": "8" })
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "pnpm",
                            "dedupeOnLockfileChange": true,
                        }),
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

            const CLASSIC_LOCK: &str = "# yarn lockfile v1\n";
            const BERRY_LOCK: &str = "__metadata:\n  version: 8\n";
            const ZPM_LOCK: &str = r#"{"__metadata":{"version":10},"entries":{}}"#;

            async fn install(
                yarn_config: serde_json::Value,
                files: &[(&str, &str)],
                ci: bool,
                packages: &[&str],
                production: bool,
            ) -> InstallDependenciesOutput {
                let mut sandbox = create_empty_moon_sandbox();

                for (name, content) in files {
                    sandbox.create_file(name, content);
                }

                sandbox.host_funcs.mock_load_toolchain_config(move |id, _| {
                    assert_eq!(id, "yarn");
                    yarn_config.clone()
                });

                let plugin = sandbox
                    .create_toolchain_with_config("javascript", |cfg| {
                        cfg.host_environment(HostEnvironment {
                            ci,
                            ..Default::default()
                        });
                    })
                    .await;

                plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "yarn",
                            "dedupeOnLockfileChange": true
                        }),
                        packages: packages.iter().map(|name| name.to_string()).collect(),
                        production,
                        ..Default::default()
                    })
                    .await
            }

            fn get_args(command: Option<ExecCommand>) -> Vec<String> {
                let input = command.unwrap().command;

                [input.command].into_iter().chain(input.args).collect()
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn reports_pnp_installs_as_installed() {
                let output = install(json!({}), &[(".pnp.cjs", "")], false, &[], false).await;

                assert_eq!(output.installed, Some(true));

                // Otherwise moon checks for `node_modules`
                let output = install(json!({}), &[], false, &[], false).await;

                assert_eq!(output.installed, None);
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn default_commands() {
                let sandbox = create_empty_moon_sandbox();
                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "yarn",
                            "dedupeOnLockfileChange": true
                        }),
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
                for files in [vec![], vec![("yarn.lock", CLASSIC_LOCK)]] {
                    let output =
                        install(json!({}), &files, false, &["foo", "@scope/bar"], true).await;

                    assert_eq!(
                        get_args(output.install_command),
                        ["yarn", "install", "--production"],
                        "{files:?}"
                    );
                }
            }

            // Yarn 2+ removed `install --production` (YARN.md #4)
            #[tokio::test(flavor = "multi_thread")]
            async fn focuses_workspaces_for_berry() {
                for (config, files) in [
                    (json!({ "version": "4.18.1" }), vec![]),
                    (json!({ "version": "latest" }), vec![]),
                    (json!({ "version": "6.0.0-rc.23" }), vec![]),
                    (json!({}), vec![("yarn.lock", BERRY_LOCK)]),
                    (json!({}), vec![("yarn.lock", ZPM_LOCK)]),
                    (
                        json!({ "version": "3.6.3", "installArgs": ["--inline-builds"] }),
                        vec![(".yarn/plugins/@yarnpkg/plugin-workspace-tools.cjs", "")],
                    ),
                ] {
                    let output =
                        install(config.clone(), &files, false, &["foo", "@scope/bar"], true).await;

                    assert_eq!(
                        get_args(output.install_command),
                        [
                            "yarn",
                            "workspaces",
                            "focus",
                            "foo",
                            "@scope/bar",
                            "--production"
                        ],
                        "{config}"
                    );

                    let output = install(config.clone(), &files, false, &[], true).await;

                    assert_eq!(
                        get_args(output.install_command),
                        ["yarn", "workspaces", "focus", "--all", "--production"],
                        "{config}"
                    );

                    let output = install(config.clone(), &files, false, &["foo"], false).await;

                    assert_eq!(
                        get_args(output.install_command),
                        ["yarn", "workspaces", "focus", "foo"],
                        "{config}"
                    );
                }
            }

            #[tokio::test(flavor = "multi_thread")]
            #[should_panic(expected = "needs the workspace-tools plugin")]
            async fn errors_without_workspace_tools_for_yarn_2_and_3() {
                install(json!({ "version": "3.6.3" }), &[], false, &[], true).await;
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn inherits_args_from_yarn_toolchain() {
                let mut sandbox = create_empty_moon_sandbox();

                sandbox.host_funcs.mock_load_toolchain_config(|id, _| {
                    assert_eq!(id, "yarn");
                    json!({ "installArgs": ["-a", "b", "--c"]})
                });

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .install_dependencies(InstallDependenciesInput {
                        root: VirtualPath::new(sandbox.path()),
                        toolchain_config: json!({
                            "packageManager": "yarn",
                            "dedupeOnLockfileChange": true
                        }),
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

            // Yarn 2 to 4 freeze it themselves (YARN.md #9)
            #[tokio::test(flavor = "multi_thread")]
            async fn freezes_the_lockfile_in_ci_for_yarn_1_and_6() {
                for (config, lockfile, expected) in [
                    (json!({}), CLASSIC_LOCK, Some("--frozen-lockfile")),
                    (
                        json!({ "version": "1.22.22" }),
                        CLASSIC_LOCK,
                        Some("--frozen-lockfile"),
                    ),
                    (json!({}), BERRY_LOCK, None),
                    (json!({ "version": "4.18.1" }), BERRY_LOCK, None),
                    (json!({}), ZPM_LOCK, Some("--immutable")),
                    (
                        json!({ "version": "6.0.0-rc.23" }),
                        ZPM_LOCK,
                        Some("--immutable"),
                    ),
                ] {
                    let files = [("yarn.lock", lockfile)];
                    let mut args = vec!["yarn", "install"];
                    args.extend(expected);

                    let output = install(config.clone(), &files, true, &[], false).await;

                    assert_eq!(get_args(output.install_command), args, "{config}");

                    // Not outside CI
                    let output = install(config.clone(), &files, false, &[], false).await;

                    assert_eq!(
                        get_args(output.install_command),
                        ["yarn", "install"],
                        "{config}"
                    );
                }

                // Nothing to freeze without a lockfile
                for version in ["1.22.22", "6.0.0-rc.23"] {
                    let output =
                        install(json!({ "version": version }), &[], true, &[], false).await;

                    assert_eq!(get_args(output.install_command), ["yarn", "install"]);
                }

                // Also for Yarn 1's production installs
                let output = install(
                    json!({ "version": "1.22.22" }),
                    &[("yarn.lock", CLASSIC_LOCK)],
                    true,
                    &[],
                    true,
                )
                .await;

                assert_eq!(
                    get_args(output.install_command),
                    ["yarn", "install", "--production", "--frozen-lockfile"]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn doesnt_freeze_the_lockfile_against_install_args() {
                for (version, lockfile, arg) in [
                    ("1.22.22", CLASSIC_LOCK, "--pure-lockfile"),
                    ("6.0.0-rc.23", ZPM_LOCK, "--no-immutable"),
                ] {
                    let output = install(
                        json!({ "version": version, "installArgs": [arg] }),
                        &[("yarn.lock", lockfile)],
                        true,
                        &[],
                        false,
                    )
                    .await;

                    assert_eq!(get_args(output.install_command), ["yarn", "install", arg]);
                }
            }

            // Yarn 1 fails `yarn dedupe` (YARN.md #3)
            #[tokio::test(flavor = "multi_thread")]
            async fn legacy_dedupe_for_yarn_1() {
                for (config, files) in [
                    (json!({ "version": "1" }), vec![]),
                    (json!({ "version": "classic" }), vec![]),
                    (json!({}), vec![]),
                    (json!({}), vec![("yarn.lock", CLASSIC_LOCK)]),
                ] {
                    let output = install(config.clone(), &files, false, &[], false).await;

                    assert_eq!(
                        get_args(output.dedupe_command),
                        [
                            "npx",
                            "--quiet",
                            "--package",
                            "yarn-deduplicate",
                            "--",
                            "yarn-deduplicate",
                            "yarn.lock"
                        ],
                        "{config}"
                    );
                }
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn modern_dedupe_for_newer_versions() {
                for (config, files) in [
                    (json!({ "version": "2" }), vec![]),
                    (json!({ "version": "6.0.0-rc.23" }), vec![]),
                    (json!({ "version": "latest" }), vec![]),
                    (json!({}), vec![("yarn.lock", BERRY_LOCK)]),
                    (json!({}), vec![("yarn.lock", ZPM_LOCK)]),
                ] {
                    let output = install(config.clone(), &files, false, &[], false).await;

                    assert_eq!(
                        get_args(output.dedupe_command),
                        ["yarn", "dedupe"],
                        "{config}"
                    );
                }
            }
        }
    }

    mod parse_manifest {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_a_manifest_that_cant_be_parsed() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("package.json", r#"{"#);

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package.json")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output, ParseManifestOutput::default());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_workspace() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package.json")),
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
                        ManifestDependency::Version(UnresolvedVersionSpec::parse("1.2.3").unwrap())
                    ),
                    (
                        "b".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("^4.5.6").unwrap()
                        ),
                    ),
                    (
                        "c".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("~7.8.9").unwrap()
                        ),
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_package() {
            let sandbox = create_moon_sandbox("files");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package/package.json")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.version.unwrap(), Version::parse("1.0.0").unwrap());
            assert!(output.publishable);

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "a".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse("1.2.3").unwrap())
                    ),
                    (
                        "e".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("=7.8.9").unwrap()
                        ),
                    )
                ])
            );

            assert_eq!(
                output.dev_dependencies,
                BTreeMap::from_iter([
                    (
                        "b".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("^4.5.6").unwrap()
                        ),
                    ),
                    ("f".into(), ManifestDependency::path("../other".into()))
                ])
            );

            assert_eq!(
                output.build_dependencies,
                BTreeMap::from_iter([(
                    "c".into(),
                    ManifestDependency::Version(UnresolvedVersionSpec::parse("*").unwrap())
                )])
            );

            assert_eq!(
                output.peer_dependencies,
                BTreeMap::from_iter([(
                    "d".into(),
                    ManifestDependency::Version(UnresolvedVersionSpec::parse(">=1").unwrap())
                )])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_catalogs() {
            let sandbox = create_moon_sandbox("catalogs");
            let plugin = sandbox.create_toolchain("javascript").await;

            // This must be ran to extract the catalogs
            plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package")),
                    toolchain_config: json!({
                        "packageManager": "npm"
                    }),
                    ..Default::default()
                })
                .await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package/package.json")),
                    root: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "react".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse(">=19").unwrap())
                    ),
                    (
                        "react-legacy".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("^18.1.0").unwrap()
                        ),
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_catalogs_pnpm() {
            let sandbox = create_moon_sandbox("catalogs");
            let plugin = sandbox.create_toolchain("javascript").await;

            // This must be ran to extract the catalogs
            plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package")),
                    toolchain_config: json!({
                        "packageManager": "pnpm"
                    }),
                    ..Default::default()
                })
                .await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package/package.json")),
                    root: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "react".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse(">=19").unwrap())
                    ),
                    (
                        "react-legacy".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("^18.1.0").unwrap()
                        ),
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_the_default_catalog_named_default_pnpm() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("package.json", r#"{ "name": "root" }"#);
            sandbox.create_file(
                "pnpm-workspace.yaml",
                "packages:\n  - '*'\ncatalogs:\n  default:\n    react: '>=19'\n    react-dom: '>=19'\n",
            );
            sandbox.create_file(
                "package/package.json",
                json!({
                    "name": "package",
                    "dependencies": { "react": "catalog:", "react-dom": "catalog:default" }
                })
                .to_string(),
            );

            let plugin = sandbox.create_toolchain("javascript").await;

            plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package")),
                    toolchain_config: json!({ "packageManager": "pnpm" }),
                    ..Default::default()
                })
                .await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package/package.json")),
                    root: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "react".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse(">=19").unwrap())
                    ),
                    (
                        "react-dom".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse(">=19").unwrap())
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_catalogs_yarn() {
            // `.yarnrc.yml`'s catalogs, not `package.json`'s
            let sandbox = create_moon_sandbox("catalogs");
            let plugin = sandbox.create_toolchain("javascript").await;

            // This must be ran to extract the catalogs
            plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package")),
                    toolchain_config: json!({
                        "packageManager": "yarn"
                    }),
                    ..Default::default()
                })
                .await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package/package.json")),
                    root: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "react".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("^19.2.0").unwrap()
                        )
                    ),
                    (
                        "react-legacy".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("~18.3.0").unwrap()
                        ),
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn supports_catalogs_deno() {
            let sandbox = create_moon_sandbox("catalogs");
            let plugin = sandbox.create_toolchain("javascript").await;

            // This must be ran to extract the catalogs
            plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package")),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package/package.json")),
                    root: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "react".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse(">=19").unwrap())
                    ),
                    (
                        "react-legacy".into(),
                        ManifestDependency::Version(
                            UnresolvedVersionSpec::parse("^18.1.0").unwrap()
                        ),
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn prefers_package_json_catalogs_for_deno() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "deno.json",
                r#"{ "workspace": ["a"], "catalog": { "ms": "^1.0.0" } }"#,
            );
            sandbox.create_file("package.json", r#"{ "catalog": { "ms": "^2.0.0" } }"#);
            sandbox.create_file(
                "a/package.json",
                r#"{ "dependencies": { "ms": "catalog:" } }"#,
            );

            let plugin = sandbox.create_toolchain("javascript").await;

            // This must be ran to extract the catalogs
            plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("a")),
                    toolchain_config: json!({
                        "packageManager": "deno"
                    }),
                    ..Default::default()
                })
                .await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("a/package.json")),
                    root: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([(
                    "ms".into(),
                    ManifestDependency::Version(UnresolvedVersionSpec::parse("^2.0.0").unwrap())
                )])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn hashes_aliases_tags_paths_and_workspace_ranges() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "package.json",
                json!({
                    "dependencies": {
                        "sw": "npm:string-width@^4.2.0",
                        "path": "jsr:@std/path@^1.0.0",
                        "bare": "npm:left-pad",
                        "local": "../local",
                        "tag": "latest",
                        "ws": "workspace:^1",
                        "ws-range": "workspace:>=1 <2"
                    }
                })
                .to_string(),
            );

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("package.json")),
                    ..Default::default()
                })
                .await;

            let version = |value: &str| {
                ManifestDependency::Version(UnresolvedVersionSpec::parse(value).unwrap())
            };

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    ("bare".into(), version("*")),
                    ("local".into(), ManifestDependency::path("../local".into())),
                    ("path".into(), version("^1.0.0")),
                    ("sw".into(), version("^4.2.0")),
                    ("tag".into(), version("*")),
                    ("ws".into(), version("^1")),
                    ("ws-range".into(), version(">=1 <2")),
                ])
            );
        }
    }

    mod parse_lock {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_a_lockfile_that_cant_be_parsed() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "package-lock.json",
                r#"{"lockfileVersion": 3, "packages": {"node_modules/ms": "#,
            );

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("package-lock.json")),
                    ..Default::default()
                })
                .await;

            assert!(output.dependencies.is_empty());
        }

        async fn parse_npm_lock(content: &str) -> BTreeMap<String, Vec<LockDependency>> {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("package-lock.json", content);

            let plugin = sandbox.create_toolchain("javascript").await;

            plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("package-lock.json")),
                    ..Default::default()
                })
                .await
                .dependencies
        }

        fn locked(versions: &[&str]) -> Vec<LockDependency> {
            versions
                .iter()
                .map(|version| LockDependency {
                    version: Some(VersionSpec::parse(version).unwrap()),
                    ..Default::default()
                })
                .collect()
        }

        // npm 12 leaves out the top-level `name`
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_npm_without_a_name() {
            let deps = parse_npm_lock(
                r#"{"lockfileVersion": 4, "packages": {"node_modules/ms": {"version": "2.1.3"}}}"#,
            )
            .await;

            assert_eq!(
                deps,
                BTreeMap::from_iter([("ms".into(), locked(&["2.1.3"]))])
            );
        }

        // Manifests declare the alias, not the package's real name
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_npm_aliases() {
            let deps = parse_npm_lock(
                r#"{
  "lockfileVersion": 3,
  "packages": {
    "node_modules/@scope/alias": { "name": "is-odd", "version": "3.0.1" },
    "node_modules/alias": { "name": "is-number", "version": "7.0.0" }
  }
}"#,
            )
            .await;

            assert_eq!(
                deps,
                BTreeMap::from_iter([
                    ("@scope/alias".into(), locked(&["3.0.1"])),
                    ("alias".into(), locked(&["7.0.0"])),
                ])
            );
        }

        // moon uses the first version that satisfies a range
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_npm_hoisted_before_nested() {
            for content in [
                r#"{
  "lockfileVersion": 3,
  "packages": {
    "apps/app/node_modules/b": { "version": "3.0.0" },
    "node_modules/a": { "version": "1.0.0" },
    "node_modules/a/node_modules/b": { "version": "1.0.0" },
    "node_modules/b": { "version": "2.0.0" }
  }
}"#,
                r#"{
  "lockfileVersion": 1,
  "dependencies": {
    "a": {
      "version": "1.0.0",
      "dependencies": {
        "b": { "version": "3.0.0", "dependencies": { "b": { "version": "1.0.0" } } }
      }
    },
    "b": { "version": "2.0.0" }
  }
}"#,
            ] {
                let deps = parse_npm_lock(content).await;

                assert_eq!(
                    deps,
                    BTreeMap::from_iter([
                        ("a".into(), locked(&["1.0.0"])),
                        ("b".into(), locked(&["2.0.0", "3.0.0", "1.0.0"])),
                    ])
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_the_npm_root_package() {
            let deps = parse_npm_lock(
                r#"{
  "name": "root",
  "lockfileVersion": 3,
  "packages": {
    "": { "name": "root", "version": "1.0.0" },
    "node_modules/ms": { "version": "2.1.3" }
  }
}"#,
            )
            .await;

            assert_eq!(
                deps,
                BTreeMap::from_iter([("ms".into(), locked(&["2.1.3"]))])
            );
        }

        fn create_lockfile_sandbox(pm: &str) -> MoonWasmSandbox {
            let sandbox = create_moon_sandbox("deps");
            let lockfiles = create_moon_sandbox("lockfiles");

            fs::copy_dir_all(lockfiles.path().join(pm), sandbox.path()).unwrap();

            sandbox
        }

        fn expected_base_dependencies() -> BTreeMap<String, Vec<LockDependency>> {
            BTreeMap::from_iter([
                (
                    "csstype".into(),
                    vec![LockDependency {
                        hash: Some(
                            "sha512-M1uQkMl8rQK/szD0LNhtqxIPLpimGm8sOBwU7lLnCpSbTyY3yeU1Vc7l4KT5zT4s/yOxHH5O7tIuuLOCnLADRw=="
                                .into()
                        ),
                        version: Some(VersionSpec::parse("3.1.3").unwrap()),
                        ..Default::default()
                    }]
                ),
                (
                    "react".into(),
                    vec![LockDependency {
                        hash: Some(
                            "sha512-w8nqGImo45dmMIfljjMwOGtbmC/mk4CMYhWIicdSflH91J9TyCyczcPFXJzrZ/ZXcgGRFeP6BU0BEJTw6tZdfQ=="
                                .into()
                        ),
                        version: Some(VersionSpec::parse("19.1.1").unwrap()),
                        ..Default::default()
                    }]
                ),
                (
                    "seroval".into(),
                    vec![LockDependency {
                        hash: Some(
                            "sha512-RbcPH1n5cfwKrru7v7+zrZvjLurgHhGyso3HTyGtRivGWgYjbOmGuivCQaORNELjNONoK35nj28EoWul9sb1zQ=="
                                .into()
                        ),
                        version: Some(VersionSpec::parse("1.3.2").unwrap()),
                        ..Default::default()
                    }]
                ),
                (
                    "seroval-plugins".into(),
                    vec![LockDependency {
                        hash: Some(
                            "sha512-0QvCV2lM3aj/U3YozDiVwx9zpH0q8A60CTWIv4Jszj/givcudPb48B+rkU5D51NJ0pTpweGMttHjboPa9/zoIQ=="
                                .into()
                        ),
                        version: Some(VersionSpec::parse("1.3.2").unwrap()),
                        ..Default::default()
                    }]
                ),
                (
                    "solid-js".into(),
                    vec![LockDependency {
                        hash: Some(
                            "sha512-A0ZBPJQldAeGCTW0YRYJmt7RCeh5rbFfPZ2aOttgYnctHE7HgKeHCBB/PVc2P7eOfmNXqMFFFoYYdm3S4dcbkA=="
                                .into()
                        ),
                        version: Some(VersionSpec::parse("1.9.9").unwrap()),
                        ..Default::default()
                    }]
                ),
                (
                    "typescript".into(),
                    vec![LockDependency {
                        hash: Some(
                            "sha512-CWBzXQrc/qOkhidw1OzBTQuYRbfyxDXJMVJ1XNwUHGROVmuaeiEm3OslpZ1RV96d7SKKjZKrSJu3+t/xlw3R9A=="
                                .into()
                        ),
                        version: Some(VersionSpec::parse("5.9.2").unwrap()),
                        ..Default::default()
                    }]
                ),
            ])
        }

        fn expected_dependencies() -> BTreeMap<String, Vec<LockDependency>> {
            let mut map = BTreeMap::from_iter([
                (
                    "a".into(),
                    vec![LockDependency {
                        version: Some(VersionSpec::parse("1.0.0").unwrap()),
                        ..Default::default()
                    }],
                ),
                (
                    "b".into(),
                    vec![LockDependency {
                        version: Some(VersionSpec::parse("2.0.0").unwrap()),
                        ..Default::default()
                    }],
                ),
                (
                    "c".into(),
                    vec![LockDependency {
                        version: Some(VersionSpec::parse("3.0.0").unwrap()),
                        ..Default::default()
                    }],
                ),
            ]);
            map.extend(expected_base_dependencies());
            map
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_bun() {
            let sandbox = create_lockfile_sandbox("bun");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("bun.lock")),
                    ..Default::default()
                })
                .await;

            // GitHub dependencies only exist in the bun lockfile fixture:
            // with package metadata + integrity, and without either
            // (the bun tag is not an integrity hash)
            let mut expected = expected_dependencies();
            expected.insert(
                "@portkey-ai/gateway".into(),
                vec![LockDependency {
                    hash: Some(
                        "sha512-71lqRjKGGxMSs4l6DdrzXHkGvitFdCsWxLbxYVfbYDTfhqOL0dJbmqjyrKObjSTbQqCXTh2XZQeI2Un0FN7pig=="
                            .into()
                    ),
                    ..Default::default()
                }],
            );
            expected.insert("uWebSockets.js".into(), vec![LockDependency::default()]);

            assert_eq!(output.dependencies, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_bun_classic() {
            // Reading `bun.lockb` runs `bun`, which may not be installed
            #[allow(clippy::disallowed_methods)] // Runs natively, on the host
            let Ok(result) = std::process::Command::new("bun").arg("--version").output() else {
                return;
            };

            if !result.status.success() {
                return;
            }

            // A proto shim, like CI's, can't detect a version in the sandbox,
            // so pin it there
            let version = String::from_utf8_lossy(&result.stdout).trim().to_owned();
            let sandbox = create_lockfile_sandbox("bun-classic");

            sandbox.create_file(".prototools", format!("bun = \"{version}\""));

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("bun.lockb")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.dependencies, expected_base_dependencies());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_a_bun_lockb_that_bun_cant_read() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("bun.lockb", "not a lockfile");

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("bun.lockb")),
                    ..Default::default()
                })
                .await;

            assert!(output.dependencies.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_deno() {
            let sandbox = create_lockfile_sandbox("deno");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("deno.lock")),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "jsr:@astral/astral".into(),
                        vec![LockDependency {
                            hash: Some(
                                "d6a4628313d8be99aac0f51005c1dc090fa3b4c6b5c8335c26a52d4842aa1276"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("0.5.3").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "jsr:@zip-js/zip-js".into(),
                        vec![LockDependency {
                            hash: Some(
                                "14c123f0e534377a6f47c5ba5293bb6c0f3e72e78c6a687108011605420a4867"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("2.7.73").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "@babel/core".into(),
                        vec![LockDependency {
                            hash: Some(
                                "sha512-yDBHV9kQNcr2/sUr9jghVyz9C3Y5G2zUM2H2lo+9mKv4sFgbA8s8Z9t8D1jiTkGoO/NoIfKMyKWr4s6CN23ZwQ=="
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("7.28.3").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "@babel/preset-react".into(),
                        vec![LockDependency {
                            hash: Some(
                                "sha512-oJHWh2gLhU9dW9HHr42q0cI0/iHHXTLGe39qvpAZZzagHy0MzYLCnCVV0symeRvzmjHyVU7mw2K06E6u/JwbhA=="
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("7.27.1").unwrap()),
                            ..Default::default()
                        }]
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_npm() {
            let sandbox = create_lockfile_sandbox("npm");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("package-lock.json")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.dependencies, expected_dependencies());
        }

        // `nub.lock` uses the pnpm lockfile format
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_nub() {
            let sandbox = create_lockfile_sandbox("nub");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("nub.lock")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.dependencies, expected_base_dependencies());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_pnpm() {
            let sandbox = create_lockfile_sandbox("pnpm");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("pnpm-lock.yaml")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.dependencies, expected_base_dependencies());
        }

        // pnpm 8's keys start with `/`
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_pnpm_v6() {
            let sandbox = create_lockfile_sandbox("pnpm-v6");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("pnpm-lock.yaml")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.dependencies, expected_base_dependencies());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn hashes_pnpm_patches() {
            // `nub.lock` uses the same format
            for lock_name in ["pnpm-lock.yaml", "nub.lock"] {
                let sandbox = create_empty_moon_sandbox();
                sandbox.create_file(
                    lock_name,
                    r#"lockfileVersion: '9.0'

patchedDependencies:
  is-number@7.0.0:
    hash: 0a2bcd01
    path: patches/is-number@7.0.0.patch

packages:

  is-number@7.0.0:
    resolution: {integrity: sha512-isnumber==}

  is-odd@3.0.1:
    resolution: {integrity: sha512-isodd==}

snapshots:

  is-number@7.0.0(patch_hash=0a2bcd01): {}

  is-odd@3.0.1: {}
"#,
                );

                let plugin = sandbox.create_toolchain("javascript").await;

                let output = plugin
                    .parse_lock(ParseLockInput {
                        path: VirtualPath::new(sandbox.path().join(lock_name)),
                        ..Default::default()
                    })
                    .await;

                assert_eq!(
                    output.dependencies["is-number"][0].hash.as_deref(),
                    Some("sha512-isnumber==+patch.0a2bcd01"),
                    "{lock_name}"
                );
                assert_eq!(
                    output.dependencies["is-odd"][0].hash.as_deref(),
                    Some("sha512-isodd=="),
                    "{lock_name}"
                );
            }
        }

        // pnpm 12's experimental `lockfile.format: v13`
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_pnpm_v13_integrities() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "pnpm-lock.yaml",
                "{\n\tlockfileVersion: '13.0',\n\tpackages: {\n\t\t'react@18.3.1': {\n\t\t\tintegrity: 'sha512-react==',\n\t\t},\n\t},\n}\n",
            );

            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("pnpm-lock.yaml")),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies["react"],
                [LockDependency {
                    hash: Some("sha512-react==".into()),
                    version: Some(VersionSpec::parse("18.3.1").unwrap()),
                    ..Default::default()
                }]
            );
        }

        // pnpm v10 with `managePackageManagerVersions` writes a multi-document
        // pnpm-lock.yaml (separated by `---`) — one document for the package
        // manager metadata, one for the project lockfile.
        #[tokio::test(flavor = "multi_thread")]
        async fn parses_pnpm_multidoc() {
            let sandbox = create_lockfile_sandbox("pnpm-multidoc");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("pnpm-lock.yaml")),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "pnpm".into(),
                        vec![LockDependency {
                            hash: Some("sha512-pmhash==".into()),
                            version: Some(VersionSpec::parse("10.33.0").unwrap()),
                            ..Default::default()
                        }],
                    ),
                    (
                        "typescript".into(),
                        vec![LockDependency {
                            hash: Some(
                                "sha512-CWBzXQrc/qOkhidw1OzBTQuYRbfyxDXJMVJ1XNwUHGROVmuaeiEm3OslpZ1RV96d7SKKjZKrSJu3+t/xlw3R9A=="
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("5.9.2").unwrap()),
                            ..Default::default()
                        }],
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_yarn() {
            let sandbox = create_lockfile_sandbox("yarn");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("yarn.lock")),
                    ..Default::default()
                })
                .await;

            // Yarn has different integrities than other package managers...
            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "csstype".into(),
                        vec![LockDependency {
                            hash: Some(
                                "10c0/80c089d6f7e0c5b2bd83cf0539ab41474198579584fa10d86d0cafe0642202343cbc119e076a0b1aece191989477081415d66c9fefbf3c957fc2fc4b7009f248"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("3.1.3").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "react".into(),
                        vec![LockDependency {
                            hash: Some(
                                "10c0/8c9769a2dfd02e603af6445058325e6c8a24b47b185d0e461f66a6454765ddcaecb3f0a90184836c68bb509f3c38248359edbc42f0d07c23eb500a5c30c87b4e"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("19.1.1").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "seroval".into(),
                        vec![LockDependency {
                            hash: Some(
                                "10c0/19e74825643786d22e5c58054bd28065238de0156545afba82f9a7d3ee70ea4f0249b427f317bc6bf983849dde8e4190264728d90c84620aa163bfbc5971f1bc"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("1.3.2").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "seroval-plugins".into(),
                        vec![LockDependency {
                            hash: Some(
                                "10c0/67b108b3cbc189acca445b512ebd77e11b55c6aa3d1610c3a0b4822b63e5c6d0a4426ac6e50574772cc743257f0a16a8a4d12e5e4f28a2da8e1f583b00a27bbe"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("1.3.2").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "solid-js".into(),
                        vec![LockDependency {
                            hash: Some(
                                "10c0/bd3fda22b66c4955bb4f29236b622dcfb11b7f37ec7fa974f366292bef1076750fade2e656d584cd977f50354b23cfca4026e8ae5153e991c8c112b15b21c9e3"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("1.9.9").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "typescript".into(),
                        vec![LockDependency {
                            hash: Some(
                                "10c0/cd635d50f02d6cf98ed42de2f76289701c1ec587a363369255f01ed15aaf22be0813226bff3c53e99d971f9b540e0b3cc7583dbe05faded49b1b0bed2f638a18"
                                    .into()
                            ),
                            version: Some(VersionSpec::parse("5.9.2").unwrap()),
                            ..Default::default()
                        }]
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_yarn_classic() {
            let sandbox = create_lockfile_sandbox("yarn-classic");
            let plugin = sandbox.create_toolchain("javascript").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("yarn.lock")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.dependencies, expected_base_dependencies());
        }
    }
}

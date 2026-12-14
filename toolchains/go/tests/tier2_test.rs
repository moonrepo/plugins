use moon_common::Id;
use moon_config::DependencyScope;
use moon_pdk_api::*;
use moon_pdk_test_utils::{create_empty_moon_sandbox, create_moon_sandbox};
use serde_json::json;
use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};

mod go_toolchain_tier2 {
    use super::*;

    mod extend_project_graph {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn loads_for_all_sources() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("go").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());
            input.project_sources.insert(Id::raw("b"), "b".into());
            input.project_sources.insert(Id::raw("c"), "c".into());

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects,
                BTreeMap::from_iter([
                    (
                        Id::raw("a"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/a".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("b"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/b".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        // `c` requires the sibling modules in its `go.mod`
                        // but has no source importing them; a require without
                        // a real import is not a relationship.
                        Id::raw("c"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/c".into()),
                            ..Default::default()
                        }
                    ),
                ])
            );

            // Each backing `go.mod`, plus a sibling `go.sum` when one exists:
            // only `c` has dependencies, so only `c` carries a `go.sum`.
            assert_eq!(
                output.input_files,
                [
                    VirtualPath::new("/workspace/a/go.mod"),
                    VirtualPath::new("/workspace/b/go.mod"),
                    VirtualPath::new("/workspace/c/go.mod"),
                    VirtualPath::new("/workspace/c/go.sum"),
                ]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn ignores_projects_not_in_sources() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("go").await;

            let mut input = ExtendProjectGraphInput::default();
            input.project_sources.insert(Id::raw("a"), "a".into());

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects,
                BTreeMap::from_iter([(
                    Id::raw("a"),
                    ExtendProjectOutput {
                        alias: Some("example.com/org/a".into()),
                        ..Default::default()
                    }
                ),])
            );

            assert_eq!(
                output.input_files,
                [VirtualPath::new("/workspace/a/go.mod")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_projects_without_a_manifest() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("go").await;

            let mut input = ExtendProjectGraphInput::default();
            input
                .project_sources
                .insert(Id::raw("no-mod"), "no-mod".into());

            let output = plugin.extend_project_graph(input).await;

            assert!(output.extended_projects.is_empty());
            assert!(output.input_files.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn appends_major_version_folder_to_module() {
            let sandbox = create_moon_sandbox("projects-versioned");
            let plugin = sandbox.create_toolchain("go").await;

            let mut input = ExtendProjectGraphInput::default();
            input
                .project_sources
                .insert(Id::raw("consumer"), "consumer".into());
            input.project_sources.insert(Id::raw("mod"), "mod".into());
            input
                .project_sources
                .insert(Id::raw("mod-v2"), "mod/v2".into());
            input
                .project_sources
                .insert(Id::raw("suffixed"), "suffixed/v3".into());

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects,
                BTreeMap::from_iter([
                    (
                        // `consumer` requires the versioned modules in its
                        // `go.mod` but has no source importing them, so no
                        // relationships are created; the version-suffixed
                        // aliases below still resolve.
                        Id::raw("consumer"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/consumer".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("mod"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/mod".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("mod-v2"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/mod/v2".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("suffixed"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/suffixed/v3".into()),
                            ..Default::default()
                        }
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn resolves_deps_through_replace_directives() {
            let sandbox = create_moon_sandbox("projects-versioned");
            let plugin = sandbox.create_toolchain("go").await;

            let mut input = ExtendProjectGraphInput::default();
            input
                .project_sources
                .insert(Id::raw("arbitrary"), "arbitrary".into());
            input.project_sources.insert(Id::raw("mod"), "mod".into());
            input
                .project_sources
                .insert(Id::raw("replacer"), "replacer".into());

            let output = plugin.extend_project_graph(input).await;

            assert_eq!(
                output.extended_projects,
                BTreeMap::from_iter([
                    (
                        Id::raw("arbitrary"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/whatever".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("mod"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/mod".into()),
                            ..Default::default()
                        }
                    ),
                    (
                        Id::raw("replacer"),
                        ExtendProjectOutput {
                            alias: Some("example.com/org/replacer".into()),
                            // The `mod` require is replaced with an external
                            // module, and `outside` escapes the workspace, so
                            // neither creates a relationship
                            dependencies: vec![ProjectDependency {
                                id: Id::raw("arbitrary"),
                                scope: DependencyScope::Production,
                                via: Some("module example.com/org/renamed".into()),
                            }],
                            ..Default::default()
                        }
                    ),
                ])
            );
        }

        mod go_list {
            use super::*;

            #[tokio::test(flavor = "multi_thread")]
            async fn infers_relations_for_sources() {
                let sandbox = create_moon_sandbox("projects-workspace");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "a".into());
                input.project_sources.insert(Id::raw("b"), "b".into());
                input.project_sources.insert(Id::raw("c"), "c".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                assert_eq!(
                    output.extended_projects,
                    BTreeMap::from_iter([
                        (
                            Id::raw("a"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org/a".into()),
                                ..Default::default()
                            }
                        ),
                        (
                            Id::raw("b"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org/b".into()),
                                ..Default::default()
                            }
                        ),
                        (
                            Id::raw("c"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org/c".into()),
                                dependencies: vec![
                                    ProjectDependency {
                                        id: Id::raw("a"),
                                        scope: DependencyScope::Production,
                                        via: Some("package example.com/org/a".into()),
                                    },
                                    ProjectDependency {
                                        id: Id::raw("b"),
                                        scope: DependencyScope::Production,
                                        via: Some("package example.com/org/b".into()),
                                    }
                                ],
                                ..Default::default()
                            }
                        ),
                    ])
                );

                // The Go files that imports were read from, so that a new
                // import refreshes the cached graph
                assert_eq!(
                    output.input_files,
                    [
                        VirtualPath::new("/workspace/a/go.mod"),
                        VirtualPath::new("/workspace/b/go.mod"),
                        VirtualPath::new("/workspace/c/go.mod"),
                        VirtualPath::new("/workspace/a/lib.go"),
                        VirtualPath::new("/workspace/a/pkg/pkg.go"),
                        VirtualPath::new("/workspace/b/lib.go"),
                        VirtualPath::new("/workspace/c/lib.go"),
                    ]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn distinguishes_major_versioned_modules() {
                let sandbox = create_moon_sandbox("projects-workspace-versioned");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input
                    .project_sources
                    .insert(Id::raw("consumer"), "consumer".into());
                input.project_sources.insert(Id::raw("mod"), "mod".into());
                input
                    .project_sources
                    .insert(Id::raw("mod-v2"), "mod/v2".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                // `example.com/org/mod` prefixes `example.com/org/mod/v2`, so
                // the v2 import must resolve to the v2 project rather than
                // collapsing into the v1 module.
                assert_eq!(
                    output.extended_projects.get(&Id::raw("consumer")),
                    Some(&ExtendProjectOutput {
                        alias: Some("example.com/org/consumer".into()),
                        dependencies: vec![
                            ProjectDependency {
                                id: Id::raw("mod"),
                                scope: DependencyScope::Production,
                                via: Some("package example.com/org/mod".into()),
                            },
                            ProjectDependency {
                                id: Id::raw("mod-v2"),
                                scope: DependencyScope::Production,
                                via: Some("package example.com/org/mod/v2".into()),
                            },
                        ],
                        ..Default::default()
                    })
                );

                assert_eq!(
                    output.extended_projects.get(&Id::raw("mod-v2")),
                    Some(&ExtendProjectOutput {
                        alias: Some("example.com/org/mod/v2".into()),
                        ..Default::default()
                    })
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn infers_relations_within_a_single_module() {
                let sandbox = create_moon_sandbox("projects-single-module");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "apps/a".into());
                input.project_sources.insert(Id::raw("b"), "libs/b".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                // Both projects derive their import path from the root go.mod,
                // so only "a" has anything to output.
                assert_eq!(
                    output.extended_projects,
                    BTreeMap::from_iter([(
                        Id::raw("a"),
                        ExtendProjectOutput {
                            dependencies: vec![ProjectDependency {
                                id: Id::raw("b"),
                                scope: DependencyScope::Production,
                                via: Some("package example.com/org/libs/b".into()),
                            }],
                            ..Default::default()
                        }
                    )])
                );

                assert_eq!(
                    output.input_files,
                    [
                        VirtualPath::new("/workspace/go.mod"),
                        VirtualPath::new("/workspace/apps/a/main.go"),
                        VirtualPath::new("/workspace/apps/a/tool/tool.go"),
                        VirtualPath::new("/workspace/libs/b/lib.go"),
                    ]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn infers_direct_relations_and_test_relations() {
                let sandbox = create_empty_moon_sandbox();
                sandbox.create_file("go.mod", "module example.com/org\n\ngo 1.24\n");
                sandbox.create_file(
                    "apps/a/main.go",
                    "package main\n\nimport \"example.com/org/libs/b\"\n\nfunc main() { b.B() }\n",
                );
                sandbox.create_file(
                    "libs/b/b.go",
                    "package b\n\nimport \"example.com/org/libs/c\"\n\nfunc B() { c.C() }\n",
                );
                sandbox.create_file(
                    "libs/b/b_test.go",
                    "package b_test\n\nimport (\n\t\"testing\"\n\n\t\"example.com/org/libs/b\"\n\t\"example.com/org/libs/d\"\n)\n\nfunc TestB(t *testing.T) { b.B(); d.D() }\n",
                );
                sandbox.create_file("libs/c/c.go", "package c\n\nfunc C() {}\n");
                sandbox.create_file("libs/d/d.go", "package d\n\nfunc D() {}\n");

                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "apps/a".into());
                input.project_sources.insert(Id::raw("b"), "libs/b".into());
                input.project_sources.insert(Id::raw("c"), "libs/c".into());
                input.project_sources.insert(Id::raw("d"), "libs/d".into());
                input.toolchain_config = json!({
                    "inferRelationships": true,
                    "inferRelationshipsFromTests": true
                });

                let output = plugin.extend_project_graph(input).await;

                // Only direct imports: `a` reaches `c` through `b`
                assert_eq!(
                    output.extended_projects[&Id::raw("a")].dependencies,
                    [ProjectDependency {
                        id: Id::raw("b"),
                        scope: DependencyScope::Production,
                        via: Some("package example.com/org/libs/b".into()),
                    }]
                );

                // The external `b_test` package importing `b` is ownership
                assert_eq!(
                    output.extended_projects[&Id::raw("b")].dependencies,
                    [
                        ProjectDependency {
                            id: Id::raw("c"),
                            scope: DependencyScope::Production,
                            via: Some("package example.com/org/libs/c".into()),
                        },
                        ProjectDependency {
                            id: Id::raw("d"),
                            scope: DependencyScope::Development,
                            via: Some("package example.com/org/libs/d".into()),
                        }
                    ]
                );

                assert!(
                    output
                        .input_files
                        .contains(&VirtualPath::new("/workspace/libs/b/b_test.go"))
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn keeps_relations_when_an_import_cant_be_resolved() {
                let sandbox = create_moon_sandbox("projects-single-module");
                sandbox.create_file(
                    "apps/a/missing.go",
                    "package main\n\nimport _ \"example.com/org/libs/missing\"\n",
                );

                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "apps/a".into());
                input.project_sources.insert(Id::raw("b"), "libs/b".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                assert_eq!(
                    output.extended_projects[&Id::raw("a")].dependencies,
                    [ProjectDependency {
                        id: Id::raw("b"),
                        scope: DependencyScope::Production,
                        via: Some("package example.com/org/libs/b".into()),
                    }]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn doesnt_infer_edges_to_nested_projects_it_never_imports() {
                let sandbox = create_moon_sandbox("projects-single-module");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "apps/a".into());
                input.project_sources.insert(Id::raw("b"), "libs/b".into());
                input
                    .project_sources
                    .insert(Id::raw("tool"), "apps/a/tool".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                // `go list -deps ./...` run from `a` enumerates the nested
                // `tool` project's package as a root even though nothing
                // imports it; ownership must not become a dependency edge.
                assert_eq!(
                    output.extended_projects,
                    BTreeMap::from_iter([(
                        Id::raw("a"),
                        ExtendProjectOutput {
                            dependencies: vec![ProjectDependency {
                                id: Id::raw("b"),
                                scope: DependencyScope::Production,
                                via: Some("package example.com/org/libs/b".into()),
                            }],
                            ..Default::default()
                        }
                    )])
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn doesnt_infer_relations_if_config_disabled() {
                let sandbox = create_moon_sandbox("projects-workspace");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "a".into());
                input.project_sources.insert(Id::raw("b"), "b".into());
                input.project_sources.insert(Id::raw("c"), "c".into());
                input.toolchain_config = json!({
                    "inferRelationships": false
                });

                let output = plugin.extend_project_graph(input).await;

                assert_eq!(
                    output.extended_projects,
                    BTreeMap::from_iter([
                        (
                            Id::raw("a"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org/a".into()),
                                ..Default::default()
                            }
                        ),
                        (
                            Id::raw("b"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org/b".into()),
                                ..Default::default()
                            }
                        ),
                        (
                            Id::raw("c"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org/c".into()),
                                ..Default::default()
                            }
                        ),
                    ])
                );

                assert_eq!(
                    output.input_files,
                    [
                        VirtualPath::new("/workspace/a/go.mod"),
                        VirtualPath::new("/workspace/b/go.mod"),
                        VirtualPath::new("/workspace/c/go.mod"),
                    ]
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn infers_relations_from_subpackages() {
                let sandbox = create_moon_sandbox("projects-workspace");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "a".into());
                input.project_sources.insert(Id::raw("d"), "d".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                // `d` only imports `a` from its internal/ subpackage, so it can
                // only be inferred when scanning all packages via `./...`.
                assert_eq!(
                    output.extended_projects.get(&Id::raw("d")),
                    Some(&ExtendProjectOutput {
                        alias: Some("example.com/org/d".into()),
                        dependencies: vec![ProjectDependency {
                            id: Id::raw("a"),
                            scope: DependencyScope::Production,
                            via: Some("package example.com/org/a".into()),
                        }],
                        ..Default::default()
                    })
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn infers_relations_through_sibling_subpackage() {
                let sandbox = create_moon_sandbox("projects-workspace");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "a".into());
                input.project_sources.insert(Id::raw("e"), "e".into());
                input.toolchain_config = json!({
                    "inferRelationships": true
                });

                let output = plugin.extend_project_graph(input).await;

                // `e` never imports `example.com/org/a` itself, only the
                // `a/pkg` subpackage, so the dependency relies on prefix
                // matching rather than an exact import path match.
                assert_eq!(
                    output.extended_projects.get(&Id::raw("e")),
                    Some(&ExtendProjectOutput {
                        alias: Some("example.com/org/e".into()),
                        dependencies: vec![ProjectDependency {
                            id: Id::raw("a"),
                            scope: DependencyScope::Production,
                            via: Some("package example.com/org/a/pkg".into()),
                        }],
                        ..Default::default()
                    })
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn doesnt_infer_subpackage_relations_when_scoped_to_root() {
                let sandbox = create_moon_sandbox("projects-workspace");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                input.project_sources.insert(Id::raw("a"), "a".into());
                input.project_sources.insert(Id::raw("d"), "d".into());
                input.toolchain_config = json!({
                    "inferRelationships": true,
                    "inferRelationshipsPackages": ["."]
                });

                let output = plugin.extend_project_graph(input).await;

                // Restricting to the root package misses the internal/ import.
                assert_eq!(
                    output.extended_projects.get(&Id::raw("d")),
                    Some(&ExtendProjectOutput {
                        alias: Some("example.com/org/d".into()),
                        ..Default::default()
                    })
                );
            }

            #[tokio::test(flavor = "multi_thread")]
            async fn doesnt_infer_edges_to_root_from_test_binary_pseudo_packages() {
                let sandbox = create_moon_sandbox("projects-single-module");
                let plugin = sandbox.create_toolchain("go").await;

                let mut input = ExtendProjectGraphInput::default();
                // The workspace root owns the module's `go.mod`, so it is
                // itself a project — as in a single-module monorepo whose repo
                // root is a project that everything nests under.
                input.project_sources.insert(Id::raw("root"), ".".into());
                input.project_sources.insert(Id::raw("a"), "apps/a".into());
                input.project_sources.insert(Id::raw("b"), "libs/b".into());
                input.toolchain_config = json!({
                    "inferRelationships": true,
                    "inferRelationshipsFromTests": true
                });

                let output = plugin.extend_project_graph(input).await;

                // `go list -deps -test ./...` emits a synthetic `<pkg>.test`
                // main package for every tested package (here libs/b). Its
                // import path is the package path with a bare `.test` suffix,
                // so it isn't nested under the owning project and slips past
                // ownership filtering — yet it is still prefixed by the root
                // module path. It must be discarded, not resolved to the root
                // project as a phantom development edge (`b -> root`).
                assert_eq!(
                    output.extended_projects,
                    BTreeMap::from_iter([
                        (
                            Id::raw("root"),
                            ExtendProjectOutput {
                                alias: Some("example.com/org".into()),
                                ..Default::default()
                            }
                        ),
                        (
                            Id::raw("a"),
                            ExtendProjectOutput {
                                dependencies: vec![ProjectDependency {
                                    id: Id::raw("b"),
                                    scope: DependencyScope::Production,
                                    via: Some("package example.com/org/libs/b".into()),
                                }],
                                ..Default::default()
                            }
                        ),
                    ])
                );
            }
        }
    }

    mod extend_task_command {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn fallsback_to_go_dir_when_no_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            unsafe {
                env::remove_var("GOBIN");
                env::remove_var("GOPATH");
            }

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "unknown".into(),
                    ..Default::default()
                })
                .await;

            assert!(output.command.is_none());
            assert!(output.args.is_none());
            assert!(output.env.is_empty());
            assert!(output.env_remove.is_empty());
            assert_eq!(
                output.paths,
                [sandbox.path().join(".home").join("go").join("bin")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "unknown".into(),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.paths, [sandbox.path().join(".go/bin")]);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pins_toolchain_when_versioned() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "go".into(),
                    toolchain_config: json!({ "version": "1.26.2" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.env.get("GOTOOLCHAIN").map(String::as_str),
                Some("local")
            );

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "go".into(),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert!(!output.env.contains_key("GOTOOLCHAIN"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_pin_toolchain_when_host_sets_it() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            unsafe { env::set_var("GOTOOLCHAIN", "auto") };

            let output = plugin
                .extend_task_command(ExtendTaskCommandInput {
                    command: "go".into(),
                    toolchain_config: json!({ "version": "1.26.2" }),
                    ..Default::default()
                })
                .await;

            unsafe { env::remove_var("GOTOOLCHAIN") };

            assert!(!output.env.contains_key("GOTOOLCHAIN"));
        }
    }

    mod extend_task_script {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn fallsback_to_go_dir_when_no_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            unsafe {
                env::remove_var("GOBIN");
                env::remove_var("GOPATH");
            }

            let output = plugin
                .extend_task_script(ExtendTaskScriptInput {
                    script: "unknown".into(),
                    ..Default::default()
                })
                .await;

            assert!(output.env.is_empty());
            assert!(output.env_remove.is_empty());
            assert_eq!(
                output.paths,
                [sandbox.path().join(".home").join("go").join("bin")]
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_globals_dir() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .extend_task_script(ExtendTaskScriptInput {
                    script: "unknown".into(),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.paths, [sandbox.path().join(".go/bin")]);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pins_toolchain_when_versioned() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .extend_task_script(ExtendTaskScriptInput {
                    script: "go build".into(),
                    toolchain_config: json!({ "version": "1.26.2" }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.env.get("GOTOOLCHAIN").map(String::as_str),
                Some("local")
            );
        }
    }

    mod locate_dependencies_root {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn returns_nothing_if_nothing_found() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path()),
                    ..Default::default()
                })
                .await;

            assert!(output.members.is_none());
            assert!(output.root.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_without_lock() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package/nested")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["**/*"]);
            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/package"));
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_package_with_lock() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("package-with-sum/nested")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["**/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/package-with-sum")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_workspace() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/modules/a/nested"),
                    ),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.members.unwrap(), ["modules/a"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn ignores_workspace_when_gowork_is_off() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            unsafe { env::set_var("GOWORK", "off") };

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(
                        sandbox.path().join("workspace/modules/a/nested"),
                    ),
                    ..Default::default()
                })
                .await;

            unsafe { env::remove_var("GOWORK") };

            assert_eq!(output.members.unwrap(), ["**/*"]);
            assert_eq!(
                output.root.unwrap(),
                VirtualPath::new("/workspace/workspace/modules/a")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn finds_nested_module_without_lock() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "module example.com/root");
            sandbox.create_file("go.sum", "");
            sandbox.create_file("tools/go.mod", "module example.com/root/tools");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_root(LocateDependenciesRootInput {
                    starting_dir: VirtualPath::new(sandbox.path().join("tools")),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.root.unwrap(), VirtualPath::new("/workspace/tools"));
            assert_eq!(output.members.unwrap(), ["**/*"]);
        }
    }

    mod locate_dependencies_roots {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn locates_each_dir_in_order() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_roots(LocateDependenciesRootsInput {
                    starting_dirs: vec![
                        VirtualPath::new(sandbox.path().join("workspace/modules/a/nested")),
                        VirtualPath::new(sandbox.path()),
                        VirtualPath::new(sandbox.path().join("package-with-sum/nested")),
                    ],
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.roots,
                vec![
                    LocateDependenciesRootOutput {
                        members: Some(vec!["modules/a".into()]),
                        root: Some(VirtualPath::new("/workspace/workspace")),
                    },
                    LocateDependenciesRootOutput::default(),
                    LocateDependenciesRootOutput {
                        members: Some(vec!["**/*".into()]),
                        root: Some(VirtualPath::new("/workspace/package-with-sum")),
                    },
                ]
            );
        }

        // Directories that share a root reuse its cached manifest
        #[tokio::test(flavor = "multi_thread")]
        async fn shares_roots_between_dirs() {
            let sandbox = create_moon_sandbox("locate");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .locate_dependencies_roots(LocateDependenciesRootsInput {
                    starting_dirs: vec![
                        VirtualPath::new(sandbox.path().join("workspace/modules/a/nested")),
                        VirtualPath::new(sandbox.path().join("workspace")),
                        VirtualPath::new(sandbox.path().join("workspace/other")),
                    ],
                    ..Default::default()
                })
                .await;

            let workspace = LocateDependenciesRootOutput {
                members: Some(vec!["modules/a".into()]),
                root: Some(VirtualPath::new("/workspace/workspace")),
            };

            assert_eq!(output.roots, vec![workspace; 3]);
        }
    }

    mod install_dependencies {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_no_files() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({}),
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn sets_install_command_for_go_work_if_enabled() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.work", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "workspaces": true
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "download"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pins_toolchain_when_versioned() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "");
            sandbox.create_file("go.sum", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": true,
                        "version": "1.26.2"
                    }),
                    ..Default::default()
                })
                .await;

            for command in [output.install_command, output.dedupe_command] {
                assert_eq!(
                    command
                        .unwrap()
                        .command
                        .env
                        .get("GOTOOLCHAIN")
                        .map(String::as_str),
                    Some("local")
                );
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn does_nothing_if_vendored() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "");
            sandbox.create_file("go.sum", "");
            sandbox.create_file("vendor/modules.txt", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": true
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn ignores_go_work_when_gowork_is_off() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.work", "");
            sandbox.create_file("go.mod", "");
            sandbox.create_file("go.sum", "");

            let plugin = sandbox.create_toolchain("go").await;

            unsafe { env::set_var("GOWORK", "off") };

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": true
                    }),
                    ..Default::default()
                })
                .await;

            unsafe { env::remove_var("GOWORK") };

            assert!(output.install_command.is_some());
            assert_eq!(
                output.dedupe_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "tidy"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_set_install_command_for_go_work_if_disabled() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.work", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "workspaces": false
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.install_command.is_none());
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn workspaces_take_precedence() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.work", "");
            sandbox.create_file("go.mod", "");
            sandbox.create_file("go.sum", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": true,
                        "workspaces": true
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "download"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn sets_install_command_for_go_mod() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "");

            let plugin = sandbox.create_toolchain("go").await;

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
                    ExecCommandInput::new("go", ["mod", "download"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn sets_dedupe_command_for_go_sum_if_enabled() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "");
            sandbox.create_file("go.sum", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": true
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "download"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert_eq!(
                output.dedupe_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "tidy"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_set_dedupe_command_for_go_sum_if_disabled() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "");
            sandbox.create_file("go.sum", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": false
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "download"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_set_dedupe_command_for_go_sum_if_no_file() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .install_dependencies(InstallDependenciesInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "tidyOnChange": true
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.install_command.unwrap(),
                ExecCommand::new(
                    ExecCommandInput::new("go", ["mod", "download"])
                        .cwd(plugin.plugin.to_virtual_path(sandbox.path()))
                )
            );
            assert!(output.dedupe_command.is_none());
        }
    }

    mod parse_lock {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_go_sum() {
            let sandbox = create_moon_sandbox("sum-files");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("basic.sum")),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "github.com/atotto/clipboard".into(),
                        vec![LockDependency {
                            hash: Some("EH0zSVneZPSuFR11BlR9YppQTVDbh5+16AmcJi4g1z4=".into()),
                            version: Some(VersionSpec::parse("0.1.4").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "github.com/charmbracelet/bubbles".into(),
                        vec![LockDependency {
                            hash: Some("9TdC97SdRVg/1aaXNVWfFH3nnLAwOXr8Fn6u6mfQdFs=".into()),
                            version: Some(VersionSpec::parse("0.21.0").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "github.com/charmbracelet/bubbletea".into(),
                        vec![LockDependency {
                            hash: Some("JAMNLTbqMOhSwoELIr0qyP4VidFq72/6E9j7HHmRKQc=".into()),
                            version: Some(VersionSpec::parse("1.3.5").unwrap()),
                            ..Default::default()
                        }]
                    ),
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_go_work_sum() {
            let sandbox = create_moon_sandbox("work-files");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .parse_lock(ParseLockInput {
                    path: VirtualPath::new(sandbox.path().join("basic.work.sum")),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "github.com/atotto/clipboard".into(),
                        vec![LockDependency {
                            hash: Some("EH0zSVneZPSuFR11BlR9YppQTVDbh5+16AmcJi4g1z4=".into()),
                            version: Some(VersionSpec::parse("0.1.4").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "github.com/charmbracelet/bubbles".into(),
                        vec![LockDependency {
                            hash: Some("9TdC97SdRVg/1aaXNVWfFH3nnLAwOXr8Fn6u6mfQdFs=".into()),
                            version: Some(VersionSpec::parse("0.21.0").unwrap()),
                            ..Default::default()
                        }]
                    ),
                    (
                        "github.com/charmbracelet/bubbletea".into(),
                        vec![LockDependency {
                            hash: Some("JAMNLTbqMOhSwoELIr0qyP4VidFq72/6E9j7HHmRKQc=".into()),
                            version: Some(VersionSpec::parse("1.3.5").unwrap()),
                            ..Default::default()
                        }]
                    ),
                ])
            );
        }
    }

    mod parse_manifest {
        use super::*;

        #[tokio::test(flavor = "multi_thread")]
        async fn parses_package() {
            let sandbox = create_moon_sandbox("projects");
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("c/go.mod")),
                    ..Default::default()
                })
                .await;

            assert!(output.version.is_none());
            assert!(!output.publishable);
            assert!(output.peer_dependencies.is_empty());
            assert!(output.dev_dependencies.is_empty());
            assert!(output.build_dependencies.is_empty());

            assert_eq!(
                output.dependencies,
                BTreeMap::from_iter([
                    (
                        "example.com/org/a".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse("1.2.3").unwrap())
                    ),
                    (
                        "example.com/org/b".into(),
                        ManifestDependency::Version(UnresolvedVersionSpec::parse("4.5.6").unwrap())
                    )
                ])
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_invalid_files() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("testdata/go.mod", "module (\n\trequire {\n");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("testdata/go.mod")),
                    ..Default::default()
                })
                .await;

            assert!(output.dependencies.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn includes_indirect_requires() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "go.mod",
                "module example.com/org/c\n\nrequire (\n\texample.com/org/a v1.2.3\n\texample.com/org/b v4.5.6 // indirect\n)\n",
            );

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .parse_manifest(ParseManifestInput {
                    path: VirtualPath::new(sandbox.path().join("go.mod")),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.dependencies.keys().collect::<Vec<_>>(),
                ["example.com/org/a", "example.com/org/b"]
            );
        }
    }

    mod bins {
        use super::*;

        fn go_install(cwd: VirtualPath, args: &[&str]) -> ExecCommand {
            let mut command = ExecCommandInput::new("go", ["install", "-v"]);
            command.args.extend(args.iter().map(|arg| arg.to_string()));
            command.cwd = Some(cwd);

            ExecCommand::new(command)
                .cache(CacheStrategy::Memory)
                .label(format!("go-bin-{}", args.last().unwrap()))
        }

        fn assert_installs(
            mut commands: Vec<ExecCommand>,
            expected: Vec<ExecCommand>,
            gobin: Option<&Path>,
        ) {
            for command in &mut commands {
                // Compared as paths, as separators are mixed on Windows
                let actual = command.command.env.remove("GOBIN").map(PathBuf::from);

                assert_eq!(actual.as_deref(), gobin);
            }

            assert_eq!(commands, expected);
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn doesnt_add_command_if_empty() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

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
        async fn adds_a_command_per_bin() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;
            let cwd = plugin.plugin.to_virtual_path(sandbox.path());

            // Separate modules that share a path prefix, which Go
            // can't install in the same command
            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            "golang.org/x/tools/gopls@latest",
                            {
                                "bin": "golang.org/x/tools/cmd/goimports@latest"
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_installs(
                output.commands,
                vec![
                    go_install(cwd.clone(), &["golang.org/x/tools/gopls@latest"]),
                    go_install(cwd, &["golang.org/x/tools/cmd/goimports@latest"]),
                ],
                None,
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn passes_versions_and_args() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;
            let cwd = plugin.plugin.to_virtual_path(sandbox.path());

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": [
                            "golang.org/x/tools/gopls@v0.20.0",
                            {
                                "bin": "golang.org/x/tools/cmd/stringer",
                                "args": ["-tags", "netgo"]
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_installs(
                output.commands,
                vec![
                    go_install(cwd.clone(), &["golang.org/x/tools/gopls@v0.20.0"]),
                    go_install(cwd, &["-tags", "netgo", "golang.org/x/tools/cmd/stringer"]),
                ],
                None,
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn pins_toolchain_when_versioned() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    toolchain_config: json!({
                        "bins": ["golang.org/x/tools/gopls"],
                        "version": "1.26.2"
                    }),
                    ..Default::default()
                })
                .await;

            assert_eq!(
                output.commands[0]
                    .command
                    .env
                    .get("GOTOOLCHAIN")
                    .map(String::as_str),
                Some("local")
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_local_bins_when_ci() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox
                .create_toolchain_with_config("go", |config| {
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
                                "bin": "github.com/revel/cmd/revel",
                                "local": true
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        // https://github.com/moonrepo/plugins/issues/137

        #[tokio::test(flavor = "multi_thread")]
        async fn only_installs_missing_bins() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".go/bin/gopls", "");
            sandbox.create_file(".go/bin/gopls.exe", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    toolchain_config: json!({
                        "bins": ["golang.org/x/tools/gopls", "github.com/revel/cmd/revel"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_installs(
                output.commands,
                vec![go_install(
                    plugin.plugin.to_virtual_path(sandbox.path()),
                    &["github.com/revel/cmd/revel"],
                )],
                Some(&sandbox.path().join(".go").join("bin")),
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn adds_no_commands_if_all_bins_installed() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".go/bin/gopls", "");
            sandbox.create_file(".go/bin/gopls.exe", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    toolchain_config: json!({
                        "bins": ["golang.org/x/tools/gopls"]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn checks_exe_name_excluding_major_version_suffix() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".go/bin/revel", "");
            sandbox.create_file(".go/bin/revel.exe", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    toolchain_config: json!({
                        "bins": ["github.com/revel/cmd/revel/v2"]
                    }),
                    ..Default::default()
                })
                .await;

            assert!(output.commands.is_empty());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn always_installs_versioned_bins() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".go/bin/gopls", "");
            sandbox.create_file(".go/bin/gopls.exe", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    toolchain_config: json!({
                        "bins": ["golang.org/x/tools/gopls@v0.16.0"]
                    }),
                    ..Default::default()
                })
                .await;

            assert_installs(
                output.commands,
                vec![go_install(
                    plugin.plugin.to_virtual_path(sandbox.path()),
                    &["golang.org/x/tools/gopls@v0.16.0"],
                )],
                Some(&sandbox.path().join(".go").join("bin")),
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn always_installs_forced_bins() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(".go/bin/gopls", "");
            sandbox.create_file(".go/bin/gopls.exe", "");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .setup_environment(SetupEnvironmentInput {
                    root: VirtualPath::new(sandbox.path()),
                    globals_dir: Some(VirtualPath::new(sandbox.path().join(".go/bin"))),
                    toolchain_config: json!({
                        "bins": [
                            {
                                "bin": "golang.org/x/tools/gopls",
                                "force": true
                            }
                        ]
                    }),
                    ..Default::default()
                })
                .await;

            assert_installs(
                output.commands,
                vec![go_install(
                    plugin.plugin.to_virtual_path(sandbox.path()),
                    &["golang.org/x/tools/gopls"],
                )],
                Some(&sandbox.path().join(".go").join("bin")),
            );
        }
    }

    mod hash_task_contents {
        use super::*;

        fn project(source: &str) -> ProjectFragment {
            ProjectFragment {
                id: Id::raw("a"),
                source: source.into(),
                ..Default::default()
            }
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn includes_the_owning_modules_requires() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file(
                "go.mod",
                "module example.com/org\n\ngo 1.24\n\nrequire (\n\texample.com/x v1.0.0\n\texample.com/y v2.0.0 // indirect\n)\n\nreplace example.com/x => example.com/z v1.1.0\n",
            );

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .hash_task_contents(HashTaskContentsInput {
                    project: project("apps/a"),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.contents.len(), 2);
            assert_eq!(
                output.contents[1],
                json!({
                    "go": "1.24.0",
                    "toolchain": null,
                    "require": {
                        "example.com/x": "v1.0.0",
                        "example.com/y": "v2.0.0"
                    },
                    "replace": ["example.com/x => example.com/z v1.1.0"]
                })
            );
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn includes_target_env_vars() {
            let sandbox = create_empty_moon_sandbox();
            let plugin = sandbox.create_toolchain("go").await;

            unsafe {
                env::set_var("GOOS", "linux");
                env::set_var("GOARCH", "amd64");
                env::set_var("CGO_ENABLED", "");
            }

            let output = plugin
                .hash_task_contents(HashTaskContentsInput {
                    project: project("apps/a"),
                    ..Default::default()
                })
                .await;

            unsafe {
                env::remove_var("GOOS");
                env::remove_var("GOARCH");
                env::remove_var("CGO_ENABLED");
            }

            let vars = &output.contents[0]["env"];

            assert_eq!(vars["GOOS"], "linux");
            assert_eq!(vars["GOARCH"], "amd64");
            assert!(vars.get("CGO_ENABLED").is_none());
        }

        #[tokio::test(flavor = "multi_thread")]
        async fn skips_projects_with_their_own_go_mod() {
            let sandbox = create_empty_moon_sandbox();
            sandbox.create_file("go.mod", "module example.com/org\n");
            sandbox.create_file("apps/a/go.mod", "module example.com/org/apps/a\n");

            let plugin = sandbox.create_toolchain("go").await;

            let output = plugin
                .hash_task_contents(HashTaskContentsInput {
                    project: project("apps/a"),
                    ..Default::default()
                })
                .await;

            assert_eq!(output.contents.len(), 1);
        }
    }
}

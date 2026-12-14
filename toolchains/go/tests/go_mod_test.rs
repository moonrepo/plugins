use go_toolchain::go_mod::*;
use starbase_sandbox::create_sandbox;
use std::fs;

mod go_mod {
    use super::*;

    #[test]
    fn parses_basic() {
        let sandbox = create_sandbox("mod-files");
        let go_mod =
            parse_go_mod(fs::read_to_string(sandbox.path().join("basic.mod")).unwrap()).unwrap();

        assert_eq!(go_mod.module, "github.com/org/repo");
        assert_eq!(go_mod.go.unwrap(), "1.24.0");
        assert_eq!(go_mod.require.len(), 22);
    }

    #[test]
    fn parses_basic_without_trailing() {
        let sandbox = create_sandbox("mod-files");

        parse_go_mod(
            fs::read_to_string(sandbox.path().join("basic.mod"))
                .unwrap()
                .trim(),
        )
        .unwrap();
    }

    #[test]
    fn parses_advanced() {
        let sandbox = create_sandbox("mod-files");
        let go_mod =
            parse_go_mod(fs::read_to_string(sandbox.path().join("advanced.mod")).unwrap()).unwrap();

        assert_eq!(go_mod.module, "github.com/org/repo");
        assert_eq!(
            go_mod.comment,
            vec!["Deprecated: use v2 instead", "Other comment"]
        );
        assert_eq!(go_mod.go.unwrap(), "1.24.0");
        assert_eq!(go_mod.toolchain.unwrap(), "go1.21.0");
        assert_eq!(
            go_mod.require,
            vec![
                ModuleDependency {
                    module: Module::new("example.com/new/thing/v2", "v2.3.4"),
                    indirect: false
                },
                ModuleDependency {
                    module: Module::new("example.com/old/thing", "v1.2.3"),
                    indirect: false
                }
            ]
        );
        assert_eq!(
            go_mod.exclude,
            vec![ModuleDependency {
                module: Module::new("example.com/old/thing", "v1.2.3"),
                indirect: false
            }]
        );
        assert_eq!(
            go_mod.replace,
            vec![ModuleReplacement::new(
                "example.com/bad/thing",
                Some("v1.4.5".into()),
                Replacement::Module(Module::new("example.com/good/thing", "v1.4.5"))
            )]
        );
        assert_eq!(
            go_mod.retract,
            vec![ModuleRetract::Range("v1.9.0".into(), "v1.9.5".into())]
        );
    }

    #[test]
    fn parses_advanced_without_trailing() {
        let sandbox = create_sandbox("mod-files");

        parse_go_mod(
            fs::read_to_string(sandbox.path().join("advanced.mod"))
                .unwrap()
                .trim(),
        )
        .unwrap();
    }

    #[test]
    fn parses_with_ignore_directive() {
        let content = r#"
module github.com/org/repo

go 1.24.0

ignore ./node_modules

ignore (
	./dist
	./build
)

require example.com/thing v1.2.3
"#;

        let go_mod = parse_go_mod(content).unwrap();

        assert_eq!(go_mod.module, "github.com/org/repo");
        assert_eq!(go_mod.go.unwrap(), "1.24.0");
        assert_eq!(go_mod.require.len(), 1);
    }
}

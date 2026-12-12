//! Mapping an MSBuild evaluation of a manifest to `parse_manifest`'s output.

use crate::msbuild::MsbuildEvaluation;
use moon_pdk_api::{
    ManifestDependency, ManifestDependencyConfig, ParseManifestOutput, UnresolvedVersionSpec,
};

/// NuGet range syntax ("[13.0.3]", "(1.0,2.0)") is not a moon version spec.
/// Keep the raw string as a reference, so the dependency is still listed
/// (it just won't contribute a version to fingerprints).
fn to_dependency(version: String) -> ManifestDependency {
    match UnresolvedVersionSpec::parse(&version) {
        Ok(spec) => ManifestDependency::new(spec),
        Err(_) => ManifestDependency::Config(ManifestDependencyConfig {
            reference: Some(version),
            ..Default::default()
        }),
    }
}

/// Map the evaluation of a project file, or of a `Directory.Packages.props`.
pub fn to_manifest_output(
    evaluation: &MsbuildEvaluation,
    is_packages_props: bool,
) -> ParseManifestOutput {
    let mut output = ParseManifestOutput::default();

    if is_packages_props {
        // Central Package Management: PackageVersion items declare the
        // versions that versionless PackageReferences inherit. They aren't
        // dependencies of a package, like Cargo's `[workspace.dependencies]`.
        for (name, version) in evaluation.package_versions() {
            output
                .inheritable_dependencies
                .insert(name, to_dependency(version));
        }
    } else {
        for (name, version) in evaluation.package_references() {
            let dep = if version == "*" {
                // Versionless under CPM: inherited from Directory.Packages.props
                ManifestDependency::inherited()
            } else {
                to_dependency(version)
            };

            output.dependencies.insert(name, dep);
        }

        output.publishable = evaluation
            .property("IsPackable")
            .eq_ignore_ascii_case("true");
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msbuild::parse_msbuild_output;

    fn evaluate(json: &str) -> MsbuildEvaluation {
        parse_msbuild_output(json).unwrap()
    }

    #[test]
    fn returns_central_versions_as_inheritable() {
        let output = to_manifest_output(
            &evaluate(
                r#"{"Items": {"PackageVersion": [
                    {"Identity": "Newtonsoft.Json", "Version": "13.0.3"},
                    {"Identity": "Pinned", "Version": "[1.2.3]"}
                ]}}"#,
            ),
            true,
        );

        assert!(output.dependencies.is_empty());
        assert_eq!(
            output.inheritable_dependencies["Newtonsoft.Json"]
                .get_version()
                .unwrap()
                .to_string(),
            "13.0.3"
        );
        assert_eq!(
            output.inheritable_dependencies["Pinned"],
            ManifestDependency::Config(ManifestDependencyConfig {
                reference: Some("[1.2.3]".into()),
                ..Default::default()
            })
        );
    }

    #[test]
    fn marks_versionless_references_as_inherited() {
        let output = to_manifest_output(
            &evaluate(
                r#"{
                    "Properties": {"IsPackable": "true"},
                    "Items": {"PackageReference": [
                        {"Identity": "Newtonsoft.Json"},
                        {"Identity": "xunit", "Version": "2.8.0"}
                    ]}
                }"#,
            ),
            false,
        );

        assert!(output.inheritable_dependencies.is_empty());
        assert!(output.dependencies["Newtonsoft.Json"].is_inherited());
        assert_eq!(
            output.dependencies["xunit"]
                .get_version()
                .unwrap()
                .to_string(),
            "2.8.0"
        );
        assert!(output.publishable);
    }
}

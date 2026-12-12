// Note: Most tier 2 is implemented in the Python toolchain!

use extism_pdk::*;
use moon_pdk_api::*;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        // Aligns with other package managers
        requires: vec![ToolchainRequirement {
            id: Id::raw("unstable_python"),
            install_dependencies: None,
            setup_toolchain: Some(RequirementPhase::Before),
            setup_environment: None,
        }],
        inherits_root_from: Some(Id::raw("unstable_python")),
    }))
}

// Note: Most tier 2 is implemented in the JavaScript toolchain!

use extism_pdk::*;
use moon_pdk_api::*;

#[plugin_fn]
pub fn define_requirements(
    Json(_): Json<DefineRequirementsInput>,
) -> FnResult<Json<DefineRequirementsOutput>> {
    Ok(Json(DefineRequirementsOutput {
        requires: vec![ToolchainRequirement {
            id: Id::raw("node"),
            install_dependencies: Some(RequirementPhase::Before),
            setup_toolchain: Some(RequirementPhase::Before),
            setup_environment: Some(RequirementPhase::Before),
        }],
        inherits_root_from: Some(Id::raw("javascript")),
    }))
}

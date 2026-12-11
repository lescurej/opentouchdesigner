//! Turning a sentence into operators.

mod apply;
mod catalogue;
mod describe;
mod helpers;
mod json;
mod parse;
mod prompts;
mod shader_check;
mod types;

pub use apply::{apply, splices_for};
pub use catalogue::catalogue;
pub use describe::describe;
pub use json::extract_json;
pub use parse::{gate_scope, parse_plan};
pub use prompts::{
    NO_DELETE_RULE, SCOPE_RULE, camera_prompt, result_prompt, reverse_engineer_prompt,
    system_prompt,
};
pub use shader_check::{ShaderCheck, dangling, shader_problems, unresolved_refs};
pub use types::{Applied, Plan, PlannedNode, PlannedSet, PlannedWire};

#[cfg(test)]
#[path = "../tests/patch__tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/patch__shader_tests.rs"]
mod shader_tests;

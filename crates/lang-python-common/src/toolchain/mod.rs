// Shared by the Python toolchains. The package manager toolchains install
// dependencies in the root that the Python toolchain locates.

mod config;
mod pip;
mod pyproject;
mod venv;

pub use config::*;
pub use pip::*;
pub use pyproject::*;
pub use venv::*;

/// Whether the args include a flag, as `--flag` or `--flag=value`.
pub fn has_arg(args: &[String], name: &str) -> bool {
    args.iter().any(|arg| {
        arg == name
            || arg
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('='))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_flags_with_and_without_values() {
        let args = vec!["--clear".to_owned(), "--python=3.14".to_owned()];

        assert!(has_arg(&args, "--clear"));
        assert!(has_arg(&args, "--python"));
        assert!(!has_arg(&args, "--py"));
        assert!(!has_arg(&args, "--seed"));
    }
}

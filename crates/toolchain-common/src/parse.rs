use extism_pdk::*;
use moon_pdk::{HostLogInput, HostLogTarget, VirtualPathExt, host_log};
use moon_pdk_api::{AnyResult, VirtualPath};

#[host_fn]
extern "ExtismHost" {
    fn host_log(input: Json<HostLogInput>);
}

/// Return the output of parsing a manifest or lockfile, or a default output
/// with a warning when it failed, as moon fails every task that hashes the file
/// on an error (ADR-0009.1 and ADR-0009.2).
pub fn skip_unparsable_file<T: Default>(path: &VirtualPath, result: AnyResult<T>) -> AnyResult<T> {
    let error = match result {
        Ok(output) => return Ok(output),
        Err(error) => error,
    };

    let path = match path.to_real_path() {
        Ok(Some(real)) => real.to_path_buf().display().to_string(),
        _ => path.to_string(),
    };

    host_log!(
        warn,
        "Skipping <file>{path}</file>, as it couldn't be parsed: {error}"
    );

    Ok(T::default())
}

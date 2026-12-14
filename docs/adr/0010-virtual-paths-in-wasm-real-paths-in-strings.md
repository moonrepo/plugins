---
status: accepted
date: 2026-12-12
applies-to: [backends/**, crates/**, extensions/**, toolchains/**, tools/**]
---

# Virtual paths in WASM, real paths in strings

## Context

Plugins can't see the host's file system directly. moon and proto map a few host directories to
virtual paths that WASI can open: `/userhome` for the home directory, `/workspace` for moon's
workspace root, `/moon` for moon's store, and `/proto` for proto's store. proto also maps `/temp`
from v0.64, and `/cwd` when the working directory is outside of the home directory. `VirtualPath`
holds a path inside that mapping, and `RealPath` a path on the host. warpgate's
`VirtualPath::create()` turns a real path into a virtual one, and `.to_real_path()` turns it back.
Both fail, or return `None`, for a path outside the mapping.

The host converts some paths itself, and passes others on as they are:

- Almost every path field in `moon_pdk_api` and `proto_pdk_api` is a `VirtualPath`, which the host
  converts.
- In `ExecCommandInput`, the host converts `command` when it contains a separator, plus `cwd` and
  every entry in `paths`. It converts each entry of a `PATH` value passed to `set_host_env_var`
  too.
- moon converts the `PATH` lists in plugin outputs, like `ExtendCommandOutput.paths` and
  `ActivateEnvironmentOutput.paths`. proto documents `ActivateEnvironmentOutput.paths` as "real or
  virtual" paths, but v0.65 adds them to `PATH` as they are, and drops those that don't exist on
  the host, so a virtual path there is lost.
- Command `args` and `env` values are plain strings, so the host passes them on unchanged. A path in
  one has to be a real path already.

Where the host converts a path, a real path works too. The host keeps a real path as it is, and on
Windows gives one below a mapped directory `\` separators, like a converted virtual path. So
plugins can pass either kind there, and the result is the same.

Inside WASM, `Path` only treats `/` as a separator, so `join`, `parent` and `strip_prefix` can't
split a path that uses `\`. The host sends its directories in native form, and warpgate's separator
handling is behind `#[cfg(windows)]`, which never applies to a plugin compiled for WASI. On a
Windows host, that had two effects:

- `.to_real_path()` returned mixed separators, like `C:\Users\me\.proto/tools/node`.
- `VirtualPath::create()` couldn't match a real path below a mapped directory, like
  `C:\Users\me\.cargo`, because `C:\Users\me` isn't one of its components.

proto v0.64's `warpgate_pdk` (v0.20.1) fixes both, by using `/` for the host directories in its
path map and for the input to `create()`. Converting real paths to `\` instead would break `parent`
and `join`, which would see one long component. The fix is compiled into each plugin, so it only
applies to plugins built with that release or later. Plugins build against `warpgate_pdk` v0.20.3
since the moon v3 update. Its tests simulate a Windows host.

When this ADR was accepted, plugin code had 38 `.to_real_path()` calls:

- 23 build `args` or `env` values, like `--root` for `cargo install`, `GOROOT`, `JAVA_HOME`,
  `DOTNET_ROOT`, and script paths passed to a shell.
- 9 build `PATH` entries: 8 in the Deno, Go, JavaScript, Ruby and Rust toolchains, which moon
  converts, and 1 in the node-depman tool's `activate_environment`, which proto doesn't.
- 2 build a `command`, in the Poetry and Rust tools, which the host converts.
- 2 build the strings that the .NET toolchain compares with MSBuild's output.
- 1 only checks that a path is mapped, with `.to_real_path()?.is_some()`, and 1 names a file in a
  warning.

No plugin read a real host path inside WASM without converting it first. Five used hard-coded
virtual prefixes: `/moon/temp` in the unpack extension, `/moon/temp/rust` in the Rust toolchain,
`/proto/tools/dotnet` in the .NET toolchain, `/proto/backends/asdf/...` in the asdf backend, and
`/userhome/.npmrc` in the node-depman tool. proto passes a `temp_dir` in every plugin context, but
has no input for a backend's directory. moon has no input for a temp directory or for proto's
store, and every plugin has the host's home directory from `get_host_environment()`.

No plugin converts `/` to `\` in a path anymore. The .NET, Go and Rust toolchains compare paths
from MSBuild, `go list` and `cargo metadata` as strings, and replace `\` with `/` first, as
warpgate never sees that text.

## Decision

1. Plugin code MUST read and write files through virtual paths. A real path that arrives as text,
   like an environment variable's value or a command's output, MUST be converted with
   `VirtualPath::create()` before it's used.
2. WASI only splits paths on `/`, so plugin code MUST NOT write a path with `\`, or convert `/` to
   `\`, on any host. Text that may hold a Windows path, like a tool's output or an environment
   variable's value, MUST go through `VirtualPath::create()`, or treat `\` as a separator too,
   before it's split or compared. Text that's only passed on, like a `PATH` entry, MAY keep its
   separators.
3. A path that the host passes on unchanged MUST be a real path, like one from `.to_real_path()`.
   This covers command arguments, environment variable values, and a tool's
   `ActivateEnvironmentOutput.paths`, which proto doesn't convert.
4. When a path can't be mapped, plugin code MUST return an error, or skip the path when it's
   optional. It MAY use `.expect()` for directories the host always maps, like `install_dir` and
   `tool_dir`, under ADR-0005.3.
5. Plugins SHOULD take directories from the input, the context or `get_host_environment()`, instead
   of hard-coding a virtual prefix. A prefix MAY be hard-coded when the host provides no input for
   that directory, like moon's temp directory, proto's store in moon, or a backend's directory in
   proto.

## Exceptions

- Tests, in `tests/` and `#[cfg(test)]` code, MAY build virtual and real paths directly, since they
  set up the mapping themselves.
- The Node tool's `.\vcbuild` (rule 2) is a Windows-only command that the host runs from the build
  directory, and isn't a path used inside WASM.
- The node-depman tool writes `..\bin\<file>` (rule 2) into the `.cmd` shims it creates on Windows.
  It's text that `cmd.exe` reads, and isn't a path used inside WASM.

## Consequences

- Inside WASM, paths are always virtual, so file access works the same on every host.
- Real paths in command arguments and environment variable values use `/` on Windows, like
  `C:/Users/me/.proto/tools/go`. Windows APIs accept that, but a tool that compares paths as text,
  or a command run through `cmd.exe`, may not.
- A real path from text that's only passed on keeps its separators, so a `GOPATH` of `C:\go` with
  `bin` appended for `PATH` is `C:\go/bin`.
- Plugins can pass either kind of path where the host converts them, so the `PATH` entries and
  commands that use real paths stay as they are.
- Only review enforces these rules. `VirtualPath` and `RealPath` both display as plain strings, so
  the compiler can't tell which one a command argument holds.
- The separator fix has only run against a simulated Windows host. Plugin CI's Windows jobs check it
  once they build against released moon PDKs.
- When moon adds a temp directory input, the hard-coded `/moon/temp` prefixes SHOULD switch to it.
  If proto converts `ActivateEnvironmentOutput.paths` like moon, rule 3 no longer needs to cover
  them.

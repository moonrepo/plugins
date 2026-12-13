# moon upstream changes

Changes needed in moon (`moonrepo/moon`), found while auditing the plugins in this repo. This is the
one list of them. The plugin plans link here instead of keeping their own.

Paths and line numbers are at moon v2.6.5. Each item names the plan and item it came from. Changes
outside moon, like proto and the registry, stay in their plans.

## Releases

## Action pipeline

### Store the install fingerprint after the install

- [ ] Hash the lockfile after the install runs

**Problem:** the fingerprint is computed and stored before the install runs
(`install_dependencies.rs:162`, lockfile hash at `:282-297`), so an install that rewrites the
lockfile, like `npm install` after a manifest edit or `npm dedupe`, runs again on the next run.
**Live** (npm, twice): after editing a dependency, two runs in a row each installed, and the third
skipped.

**Change:** compute the stored fingerprint once the install and dedupe have finished.

**Source:** `NPM.md` and `JAVASCRIPT.md`.

### Tell `install_dependencies` when it runs in Docker

- [ ] Add the Docker phase to `InstallDependenciesInput`
- [ ] Don't store the fingerprint of a configs-only install

**Problem:** `InstallDependenciesInput` (`crates/pdk-api/src/toolchain/tier2.rs:124`) doesn't say
whether the install runs for `docker setup` (configs only), `docker prune`, or neither.
`production` is only set by `docker prune`, and `docker setup` looks the same as a local install.
So plugins can't adjust the install to the configs-only phase. Python stubs source files for it
instead (`PYTHON.md` #18).

**Change:** add a field, like `docker: Option<ScaffoldDockerPhase>` or a `DockerInstallPhase` enum
for setup and prune. With it, Python could install only third-party packages during
`docker setup` (`uv sync --no-install-local`, `poetry install --no-root --no-directory`), which
works for every build backend.

For that to work, moon must also not store the fingerprint of a configs-only install. moon's
documented flow runs `moon run app:build` between copying the sources and `docker prune`, and that
run skips the install when the fingerprint matches setup's, so local packages would never be
installed before the build.

**Source:** `PYTHON.md` #18.

## Tasks

### Put a toolchain's executable directory before its globals directories

- [ ] Reorder `get_command_paths`, or leave it to the plugins

**Problem:** `get_command_paths` (`crates/toolchain-plugin/src/toolchain_plugin.rs:219-241`) puts
a toolchain's globals directories ahead of its own executable directory. Bun's installer and
setup-bun put `bun` itself in `~/.bun/bin`, so with `bun.version` set, that Bun ran moon's
installs and tasks (**live**: 1.2.20 instead of 1.4.0, and it downgraded `bun.lock`). Deno's
`~/.deno/bin` and Yarn's `~/.yarn/bin` can hold the tool the same way.

**Change:** reorder here, which covers every tool at once, but changes which `npm` wins over one
installed with `npm i -g npm`. `BUN.md` #1's fix in the tool, an `activate_environment` that returns
the tool directory, was deferred on 2026-12-01.

**Source:** `BUN.md` #1, `DENO.md` #3 and `YARN.md` #16.

## Project graph

### Let plugins return input globs

- [ ] Accept globs as graph cache inputs

**Problem:** the graph cache only takes exact paths from plugins (`map_plugin_input_paths`,
`crates/workspace/src/workspace_cache.rs:113-125`), so a new source file can't invalidate it. Go
infers edges from source files, so its graph goes stale until a manifest changes.

**Change:** accept globs, like `apps/a/**/*.go`.

**Source:** `GO.md` #17.

## PDK

### Run host function commands with the toolchain's environment

- [ ] Give `exec_command` the toolchain's PATH and version env

**Problem:** `exec_command` comes from warpgate's shared host functions
(`crates/plugin/src/host.rs:42`), so a command a plugin runs gets moon's own environment. **Live:**
`bun bun.lockb`, which the JavaScript toolchain runs to read a binary lockfile, used the proto
shim's default Bun ("Outdated lockfile version"), and failed with "Command or script bun does
not exist" when proto wasn't on PATH. `BUN.md` #3's workaround, setting `PROTO_BUN_VERSION`, was
deferred on 2026-12-01.

**Source:** `BUN.md` #3 and #8.

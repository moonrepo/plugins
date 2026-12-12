# moon upstream changes

Changes needed in moon (`moonrepo/moon`), found while auditing the plugins in this repo. This is the
one list of them. The plugin plans link here instead of keeping their own.

Paths and line numbers are at moon v2.6.5. Each item names the plan and item it came from. Changes
outside moon, like proto and the registry, stay in their plans.

## Releases

## Action pipeline

### Let plugins report whether dependencies are installed

- [ ] Add a plugin hook or output field
- [ ] Treat a negative answer as a first install

**Problem:** a first install, which skips the fingerprint check, only happens when `vendor_dir_name`
is set and that directory is empty (`install_dependencies.rs:100-101`). In CI, a vendor directory
that isn't empty skips the install (`:124-133`). Python can't set `vendor_dir_name`, because
`setup_environment` creates the venv first, so CI would never install. Without it:

- `--affected` runs and VCS hooks skip the install on a fresh clone, and the tasks fail.
- When a venv is recreated (deleted by hand, or by `PYTHON.md` #3 on a version change), the install
  fingerprint hasn't changed, so the new venv gets no packages. The previous item doesn't fix this.

The opposite case, where `vendor_dir_name` is set but the directory never exists, makes every run a
first install: it bypasses the fingerprint and the affected-mode skip, and dedupe never runs.
JavaScript has three of them, as its `vendor_dir_name` is `node_modules`:

- Yarn Plug'n'Play (`nodeLinker: pnp`, the default for Yarn 2+ and Yarn 6) creates no
  `node_modules` (`YARN.md` #14, **live**).
- A Deno workspace with only `deno.json` files never gets one (`DENO.md` #14, **live**).
- `npm install` creates none in a project without dependencies (`NPM.md`, confirmed).

**Solution:** How should we solve this?

**Change:** let a toolchain say whether its dependencies are installed, for example through a field
on `SetupEnvironmentOutput` or a separate function. moon treats "not installed" like a first
install: it bypasses the fingerprint and the affected-mode skip, and doesn't take the CI skip.

**Source:** `PYTHON.md` #3 and "Outside this repo", `YARN.md` #14, `DENO.md` #14 and `NPM.md`.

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


### Don't fail every task on a lockfile that can't be parsed

- [ ] Log the error and hash without the lockfile

**Problem:** `hasher.optimization` defaults to `accuracy`
(`crates/config/src/workspace/hasher_config.rs:8-11`), and then any `parse_lock` error fails every
task that hashes the toolchain (`crates/task-hasher/src/task_hashing.rs:269-285`). A new lockfile
format breaks every task until the plugin ships a parser. **Live:** Yarn 6's JSON `yarn.lock`
(`YARN.md` #2) and npm 12's v4 `package-lock.json` (`NPM.md` #1) each failed every task in the
workspace.

**Change:** log the error and hash the task without that lockfile's versions. `BUN.md` #8 (D1)
proposes the same in the plugin, for a `bun.lockb` that `bun` can't read.

**Source:** `YARN.md` #2, `NPM.md` #1 and `BUN.md` #8.

### Port moonrepo/moon#2799 to `develop-3.0`

- [ ] Port the inherited-version hashing fix
- [ ] Add an end-to-end hashing test

moonrepo/moon#2799 (`crates/task-hasher/src/task_hashing.rs`) is on `master` but not `develop-3.0`.
Add an end-to-end test when porting it. The `tc-tier2` test plugin on 3.0 parses manifests and
lockfiles, and `master`'s doesn't.

**Source:** `RUST_INHERITED_VERSIONS.md`.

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

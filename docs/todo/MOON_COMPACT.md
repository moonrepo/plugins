# moon upstream changes

Changes needed in moon (`moonrepo/moon`), found while auditing the plugins in this repo. This is the
one list of them. The plugin plans link here instead of keeping their own.

Paths and line numbers are at moon v2.6.5. Each item names the plan and item it came from. Changes
outside moon, like proto and the registry, stay in their plans.

## Releases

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

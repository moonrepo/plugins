---
status: proposed
date: 2026-11-24
applies-to: [crates/lang-*-common/**, toolchains/**]
---

# Package manager toolchains install their own dependencies

## Context

The JavaScript and Python toolchains support several package managers each: Bun, Deno, npm, Nub,
pnpm and Yarn, and pip, Poetry, uv and `uv pip`. In moon v2, the language toolchain implemented
`install_dependencies` and `setup_environment` for all of them, loading each package manager's
config through the host, while the package manager toolchains only installed the tool. Every change
to how a package manager installs touched the language toolchain, and its install was the only one
that ran in the root it located.

moon v3 links actions per toolchain. A toolchain can inherit the dependencies root of another
(`inherits_root_from`), and a toolchain without an action falls through to the actions of the
toolchains it requires before it, while those it requires after are only linked when it has an
action of its own. So each package manager toolchain can install in the language's root itself.

## Decision

1. A language toolchain with several package managers MUST locate the dependencies root, and MUST
   NOT implement `install_dependencies` or `setup_environment` on behalf of its package managers.
2. A package manager toolchain MUST set `inherits_root_from` to its language toolchain, and MUST
   implement the `install_dependencies` and `setup_environment` it needs itself.
3. A package manager toolchain MUST only install dependencies, and set up the language's environment
   (like a venv or the `packageManager` field), when the language toolchain's `packageManager`
   setting names it. Otherwise it returns empty output, so that only one package manager installs
   in a root.
4. A package manager without a toolchain of its own, like `uv-pip`, MUST be handled by the toolchain
   of the binary that it runs, like uv.
5. A package manager toolchain MUST read its own settings from its `toolchain_config` input, and the
   language toolchain's settings through `load_toolchain_config`, or `load_project_toolchain_config`
   when the input has a `project`.
6. The settings of a language toolchain that its package managers read SHOULD be parsed into a struct
   in the language's `lang-*-common` crate, with the same defaults as the language's schema, as the
   host returns them without defaults.
7. A language toolchain without an install or environment of its own MUST require its package
   managers with an `install_dependencies` and `setup_environment` phase of `before`, so that they're
   linked through its fall-throughs.
8. Logic that more than one package manager toolchain of a language uses SHOULD live in the
   language's `lang-*-common` crate.

## Exceptions

None.

## Consequences

- Each package manager's install lives in its own toolchain, so changing it only releases that
  toolchain, and a new package manager doesn't change the language toolchain.
- Settings that control installs, like `dedupeOnLockfileChange`, `syncPackageManagerField` and
  `venvName`, stay on the language toolchain, and their defaults are repeated in `lang-*-common`.
- For a workspace root that's also a project, the host merges the root project's settings into the
  package manager's `toolchain_config`, but not into the language settings it loads, as the input
  has no `project` for a workspace.
- The `lang-*-common` crates, which tools also use, gain dependencies that only toolchains need.
- Requires moon v3, which links installs through `inherits_root_from` and fall-throughs.

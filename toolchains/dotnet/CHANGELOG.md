# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 1.0.0

#### 🚀 Updates

- Updated to support moon v3 release.
- Initial release of the .NET toolchain plugin.
  - Tier 1: project and task detection (`*.csproj`/`*.fsproj`/`*.vbproj`, `*.sln`/`*.slnx`,
    `global.json`, `Directory.Build.*`, `Directory.Packages.props`, `nuget.config`),
    config schema, and Docker metadata: an SDK image tagged with the configured `version`
    or the root `global.json` pin, and restore-layer scaffold globs, tool manifests
    included.
  - Tier 2: dependency root location, `dotnet restore` installs (naming the solution when
    the root has one) with `--locked-mode` in CI when a lock file is present, local tool
    manifest restore (`.config/dotnet-tools.json` or `dotnet-tools.json`, again when the
    manifest changes), `packages.lock.json` and `Directory.Packages.props` parsing,
    project-graph dependency inference from `ProjectReference`, task inference
    (`build`/`test`/`run`/`publish`), `AssemblyName` project aliases, task-content
    hashing, and `DOTNET_ROOT`/`PATH` injection into task environments, using the
    configured `version`'s SDK when it's installed. `global.json` is read the way the .NET
    host reads it, comments included, for the SDK pin check and `dotnet test` runner
    selection. Edits to `Directory.Build.*` and `global.json` rebuild moon's cached
    project graph.
  - Tier 3: installation is delegated to the `dotnet` proto plugin, which this
    plugin embeds, so a configured `version` is installed and resolved the same
    way every other toolchain in this repository does it.
- Dependencies and tasks are inferred from a real MSBuild evaluation rather than by
  parsing project XML, so `Directory.Build.targets` imports, MSBuild properties such as
  `$(SolutionDir)`, conditional references and Central Package Management all resolve the
  way the SDK resolves them. Every project in the workspace is evaluated in a single
  batched invocation, and the results are cached on disk for task hashing to reuse.
- Inferred `build` tasks restore incrementally themselves, since moon can't tell when a
  project file's package references change. Inferred `publish` tasks build and publish the
  way `dotnet publish` does, in Release on .NET 8+.
- Evaluation accepts additional MSBuild properties through `msbuildProperties`, for
  workspaces where a conditional reference or package should resolve the way the code is
  actually built rather than under the SDK defaults. They apply to evaluation only, form
  part of the evaluation cache key, and are never passed to inferred task commands.
- A `packages.lock.json` that can't be parsed is now skipped with a warning, instead of failing
  every task that hashes it.
- `Directory.Packages.props` versions are now inheritable dependencies, which moon v3 resolves
  versionless `PackageReference`s from, instead of dependencies of a project at its root.
- Implemented `locate_dependencies_roots`, which locates the dependencies root of every project in
  one call, and lists each directory only once.

#### 🐞 Fixes

- Fixed `msbuildProperties` and the configured `version`'s SDK not applying when evaluating
  `Directory.Packages.props`.

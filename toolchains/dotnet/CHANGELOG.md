# Changelog

## 0.1.0

#### 🚀 Updates

- Initial release of the .NET toolchain plugin.
  - Tier 1: project and task detection (`*.csproj`/`*.fsproj`/`*.vbproj`, `*.sln`/`*.slnx`,
    `global.json`, `Directory.Build.*`, `Directory.Packages.props`, `nuget.config`),
    config schema, and Docker metadata with restore-layer scaffold globs.
  - Tier 2: dependency root location, `dotnet restore` installs with automatic
    `--locked-mode` when a lock file is present, local tool manifest restore
    (`.config/dotnet-tools.json`), `packages.lock.json` and `Directory.Packages.props`
    parsing, project-graph dependency inference from `ProjectReference`, task inference
    (`build`/`test`/`run`/`publish`), `AssemblyName` project aliases, task-content
    hashing, and `DOTNET_ROOT`/`PATH` injection into task environments.
    `global.json` is read the way the .NET host reads it, comments included, for the SDK pin
    check and `dotnet test` runner selection.
  - Tier 3: installation is delegated to the `dotnet` proto plugin, which this
    plugin embeds, so a configured `version` is installed and resolved the same
    way every other toolchain in this repository does it.
- Dependencies and tasks are inferred from a real MSBuild evaluation rather than by
  parsing project XML, so `Directory.Build.targets` imports, MSBuild properties such as
  `$(SolutionDir)`, conditional references and Central Package Management all resolve the
  way the SDK resolves them. Every project in the workspace is evaluated in a single
  batched invocation, and the results are cached on disk for task hashing to reuse.
- Evaluation accepts additional MSBuild properties through `msbuildProperties`, for
  workspaces where a conditional reference or package should resolve the way the code is
  actually built rather than under the SDK defaults. They apply to evaluation only, form
  part of the evaluation cache key, and are never passed to inferred task commands.

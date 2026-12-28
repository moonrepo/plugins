# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 2.0.0

#### 💥 Breaking

- Updated to support moon v3 release.
- Removed the `vendor` vendor directory. moon treated a missing `vendor` as a first install, so in
  repos that don't commit `go mod vendor` output, dependencies were installed on every run, the
  `tidyOnChange` step never ran, and `moon docker scaffold` dropped a committed `vendor`. As a
  result, `tidyOnChange` now runs `go mod tidy` after `go.mod` or `go.sum` changes outside of CI.
- Go workspaces are now installed with `go mod download` instead of `go work sync`, which rewrote
  the `go.mod` and `go.sum` of each workspace member.
- Each `bins` entry is now installed with its own `go install`, with `GOBIN` set to the globals
  directory. Entries were previously grouped by their first 3 path segments, but Go requires every
  package in a command to come from the same module, so pairs like `golang.org/x/tools/gopls` and
  `golang.org/x/tools/cmd/goimports` failed.
- Task hashes now include indirect requires from `go.mod`, as they're part of the build.
- Tasks of projects without their own `go.mod`, as in single-module monorepos, now hash the `go`,
  `toolchain`, `require` and `replace` lines of the module they belong to. moon only hashes a
  manifest in the project's own directory, so a dependency bump didn't change their hashes.
- When `version` is configured, tasks and the plugin's `go` commands now run with
  `GOTOOLCHAIN=local`, unless the host sets `GOTOOLCHAIN`. Go would otherwise download and run a
  newer toolchain when `go.mod` requires one, so tasks ran a Go that moon didn't install. A
  `go.mod` that needs a newer Go than `version` now fails with Go's error, and `version` should be
  bumped.
- Inferred relationships are now direct imports only. With `go list -deps`, a project that imported
  `b`, which imported `c`, also depended on `c`. A project's packages are now matched by directory,
  so a parent project no longer picks up the imports of projects nested in it, and a project
  outside every Go module gets no inferred relationships.
- `moon docker prune` no longer deletes the `vendor` directory, and the `vendorDir` setting is
  deprecated. It's committed source that Go builds from, and deleting it made the production
  install download every module into the image.

#### 🚀 Updates

- A `go.sum` that can't be parsed, or a `go.mod` that can't be read, is now skipped with a warning,
  instead of failing every task that hashes it. An invalid `go.mod`, like one in `testdata`, is
  still only logged at the debug level.
- `GOPATH` is now used as-is for the globals directory when it already is a `bin` directory,
  instead of appending another `bin`.
- Projects below a `go.mod` without their own, as in single-module monorepos, now get the module's
  install and setup actions. moon only scheduled them for the module root, so `bins` were only
  installed by `moon setup`. The root now reports every directory below it as a member.
- An invalid `go.mod`, like one in `testdata`, is now skipped with a warning when moon reads
  manifests, instead of failing.
- Relationships are now inferred with a single `go list -json` per module, instead of one or two
  per project.
- Installs are skipped when `vendor/modules.txt` exists, as Go builds from `vendor`.
- `GOWORK=off` now disables workspace support, as it does for Go.
- Added `scaffold_docker` support. The configs phase now copies the `go.mod` and `go.sum` of
  `go.work` members and local `replace` targets that aren't projects, which `go mod download`
  requires.
- `go list` now runs with `-e`, so a single import that can't be resolved no longer drops all of a
  project's inferred relationships. Other failures are logged as a warning.
- `go.sum`, `go.work.sum` and `go.work` are now parsed with [winnow](https://docs.rs/winnow)
  grammars. A line that can't be parsed is skipped instead of failing the file.
- Panics now report their message, instead of an `unreachable` WASM trap error.
- A `go.mod` that can't be parsed is now logged at the debug level, instead of with a warning.
- Tasks that run `golangci-lint`, `gotestsum`, `govulncheck` or `staticcheck` are now detected as
  Go tasks.

#### 🐞 Fixes

- Fixed the default Docker image for a version bound being the oldest allowed version, like
  `golang:1.22.0` for `>=1.22.0`, or one outside the range, like `golang:1.25` for `<1.25`. It's
  now `golang:latest`.
- Fixed inferred relationships going stale when imports changed. moon caches the project graph by
  its configs, manifests and the plugin's input files, which were only `go.mod` and `go.sum`, so a
  new import between projects in one module wasn't seen until `go.mod` changed. The Go files that
  `go list` read are now input files too, so editing one rebuilds the graph. A new file isn't seen
  until another input changes.
- Fixed the default Docker image for partial versions and requirements, like `1.24` or `^1.22.0`,
  which became invalid tags like `golang:~1.24`.
- Fixed the default Docker image for pre-releases, like `1.26.0-rc1`, which became tags that don't
  exist, like `golang:1.26.0-rc1`. It now uses Go's form, like `golang:1.26rc1`.
- Fixed the globals directory not being on `PATH` for tasks when no `version` is configured, so
  binaries from `bins` weren't found.
- Fixed task hashes ignoring Go's target variables set on the host, like `GOOS=linux` for a cross
  build, so a build for another platform could be restored from the cache. `GOOS`, `GOARCH`,
  `CGO_ENABLED`, `GOFLAGS`, `GOEXPERIMENT` and the per-architecture variables, like `GOAMD64`, are
  now hashed when set. moon already hashed them when set on the task.
- Fixed a nested module without a `go.sum` resolving to its parent module's dependency root.
- Fixed `go.work` parsing for quoted paths, `use(`, and indentation other than tabs or 4 spaces.
- Fixed `go.sum` parsing keeping only the last version of a module.
- Fixed `go.sum` checksums that contain `//`, like `golang.org/x/net v0.10.0`, being cut off as if
  the rest were a comment.
- Updated `go_tool` with the fixes below, which the toolchain uses for tier 3.
- Fixed a version that can't be parsed in `go.sum` or `go.mod` failing every task hash. The version
  is now skipped.

## 1.5.3

#### 🚀 Updates

- Added `bins.*.args` support, which are passed to `go install` as build flags. Bins with different args are installed in separate commands.

## 1.5.2

#### 🚀 Updates

- Updated to support moon v2.6 release.

## 1.5.1

#### 🐞 Fixes

- Test binary pseudo-packages are no longer inferred as relationships. `go list -deps -test` reports a synthetic `pkg.test` package for each tested package; its `.test` suffix kept it from matching the package under test, so it resolved to whatever ancestor project it nested under (typically the module root) as a phantom development edge. It is now reduced to the real package path and recognised as ownership.
- `go.sum` is now reported as a project-graph input alongside the module's `go.mod`. As the lock file pinning resolved dependency versions, a change there (a dependency added, upgraded, or dropped) can alter what `go list` resolves for relationship inference, so reporting it keeps a locally cached graph from going stale. Only reported when present, since a module with no dependencies has no `go.sum`.

## 1.5.0

#### 🚀 Updates

- Reworked relationship inference to match package import paths instead of module paths. Each project now resolves a canonical import path (nearest `go.mod` module path plus the project's relative directory), and `go list -deps` results are matched against those by longest prefix. This makes relationships resolvable in repositories that share a single `go.mod` across all projects.
- Sibling modules required by version without a `go.work` no longer create project relationships, since those builds consume the published module rather than the local source. When the `go` binary is unavailable, projects with their own `go.mod` under a workspace `go.work` fall back to resolving relationships from their direct requires.
- `replace` directives keep their meaning in the new model: a require replaced by a local directory always links to the project at that location (it consumes local source even without a `go.work`), while a require replaced by another module never links.
- Imports within a project's own import path are treated as ownership rather than dependencies. `go list -deps ./...` enumerates packages belonging to projects nested inside the scanned project, which previously inferred an edge from the parent to every nested child — forming a cycle whenever a child declared `dependsOn` on its parent.

## 1.4.7

#### 🐞 Fixes

- Fixed project relationships not linking when a `go.mod` is located in a major
  version folder (`v2`+) but its `module` directive omits the version suffix.
  The suffix is now inferred from the folder name, for both the project's alias
  and dependency matching.
- `replace` directives are now honored when linking project relationships. A
  replacement pointing to a local directory links to the project at that
  location (regardless of module names), while a replacement pointing to
  another module no longer creates a relationship.
- Project relationships now reference the dependency's project identifier
  instead of its module path alias, aligning with other toolchains.

## 1.4.6

#### 🐞 Fixes

- Fixed configured `bins` not being reinstalled when their binaries were
  uninstalled or deleted outside of moon. Missing binaries are now detected in
  the globals directory, and only missing binaries are installed. Binaries
  pinned to a version, branch, or commit are always installed, as their
  installed version cannot be verified.
- The `force` option for `bins` entries is now respected, and will always
  install the binary.

## 1.4.5

#### 🚀 Updates

- Updated to support moon v2.5 release.

## 1.4.4

#### 🐞 Fixes

- Fixed `go list -deps` running on non-Go projects.

## 1.4.3

#### 🐞 Fixes

- Fixed `go list -deps` relationship inference not detecting sibling workspace modules imported via subpackages (e.g. `example.com/org/a/pkg`). The command now emits owning module paths using `-f {{if .Module}}{{.Module.Path}}{{end}}` instead of package paths.

## 1.4.2

#### 🐞 Fixes

- Fixed failing release process.
- 
## 1.4.1

#### 🐞 Fixes

- Fixed a `go.mod` parsing regression that failed to parse `tool ()`.

## 1.4.0

#### 🚀 Updates

- Updated `go list --deps` relationship inference to scan all packages (`./...`) by default, so dependencies imported only from subdirectories (`internal/`, `pkg/`, ...) are now inferred.
- Added an `inferRelationshipsPackages` setting to customize the package patterns passed to `go list --deps`.

## 1.3.0

#### 🚀 Updates

- Added support for Go v1.24 `ignore` in `go.mod` and `go.work`.

## 1.2.0

#### 🚀 Updates

- Updated `go list` to not require `go.mod` file to run.

## 1.1.2

#### 🐞 Fixes

- Fixed an issue where `go list` was not running in the project root.
- Fixed an issue where `go list` would add a project dependency to itself.

## 1.1.1

#### 🚀 Updates

- Added `inferRelationships` and `inferRelationshipsFromTests` settings to control `go list --deps` usage.

## 1.1.0

#### 🚀 Updates

- Will now run `go list --deps` to determine project relationships while extending the project graph.

## 1.0.3

#### 🚀 Updates

- Updated with latest moon v2 plugin APIs.

## 1.0.2

#### 🐞 Fixes

- API compatibility.

## 1.0.1

#### 🚀 Updates

- Updated with moon v2 plugin APIs.

#### 🐞 Fixes

- Fixed indirect `go.mod` dependencies being considered a project dependency.

## 1.0.0

#### 🚀 Updates

- Official major release for moon v2.

## 0.2.0

#### 🚀 Updates

- Updated to support moon v1.41.

## 0.1.6

#### 🐞 Fixes

- Fixed `go.mod` parsing failures when `tool` is a list.

## 0.1.5

#### 🚀 Updates

- Removed globals directory injection as this happens in moon directly.

## 0.1.4

#### 🐞 Fixes

- Fixed `bins` failing to install multiple in parallel.

## 0.1.3

#### 🐞 Fixes

- Fixed a "wasm `unreachable` instruction executed" error.

## 0.1.2

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.1.1

#### 🐞 Fixes

- Fixed `go.*` parsing failures when there was no trailing newline.

## 0.1.0

#### 🚀 Updates

- Initial release!

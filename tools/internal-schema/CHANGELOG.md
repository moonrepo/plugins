# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.20.0

#### 💥 Breaking

- Requires proto v0.64 or later.
- An `index-url` index of objects now fails when an object doesn't have the version key, instead
  of skipping it, as proto selects every object's version key.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Versions from `git-url` and `index-url` are now loaded with proto's `load_tool_versions` host
  function, so they can be replaced with `[tools.<id>.versions-source]`.
- `resolve.index_version_key` (format v2) and `resolve.manifest-version-key` (format v1) now accept
  a JSON path, like `releases[*].tag`, or `*~` for an index keyed by version. A plain key, like
  `version`, still selects that key of each object.
- Added a `revision` group to version patterns, for a 4th version number. The default pattern now
  matches versions like `1.2.3.4`, which were skipped.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed an override's `range` matching a requested range with a `!=` requirement, when no version
  satisfies both, for example `<=1.2.3` and `>=1.2.3, !=1.2.3`.
- Fixed a version pattern without a capture group panicking, which surfaced as an unclear WASM
  error. It now errors with how to fix the pattern.
- Fixed a format v1 canary with its own `download-url-canary` using the stable `checksum-url` (with
  `canary` as the version), which doesn't exist. The checksum is now skipped, unless
  `checksum-url-canary` is configured.
- Fixed comments in version files, like `1.4 # stable`, failing to parse. The first line with a
  version is now used, and everything after `#` is ignored.
- Fixed the `latest` version resolving to a pre-release or a version with build metadata, when configured as such. It now falls back to the highest stable version.
- Fixed the `year`, `month`, and `day` version pattern groups being ignored, unless a `major` group was also matched.
- Fixed a single version with leading zeros, like `2024.01.05`, failing to load all versions. Leading zeros are now removed, for example `2024.1.5`.
- Fixed `{download_file}` not being replaced in the format v1 `checksum-url` setting.
- Fixed the checksum file being named `CHECKSUM.txt` when the format v1 `checksum-file` setting is not configured, which failed to detect the algorithm of files like `.minisig` and `.sha256`. The name is now extracted from the checksum URL.

#### ⚙️ Internal

- Version files are now read from their path, as the `content` input is deprecated.

## 0.19.0

#### 🚀 Updates

- Added a new v2 schema format, enabled with `format = "2"`. Settings mirror proto's plugin API types, and use snake_case keys.
  - `metadata`, `detect`, `source`, `install`, and `locate` map directly to the `register_tool`, `detect_version_files`, `load_versions`, `download_prebuilt`, and `locate_executables` outputs.
  - `resolve` loads versions from Git tags (`git_url`, `git_tag_pattern`) or an index URL (`index_url`, `index_version_key`).
  - `[platform.<os>]` supports `download_name`, `checksum_name`, `archive_prefix`, `archs`, `arch`, `libc`, `exe_path`, and `exes_dirs`. BSD based OSes fall back to `linux`.
  - Added `[[overrides]]` for version specific settings. Each entry requires a `range` (or `canary` to match canary releases), and can override `install`, `locate`, `platform`, and `resolve` settings. Entries are applied in order (later entries win), and platform settings win over install/locate settings within the same entry. Pre-releases match the range of their release, for example `2.0.0-rc.1` matches `>=2`. `resolve` overrides are matched against the version being resolved, where a requirement or range matches if it overlaps the entry's range.
  - If no `locate.exes` executable is marked as `primary`, one is created that's named after the plugin, using `platform.<os>.exe_path` if set.
  - `source.latest` sets the latest version, instead of using the highest stable version.
  - URLs support `{download_name}` and `{checksum_name}` tokens, in addition to `{download_file}` and `{checksum_file}`. Checksum URLs also support `{download_name}`. Using a token without its name configured is an error.
  - Unknown fields at the top-level, and within `plugin`, `resolve`, `platform`, and `overrides`, are an error.
- Secondary executable paths now support tokens (`{version}`, etc), like the primary executable.

#### 🐞 Fixes

- Fixed a configured `latest` alias being replaced with the highest stable version.

## 0.18.2

#### 🚀 Updates

- Updated to support proto v0.60 release.

## 0.18.1

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.18.0

#### 🚀 Updates

- Added `[platform.*.arch]` and `[platform.*.libc]` tables for platform-scoped `{arch}`/`{libc}` token overrides. Resolution order: platform map → global `[install.arch]`/`[install.libc]` → raw value. Identity overrides (mapping a value to itself) shadow the global map.

## 0.17.8

#### 🚀 Updates

- Updated to support proto v0.55 release.

## 0.17.7

#### 🐞 Fixes

- Fixed an unwanted primary executable being injected with the tool identifier, instead of inheriting the user configured primary.

## 0.17.6

#### 🚀 Updates

- Updated to support proto v0.53 release.

## 0.17.5

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.17.4

#### 🚀 Updates

- Added `metadata.default-version` and `metadata.plugin-version` fields.

## 0.17.3

#### ⚙️ Internal

- Updated dependencies.

## 0.17.2

#### 🚀 Updates

- Added new fields for compatibility with WASM plugins.
  - `platform.*.exes-dirs`
  - `install.exes.*.parent-exe-args`
  - `detect.ignore`

## 0.17.1

#### 🚀 Updates

- Updated to support proto v0.47 release.

## 0.17.0

#### 🚀 Updates

- Updated to support proto v0.46 release.

## 0.16.4

#### 🚀 Updates

- Added new version tokens: `{versionMinor}`, `{versionPatch}`, `{versionMonth}`, `{versionDay}`, and deprecated `{versionMajorMinor}` and `{versionYearMonth}`.

## 0.16.3

#### 🚀 Updates

- Updated dependencies.

## 0.16.2

#### 🚀 Updates

- Added `metadata.requires`, for defining plugin requirements.

## 0.16.1

#### 🚀 Updates

- Added deprecation messages for old settings.
- Added support for custom `deprecations`.

#### 🐞 Fixes

- Brought back `platform.*.bin_path` temporarily.

## 0.16.0

#### 💥 Breaking

- Removed `platform.*.bin_path` support (use `install.exes` instead).
- Deprecated `install.primary` and `install.secondary` (use `install.exes` instead).

#### 🚀 Updates

- Added `install.exes` for defining primary and secondary executables.
- Updated to support proto v0.42 release.

## 0.15.1

#### 🚀 Updates

- Added `{versionMajor}`, `{versionMajorMinor}`, `{versionYear}`, `{versionYearMonth}`, `{versionPrerelease}`, and `{versionBuild}` tokens.

## 0.15.0

#### 🚀 Updates

- Updated to support proto v0.40 release.

## 0.14.1

#### 🚀 Updates

- Migrated to a new repository: https://github.com/moonrepo/tools

## 0.14.0

#### 🚀 Updates

- Added `platform.*.exe_dir`, which points to a relative dir that contains all pre-installed executables.
- Renamed `platform.*.bin_path` to `exe_path`.
- Updated to support proto v0.37 release.

## 0.13.1

#### 🚀 Updates

- Updated `resolve.aliases` to support ranges, requirements, and aliases.
- Updated `resolve.version-pattern` and `resolve.git-tag-pattern` to support year/month/day regex group names (for calver support).
- Updated dependencies.

## 0.13.0

#### 🚀 Updates

- Added `resolve.aliases` and `resolve.versions` settings, allowing an explicit list of aliases and versions to be defined. The versions list will be merged with other git/manifest extracted versions.
- Updated to support proto v0.36 release.

## 0.12.0

#### 🚀 Updates

- Updated to support proto v0.35 release.

## 0.11.0

#### 🚀 Updates

- Added `install.primary` setting, for advanced configuring the primary bin/shim itself. Supports the same settings as the WASM plugin.
- Added `install.secondary` setting, for configuring secondary bins/shims. Supports the same settings as the WASM plugin.
- Updated `platform.*.bin-path` to support interpolation.
- Updated to support proto v0.32 release.

## 0.10.1

#### 🚀 Updates

- Added an `install.libc` setting, to customize the libc wording used.

## 0.10.0

#### 💥 Breaking

- Removed `globals` setting. Use native installation methods instead.
- Removed deprecated `shim` setting, use `install` setting instead.

#### 🚀 Updates

- Added a `platform.*.archs` setting, to limit what architectures are supported for that OS.
- Added a `packages` setting for managing global packages. Supports `globals_lookup_dirs` and `globals_prefix` sub-settings.
- Updated to support proto v0.31 release.
- Updated dependencies.

#### ⚙️ Internal

- Updated arch/os value parsing to be more strict.

## 0.9.1

#### 🚀 Updates

- Updated our regex to support Perl syntax like `\d`.

## 0.9.0

#### 🚀 Updates

- Updated to support proto v0.29 release.
- Added `globals.bin` setting, for customizing the bin used for installs/uninstalls.

## 0.8.0

#### 💥 Breaking

- Removed deprecated functions: `locate_bins`, `create_shims`

#### 🚀 Updates

- Updated to support proto v0.28 release.
- Updated to extism-pdk v1.

## 0.7.1

#### 🚀 Updates

- Added `resolve.version-pattern` and improved regex handling.
  - Now supports named captures: `major`, `minor`, `patch`, `pre`, `build`
  - Will construct the version from the above captures.
- Deprecated `resolve.git-tag-pattern` (use the above instead).

## 0.7.0

#### 🚀 Updates

- Updated to support proto v0.26 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.6.0

#### 🚀 Updates

- Updated to support proto v0.24 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.5.0

#### 🚀 Updates

- Added `install.no_bin` and `install.no_shim` fields.
- Updated to support proto v0.22 release.
- Deprecated undocumented `shim` setting.

#### ⚙️ Internal

- Updated dependencies.

## 0.4.1

#### 🐞 Fixes

- Potentially fixed a WASM memory issue.

## 0.4.0

#### 🚀 Updates

- Added `install.checksum_public_key` for defining the public key used to verify checksums.
- Added `metadata.self_upgrade_commands` for defining which sub-commands should be blocked for self-upgrades.
- Updated to support proto v0.20 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.3.3

#### 🐞 Fixes

- Fixed `archive-prefix` not being interpolated.

#### ⚙️ Internal

- Updated dependencies.

## 0.3.2

#### ⚙️ Internal

- Updated dependencies.

## 0.3.1

#### 🐞 Fixes

- Fixed an invalid regex pattern.

## 0.3.0

#### 🚀 Breaking

- We updated the schema internally to be represented as JSON instead of TOML, which may cause breakages depending on a version mismatch between proto and the plugin.

#### 🐞 Fixes

- Fixed version parsing from tags to be more accurate. Will now properly include prerelease/build metadata.

## 0.2.0

#### 🚀 Updates

- Added support for installing canary releases with the `install.checksum_url_canary` and `install.download_url_canary` settings.
- Updated to support proto v0.17 release.

## 0.1.1

#### 🚀 Updates

- Updated to support proto v0.16 release.

## 0.1.0

#### 🚀 Updates

- Added support for `install_global` and `uninstall_global`.
- Updated to support proto v0.15 release.

## 0.0.1

#### 🎉 Release

- Initial release!

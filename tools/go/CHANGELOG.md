# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.17.0

#### 💥 Breaking

- Requires proto v0.64 or later.
- The `toolchain` line in `go.mod` and `go.work` now takes precedence over the `go` line when
  detecting a version, as Go runs at least that toolchain and would otherwise download it itself.
- Added `activate_environment`, which sets `GOROOT` to the installed Go. An inherited `GOROOT` for
  another Go (set by goenv, for example) made builds fail with mismatched tool versions.
- Removed `$GOROOT/bin` from the globals directories. It's a Go installation, not where `go install`
  writes, and was placed before this tool's `bin` on `PATH`, so moon ran that Go instead.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Versions are now loaded with proto's `load_tool_versions` host function, so another Git
  repository or index can be configured with `[tools.go.versions-source]`.
- `$GOPATH` is now used as-is for the globals directory when it already is a `bin` directory,
  instead of appending another `bin`.
- Added Linux riscv64, ppc64le and loong64, and FreeBSD arm64 support.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed downloads of prereleases from 1.21 onward, like `1.27.0-rc1`, which used `go1.27.0-rc1`
  instead of Go's `go1.27rc1` file names.
- Fixed building from source, which ran Go's entire test suite with `all.bash`, and then deleted
  everything except `bin`, which Go can't run without.

#### ⚙️ Internal

- Version files are now read from their path, as the `content` input is deprecated.

## 0.16.8

#### 🚀 Updates

- Updated to support proto v0.60 release.

## 0.16.7

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.16.6

#### 🚀 Updates

- Updated to support proto v0.55 release.

## 0.16.5

#### 🚀 Updates

- Updated to support proto v0.53 release.

## 0.16.4

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.16.3

#### ⚙️ Internal

- Changes to support the moon Go toolchain.

## 0.16.2

#### ⚙️ Internal

- Updated dependencies.

## 0.16.1

#### 🚀 Updates

- Updated to support proto v0.47 release.

## 0.16.0

#### 🚀 Updates

- Updated to support proto v0.46 release.

## 0.15.0

#### 🚀 Updates

- Added build from source support.

## 0.14.1

#### 🚀 Updates

- Updated dependencies.

## 0.14.0

#### 🚀 Updates

- Updated to support proto v0.42 release.

## 0.13.0

#### 🚀 Updates

- Updated to support proto v0.40 release.

## 0.12.0

#### 💥 Breaking

- Changed the `gobin` setting to `false` by default.

## 0.11.4

#### 🚀 Updates

- Migrated to a new repository: https://github.com/moonrepo/tools

#### 🐞 Fixes

- Fixed `go.mod`/`go.work` version detection/parsing on Windows.

## 0.11.3

#### 🚀 Updates

- Updated dependencies.

## 0.11.2

#### 🚀 Updates

- Updated to support proto v0.36 release.

## 0.11.1

#### 🚀 Updates

- Added `gofmt` as a secondary shim/binary.
- Updated `go.mod` version parsing to use better ranges.

## 0.11.0

#### 🚀 Updates

- Updated to support proto v0.35 release.

## 0.10.2

#### 🚀 Updates

- Added a `dist-url` config setting, allowing the download host to be customized.

## 0.10.1

#### 🚀 Updates

- Updated to support proto v0.32 release.

## 0.10.0

#### 💥 Breaking

- Removed `install_global`, use `go install` instead.
- Removed `uninstall_global`.

#### 🚀 Updates

- Updated to support proto v0.31 release.
- Updated dependencies.

## 0.9.0

#### 🚀 Updates

- Updated to support proto v0.29 release.

## 0.8.0

#### 💥 Breaking

- Removed deprecated functions: `locate_bins`

#### 🚀 Updates

- Updated to support proto v0.28 release.
- Updated to extism-pdk v1.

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

- Updated to support proto v0.22 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.4.0

#### 🚀 Updates

- Updated to support proto v0.20 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.3.1

#### ⚙️ Internal

- Updated dependencies.

#### 🐞 Fixes

- Fixed an issue where parsing `go.mod` or `go.work` would fully expand a partial version. For example, `1.19` would be fixed to `1.19.0` instead of `1.19.*`.

## 0.3.0

#### 🚀 Updates

- Updated to support proto v0.17 release.

## 0.2.1

#### 🚀 Updates

- Updated to support proto v0.16 release.

## 0.2.0

#### 🚀 Updates

- Added support for `install_global` and `uninstall_global`.
- Updated to support proto v0.15 release.

## 0.1.0

#### 🚀 Updates

- Updated to support proto v0.14 release.
- Updated to support Go's new versioning scheme starting with v1.21.0.

## 0.0.3

#### 🚀 Updates

- Improved OS/arch detection and combination logic.

## 0.0.2

#### 🐞 Fixes

- Fixed some edge cases with version parsing/formatting.

## 0.0.1

#### 🎉 Release

- Initial release!

# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.18.1

#### 🐞 Fixes

- Fixed a `package.json` with a field that can't be parsed, like `"version": "1.0"` or an unusual
  dependency range, losing its `engines.node`, `devEngines.runtime` or `volta.node` pin. Those
  fields are now skipped.
- Fixed a cycle in `volta.extends` overflowing the stack.
- Fixed pinning a version to `package.json` replacing a `devEngines.runtime` list, like one for
  Node.js and Bun, with only the pinned tool's entry.
- Fixed an entry in nodejs.org's index that can't be parsed failing version loading and canary
  installs. It's now skipped.

## 0.18.0

#### 💥 Breaking

- Requires proto v0.64 or later.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Versions are now loaded with proto's `load_tool_versions` host function, so another Git
  repository or index can be configured with `[tools.node.versions-source]`. LTS aliases are only
  available from the default index.
- Added Linux ARMv6 support (like the Raspberry Pi Zero and 1), which proto detects. It installs
  `armv6l` builds (unofficial builds from v12 to v22), instead of ARMv7 builds that can't run.
  v23 and later have no ARMv6 builds.
- Added Linux riscv64 and loong64 support, using [unofficial builds](https://github.com/nodejs/unofficial-builds).
- Windows arm64 now uses x64 builds (through emulation) for versions before v20, which have no arm64 builds.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed pinning an alias, like `lts` or `latest`, writing it to `devEngines` in `package.json`, which
  only supports versions and ranges. It now errors instead.
- Fixed building from source:
  - The built `node` was never found, as it stayed in the source's `out/Release` directory. Builds
    are now installed like the pre-built archives, including npm and corepack.
  - macOS forced GCC 12 (`CXX=g++-12`), while Node.js requires the Xcode toolchain. Linux now uses
    the default compiler (or `CXX` when set), as `g++-12` was only installed with apt, and failed
    elsewhere.
  - Python is now required as `python3`, which Node.js' `configure` uses.
- Fixed a comment after the version in `.nvmrc` or `.node-version`, like `20 # LTS`, failing to
  parse. Like nvm, everything after `#` is now ignored.
- Updated the `latest` version to never be a pre-release or contain build metadata.
- Fixed `.nvmrc` and `.node-version` files containing `lts/*` or `lts-*` failing to parse. They now
  resolve to the latest LTS, like nvm and fnm.
- Fixed Linux arm64 installing x64 builds for versions before v16, which can't run. Only macOS
  (through Rosetta) uses x64 builds for those versions.
- Fixed musl Linux on architectures other than x64 and arm64 installing glibc builds, which can't
  run. It now errors, as no musl builds exist for them.
- Fixed `canary` on musl Linux downloading from the unofficial builds host, which doesn't have the
  official nightly it resolved.
- Fixed `bundled-npm` installing the npm bundled with the Node.js version configured in the working
  directory, instead of the version that was just installed.
- Fixed an empty nightly index, or an empty version in an index, panicking instead of returning an error.
- Fixed a failed install of the bundled npm being ignored. It now logs a warning.

#### ⚙️ Internal

- Version files are now read from their path, as the `content` input is deprecated.

## 0.17.13

#### 🚀 Updates

- Added a `dist-url-unofficial` setting, for downloading [unofficial builds](https://github.com/nodejs/unofficial-builds), like musl.
- Added an `index-url` setting, for loading available versions from a mirror.
- Updated `dist-url` and `index-url` to support a `{channel}` token, which is replaced with `release`, or `nightly` for canary versions.
  - Previously, canary versions were resolved by replacing `/release/` within `dist-url`, which did nothing for custom mirrors that didn't include that path segment.

## 0.17.12

#### 🚀 Updates

- Updated version detection to loop through all possible fields (`packageManager`, `engines`, etc) to find an applicable version, instead of failing on the first invalid version.

## 0.17.11

#### 🚀 Updates

- Updated to support proto v0.60 release.

## 0.17.10

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.17.9

#### 🚀 Updates

- Respect `.editorconfig` when writing `package.json` files.

## 0.17.8

#### 🐞 Fixes

- Fixed an issue where `package.json` properties would be re-ordered while saving.

## 0.17.7

#### 🚀 Updates

- Updated to support proto v0.55 release.
- Added `pin_version` and `unpin_version` support, which maps to `package.json` `devEngines.runtime`.

#### 🐞 Fixes

- Fixed some `package.json` version parsing issues.

## 0.17.6

#### 🐞 Fixes

- Fixed an issue where major versions only (`18`) would not parse correctly.

## 0.17.5

#### 🚀 Updates

- Added `package.json` `devEngines.runtime` support for version detection.

## 0.17.4

#### 🚀 Updates

- Added experimental support for musl on Linux ARM64.

## 0.17.3

#### 🚀 Updates

- Updated to support proto v0.53 release.

## 0.17.2

#### 🐞 Fixes

- Fixed some `package.json` parsing issues.

## 0.17.1

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.17.0

#### 🚀 Updates

- Added support for `volta.extends` when detecting a version.

## 0.16.4

#### 🚀 Updates

- Added experimental support for musl on Linux x64.

## 0.16.3

#### ⚙️ Internal

- Updated dependencies.

## 0.16.2

#### 🚀 Updates

- Updated dependencies.

#### 🐞 Fixes

- Fixed `bundled-npm` install not respecting `--force` and `--quiet` args.

## 0.16.1

#### 🚀 Updates

- Updated to support proto v0.47 release.

## 0.16.0

#### 🐞 Fixes

- Added `gcc@12` for macOS Homebrew when building from source.

## 0.15.0

#### 🚀 Updates

- Updated to support proto v0.46 release.

## 0.14.0

#### 🚀 Updates

- Added build from source support.

## 0.13.1

#### 🚀 Updates

- Updated dependencies.

## 0.13.0

#### 🚀 Updates

- Updated to support proto v0.42 release.

## 0.12.2

#### 🐞 Fixes

- Fixed "bundled" npm overwriting the pinned npm version.

## 0.12.1

#### 🐞 Fixes

- Fixed arm64 -> x64 compatibility not working correctly for versions < 16.

## 0.12.0

#### 🚀 Updates

- Updated to support proto v0.40 release.

## 0.11.8

#### 🐞 Fixes

- Fixed macOS not resolving nightly releases correctly.

## 0.11.7

#### 🚀 Updates

- Updated canary to find an applicable release based on the current os/arch combination.

## 0.11.6

#### 🚀 Updates

- Migrated to a new repository: https://github.com/moonrepo/tools

## 0.11.5

#### 🐞 Fixes

- Fixed version parsing for versions that contain `.x`.

## 0.11.4

#### 🚀 Updates

- Updated to support proto v0.37 release.

## 0.11.3

#### 🚀 Updates

- Updated dependencies.

## 0.11.2

#### 🐞 Fixes

- Fixed yarn "2.4.3" not resolving or downloading correctly (it was published to the wrong package).

## 0.11.1

#### 🚀 Updates

- Updated to support proto v0.36 release.

## 0.11.0

#### 🚀 Updates

- Updated to support proto v0.35 release.

## 0.10.3

#### 🐞 Fixes

- Fixed yarn "latest" alias pointing to the v1 latest, instead of v4 (berry) latest.

## 0.10.2

#### 🚀 Updates

- Added a `dist-url` config setting, allowing the download host to be customized.

#### 🐞 Fixes

- Fixed `.nvmrc` and `.node-version` parsing when they contain comments.

## 0.10.1

#### 🚀 Updates

- Updated to support proto v0.32 release.

## 0.10.0

#### 💥 Breaking

- Removed `install_global`, use `npm/pnpm/yarn` instead.
- Removed `uninstall_global`, use `npm/pnpm/yarn` instead.
- Removed the `intercept-globals` config setting.

#### 🚀 Updates

- Added a new `shared-globals-dir` setting, which injects args/env vars into npm/pnpm/yarn commands when they attemp to install global packages.
- Updated to support proto v0.31 release.
- Updated dependencies.

## 0.9.1

#### 🚀 Updates

- Added version detection support for `volta` in `package.json`.

## 0.9.0

#### 💥 Breaking

- Changed the `bundled-npm` and `intercept-globals` settings to be `false` by default (instead of `true`).

#### 🚀 Updates

- Updated to support proto v0.29 release.

## 0.8.0

#### 💥 Breaking

- Removed deprecated functions: `locate_bins`, `create_shims`

#### 🚀 Updates

- Updated to support proto v0.28 release.
- Updated to extism-pdk v1.

## 0.7.0

#### 💥 Breaking

- Will no longer symlink binaries (`~/.proto/bin`) for all package managers.
  - You'll need to rely on shims for proper functonality.
  - And you'll most likely need to delete any old bins manually.

#### 🚀 Updates

- Updated to support proto v0.26 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.6.1

#### 🚀 Updates

- Added `lts` and `lts-latest` as supported remote aliases.

## 0.6.0

#### 🚀 Updates

- Added 2 new settings: `intercept-globals` and `bundled-npm`.
- Updated to support proto v0.24 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.5.3

#### 🐞 Fixes

- Fixed an incorrect globals directory on Windows.

#### ⚙️ Internal

- Updated dependencies.
- Updated globals install to use a `--prefix` arg instead of `PREFIX` env var.

## 0.5.2

#### 🚀 Updates

- Updated to support proto v0.23 release.
- Will now ignore detecting versions from `node_modules` paths.

## 0.5.1

#### 🐞 Fixes

- Fixed Yarn >= v1.22.20 not unpacking correctly.

## 0.5.0

#### 💥 Breaking

- Updated the `npm` tool to create the `npx` shim instead of the `node` tool.
- Updated symlinked binaries to use the shell scripts instead of the source `.js` files (when applicable).

#### 🚀 Updates

- Updated to support proto v0.22 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.4.3

#### 🐞 Fixes

- Temporarily fixed an issue where Yarn would fail to parse the npm registry response and error with "control character (\u0000-\u001F) found while parsing a string".

## 0.4.2

#### 🚀 Updates

- Support Yarn v4.

#### 🐞 Fixes

- Temporarily fixed an issue where calling `node` as a child process may fail.

## 0.4.1

#### 🐞 Fixes

- Potentially fixed a WASM memory issue.

## 0.4.0

#### 🚀 Updates

- Updated to support proto v0.20 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.3.2

#### 🐞 Fixes

- Now strips the corepack hash from `packageManager` when parsing versions.

## 0.3.1

#### ⚙️ Internal

- Updated dependencies.

## 0.3.0

#### 🚀 Updates

- Added support for installing the canary release (when applicable).
- Brought back support for detecting a version from `package.json` engines.
- Updated to support proto v0.17 release.

## 0.2.1

#### 🚀 Updates

- Updated to support proto v0.16 release.

## 0.2.0

#### 🚀 Updates

- Added support for `install_global` and `uninstall_global`.
- Added `post_install` hook for installing the bundled npm.
- Updated to support proto v0.15 release.

#### 🐞 Fixes

- **npm**
  - Will no longer crash when parsing an invalid `package.json`.

## 0.1.0

#### 💥 Breaking

- Will no longer check `engines` in `package.json` when detecting a version.

#### 🚀 Updates

- Updated to support proto v0.14 release.

## 0.0.2

#### 🐞 Fixes

- **npm**
  - Improved version resolution for "bundled" alias.

## 0.0.1

#### 🎉 Release

- Initial release!

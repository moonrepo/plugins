# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.16.0

#### 💥 Breaking

- Requires proto v0.64 or later.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Versions are now loaded with proto's `load_tool_versions` host function, so another Git
  repository or index can be configured with `[tools.python.versions-source]`.
- Added uv's `.python-versions` file to version detection, after `.python-version`.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed free-threaded and debug builds in `.python-version`, like `3.13t` or `3.13+freethreaded`
  (written by `uv python pin`), installing the standard build or failing to parse. They're now
  ignored with a warning, as only standard builds are available.
- Fixed 32-bit ARM Linux installing the soft-float (`gnueabi`) build, which hard-float distros,
  like Raspberry Pi OS, can't run. The hard-float (`gnueabihf`) build is now preferred.
- Fixed a comment after the version in `.python-version`, like `3.13 # stable`, failing to
  parse. Everything after `#` is now ignored.
- Fixed `.python-version` files failing to resolve when they contain comments or several versions
  (one per line, as written by pyenv), in which case the first is used, or a CPython prerelease,
  like `3.15.0rc2`. Files for other implementations, like `pypy3.10-7.3.12`, or `system`, are now
  ignored with a warning instead of failing.
- Added `$PYTHONUSERBASE/bin` as a globals directory on Unix, which is where `pip install --user`
  writes when the user base is overridden. When it already is a `bin` directory, it's used as-is.
- Added `git`, `bash`, and `libzstd-dev` to the build from source system dependencies, as suggested
  by pyenv. Without them, Alpine couldn't run `python-build`, and Debian/Ubuntu built 3.14+ without
  the `compression.zstd` module.

#### ⚙️ Internal

- Version files are now read from their path, as the `content` input is deprecated.

## 0.15.0

#### 🚀 Updates

- Updated pre-builts to reference our new API: https://registry.moonrepo.app/releases/python
- Added a new config setting `use-latest-build`, that will resolve a version to use the latest available build (trailing `+`) when one exists, and no build was provided in the original version.

## 0.14.9

#### 🚀 Updates

- Updated to support proto v0.60 release.

## 0.14.8

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.14.7

#### 🚀 Updates

- Updated build from source system dependencies and added `apk` (Alpine) support.

## 0.14.6

#### 🚀 Updates

- Updated to support proto v0.55 release.

## 0.14.5

#### 🚀 Updates

- Pre-builts will now use a much smaller archive when downloading.

#### 🐞 Fixes

- Fixed a UTF-8 unpacking error.

## 0.14.4

#### 🚀 Updates

- Updated to support proto v0.53 release.

## 0.14.3

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.14.2

#### ⚙️ Internal

- Updated dependencies.

## 0.14.1

#### 🚀 Updates

- Updated to support proto v0.47 release.

## 0.14.0

#### 🚀 Updates

- Updated to support proto v0.46 release.

## 0.13.1

#### 🐞 Fixes

- Potential fixes for locating exes in a backwards compatible manner.

## 0.13.0

#### 🚀 Updates

- Added build from source support.

## 0.12.3

#### 🚀 Updates

- Updated dependencies.

## 0.12.2

- Switched to `astral-sh/python-build-standalone` from `indygreg/python-build-standalone` for pre-built images.

## 0.12.1

#### 🐞 Fixes

- Fixed an issue where our bin linking strategy would point to an invalid executable path.

## 0.12.0

#### 💥 Breaking

- Removed `python<major>` and `pip<major>` executables. Use the new proto bins feature in v0.42 instead.

#### 🚀 Updates

- Added `~/.local/bin` as a globals lookup directory.
- Updated to support proto v0.42 release.

## 0.11.0

#### 🚀 Updates

- Updated to support proto v0.40 release.

## 0.10.5

#### 🚀 Updates

- Migrated to a new repository: https://github.com/moonrepo/tools

## 0.10.4

#### 🚀 Updates

- Updated to support proto v0.37 release.

## 0.10.3

#### 🚀 Updates

- Updated dependencies.

## 0.10.2

#### 🚀 Updates

- Will now create a pip shim that includes the major version, for example, `pip3`.

## 0.10.1

#### 🚀 Updates

- Updated to support proto v0.36 release.

## 0.10.0

#### 🚀 Updates

- Updated to support proto v0.35 release.

## 0.9.0

#### 🚀 Updates

- Will now create a secondary executable that includes the major version in the file name, for example, `python3`.
- Updated to support proto v0.32 release.

## 0.8.0

#### 💥 Breaking

- Removed `install_global`, use `pip install` instead.
- Removed `uninstall_global`, use `pip uninstall` instead.

#### 🚀 Updates

- Updated to support proto v0.31 release.
- Updated dependencies.

## 0.7.0

#### 🚀 Updates

- Updated to support proto v0.29 release.

## 0.6.0

#### 💥 Breaking

- Removed deprecated functions: `locate_bins`, `create_shims`

#### 🚀 Updates

- Added support for Python 3.12 pre-builts.
- Updated to support proto v0.28 release.
- Updated to extism-pdk v1.

## 0.5.0

#### 🚀 Updates

- Updated to support proto v0.26 release.
- Improved error messages when a pre-built is not available.

#### ⚙️ Internal

- Updated dependencies.

## 0.4.0

#### 🚀 Updates

- Updated to support proto v0.24 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.3.0

#### 💥 Breaking

- Removed `--user` from global package installation via `proto install-global`. Packages are now installed into the tool directory for the current Python version: `.proto/tools/python/3.12.0/install/bin`.

#### ⚙️ Internal

- Updated dependencies.

## 0.2.0

#### 🚀 Updates

- Updated to support proto v0.22 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.1.2

#### ⚙️ Internal

- Temporarily disabling `python-build` functionality.

## 0.1.1

#### 🐞 Fixes

- Potentially fixed a WASM memory issue.

## 0.1.0

#### 🚀 Updates

- Updated to support proto v0.20 release.

#### ⚙️ Internal

- Updated dependencies.

## 0.0.2

#### ⚙️ Internal

- Updated dependencies.

## 0.0.1

#### 🎉 Release

- Initial release!

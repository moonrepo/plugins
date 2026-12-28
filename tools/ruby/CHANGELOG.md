# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.4.0

#### 💥 Breaking

- Requires proto v0.64 or later.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Versions are now loaded with proto's `load_tool_versions` host function, so another Git
  repository or index can be configured with `[tools.ruby.versions-source]`.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed `.ruby-version` files with the `ruby-` prefix (written by RVM, and accepted by rbenv and
  chruby) failing to resolve, like `ruby-3.4.5`. Files for other engines, like `jruby-9.4.5.0`, are
  now ignored with a warning instead of failing.

#### ⚙️ Internal

- Version files are now read from their path, as the `content` input is deprecated.

## 0.3.0

#### 🚀 Updates

- Updated pre-builts to reference our new API: https://registry.moonrepo.app/releases/ruby
- Added a new config setting `use-latest-build`, that will resolve a version to use the latest available build (trailing `+`) when one exists, and no build was provided in the original version.

## 0.2.10

#### 🐞 Fixes

- Fixed build from source returning a prebuilt archive.

## 0.2.9

#### 🚀 Updates

- Added support for installing portable Ruby binaries from `jdx/ruby` when available.
- Updated to support proto v0.60 release.

## 0.2.8

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.2.7

#### 🚀 Updates

- Updated build from source system dependencies and added `apk` (Alpine) support.

## 0.2.6

#### 🚀 Updates

- Updated to support proto v0.55 release.

## 0.2.5

#### 🚀 Updates

- Added `irb` shim support.

## 0.2.4

#### 🚀 Updates

- Updated to support proto v0.53 release.

## 0.2.3

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.2.2

#### ⚙️ Internal

- Updated dependencies.

## 0.2.1

#### 🚀 Updates

- Updated to support proto v0.47 release.

## 0.2.0

#### 🚀 Updates

- Updated to support proto v0.46 release.

## 0.1.0

#### 🎉 Release

- Initial release!

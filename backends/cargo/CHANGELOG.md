# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.2.0

#### 💥 Breaking

- Requires proto v0.64 or later.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Updated `cargo-binstall` detection to also find the executable on `PATH`, not just in `CARGO_HOME/bin`.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed the `latest` version resolving to a pre-release, as it was not set and proto used the highest version.

## 0.1.6

#### 🚀 Updates

- Added a `locked` config setting, which will be passed to install commands as `--locked`.

## 0.1.5

#### 🚀 Updates

- Updated to use helpers from the `lang_rust_common` crate.

## 0.1.4

#### 🐞 Fixes

- Fixed a Cargo features build issue.

## 0.1.3

#### 🚀 Updates

- Updated to use helpers from the `rust_tool`.

## 0.1.2

#### 🚀 Updates

- Updated to support proto v0.60 release.

## 0.1.1

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.1.0

#### 🎉 Release

- Initial release!

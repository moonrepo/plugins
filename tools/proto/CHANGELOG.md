# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.6.0

#### 💥 Breaking

- Requires proto v0.64 or later.

#### 🚀 Updates

- Updated to support proto v0.64 release.
- Versions are now loaded with proto's `load_tool_versions` host function, so another Git
  repository or index can be configured with `[tools.proto.versions-source]`.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed downloads of proto before v0.14.2, which failed verifying a checksum file that those
  releases don't publish, and before v0.8.3, whose file names include the version.

## 0.5.8

#### 🚀 Updates

- Updated to support proto v0.60 release.

## 0.5.7

#### 🚀 Updates

- Updated to support proto v0.59 release.

## 0.5.6

#### 🚀 Updates

- Updated to support proto v0.55 release.

## 0.5.5

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.5.4

#### ⚙️ Internal

- Updated dependencies.

## 0.5.3

#### 🐞 Fixes

- Reverted shims support.

## 0.5.2

#### 🚀 Updates

- Updated to support proto v0.47 release.

## 0.5.1

#### 🚀 Updates

- Enabled shims support.

## 0.5.0

#### 🚀 Updates

- Updated to support proto v0.46 release.

## 0.4.0

#### 🚀 Updates

- Added build from source support.

## 0.3.1

#### 🚀 Updates

- Updated dependencies.

## 0.3.0

#### 🚀 Updates

- Updated to support proto v0.42 release.

## 0.2.0

#### 🚀 Updates

- Updated to support proto v0.40 release.

## 0.1.1

#### 🐞 Fixes

- Filter out `version_spec` tags from versions list.
- Don't link bins/shims as it collides with the default install.

## 0.1.0

#### 🎉 Release

- Initial release!

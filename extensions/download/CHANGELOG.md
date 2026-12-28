# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 2.0.0

#### 🚀 Updates

- Updated to support moon v3 release.
- Files are now downloaded directly to disk, instead of being loaded into memory.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed the URL's query string and fragment being included in the file name.
- Fixed absolute `--dest` paths failing.
- Fixed values starting with `http` (without `://`), like `http:file.zip`, being accepted as URLs,
  and crashing.

## 1.0.4

#### 🚀 Updates

- Updated to support moon v2.6 release.

## 1.0.3

#### 🚀 Updates

- Updated to support moon v2.5 release.

## 1.0.2

#### 🚀 Updates

- Updated with latest moon v2 plugin APIs.

## 1.0.1

#### 🚀 Updates

- Updated with moon v2 plugin APIs.

## 1.0.0

#### 🚀 Updates

- Official major release for moon v2.

## 0.0.11

#### ⚙️ Internal

- Enabled experimental trace logging.
- Updated dependencies.

## 0.0.10

#### ⚙️ Internal

- Updated dependencies.

## 0.0.9

#### 🚀 Updates

- Updated dependencies.

## 0.0.8

#### 🚀 Updates

- Updated dependencies.

## 0.0.7

#### 🚀 Updates

- Added `register_extension` API.

## 0.0.6

#### 🚀 Updates

- Updated dependencies.

## 0.0.5

#### ⚙️ Internal

- Re-publish failed release.

## 0.0.4

#### 🚀 Updates

- Updated dependencies.

## 0.0.3

#### 🚀 Updates

- Updated dependencies.

## 0.0.2

#### 🚀 Updates

- Updated dependencies.

## 0.0.1

#### 🚀 Updates

- Initial release!

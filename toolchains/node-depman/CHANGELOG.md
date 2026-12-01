# Changelog

## Unreleased

#### 🚀 Updates

- Dependencies are now installed (and deduped), and the `packageManager` field in `package.json`
  synced, by this toolchain instead of the JavaScript toolchain, when its `packageManager` is this
  package manager, in the dependencies root that it locates. Requires moon v3.
- Panics now report their message, instead of an `unreachable` WASM trap error.

## 1.1.1

#### 🚀 Updates

- Updated to support moon v2.6 release.

## 1.1.0

#### 🚀 Updates

- Added unstable support for [Nub](https://nubjs.com/).

## 1.0.4

#### 🚀 Updates

- Updated to support moon v2.5 release.

## 1.0.3

#### 🚀 Updates

- Updated to always include the "shared globals" directory.

## 1.0.2

#### 🚀 Updates

- Updated with latest moon v2 plugin APIs.

## 1.0.1

#### 🚀 Updates

- Updated with moon v2 plugin APIs.

## 1.0.0

#### 🚀 Updates

- Official major release for moon v2.

## 0.2.0

#### 🚀 Updates

- Updated to support moon v1.41.

## 0.1.1

#### 🚀 Updates

- Removed globals directory injection as this happens in moon directly.

## 0.1.0

#### 🚀 Updates

- Initial release!

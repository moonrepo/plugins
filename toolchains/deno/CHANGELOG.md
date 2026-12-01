# Changelog

## Unreleased

#### 🚀 Updates

- Dependencies are now installed by this toolchain instead of the JavaScript toolchain, when its
  `packageManager` is `deno`, in the dependencies root that it locates. Requires moon v3.
- Panics now report their message, instead of an `unreachable` WASM trap error.

#### 🐞 Fixes

- Fixed the globals directory not being on `PATH` for tasks when `DENO_INSTALL_ROOT` ends with
  `bin`, which Deno v2.2.11+ uses as-is instead of its `bin` subdirectory. The same applies to
  `DENO_HOME`.
- Fixed a version that can't be parsed in `deno.json` failing every task hash. The version is now
  skipped.

## 1.1.3

#### 🚀 Updates

- Added `bins.*.args` support, which are passed to `deno install` before the module, for example to grant additional permissions.

## 1.1.2

#### 🚀 Updates

- Updated to support moon v2.6 release.

## 1.1.1

#### 🚀 Updates

- Updated to support moon v2.5 release.

## 1.1.0

#### 🚀 Updates

- Added Deno v2.8 catalogs support.

## 1.0.3

#### 🚀 Updates

- Updated with latest moon v2 plugin APIs.

## 1.0.2

#### 🐞 Fixes

- API compatibility.

## 1.0.1

#### 🚀 Updates

- Updated with moon v2 plugin APIs.

## 1.0.0

#### 🚀 Updates

- Official major release for moon v2.

## 0.1.0

#### 🚀 Updates

- Initial release!

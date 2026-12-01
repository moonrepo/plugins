# Changelog

## Unreleased

#### 🚀 Updates

- The venv is now created, and dependencies installed, by this toolchain instead of the Python
  toolchain, when its `packageManager` is `uv` or `uv-pip`. `uv-pip` still installs with the pip
  toolchain's `installArgs`. Requires moon v3.
- Task commands that run `uvx` are now detected.
- Panics now report their message, instead of an `unreachable` WASM trap error.

## 0.1.6

#### 🚀 Updates

- Updated to support moon v2.6 release.

## 0.1.5

#### 🚀 Updates

- Ensures that Python is installed before setting up this toolchain.

## 0.1.4

#### 🚀 Updates

- Updated to support moon v2.5 release.

## 0.1.3

#### 🐞 Fixes

- Fixed this toolchain not depending on Python.

## 0.1.2

#### 🚀 Updates

- Updated with latest moon v2 plugin APIs.

## 0.1.1

#### 🚀 Updates

- Updated with moon v2 plugin APIs.

## 0.1.0

#### 🚀 Updates

- Initial release!

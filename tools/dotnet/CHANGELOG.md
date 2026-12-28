# Changelog

## Unreleased

#### ⚙️ Internal

- Initial changes for the moonrepo -> Titon rebrand.

## 0.1.0

#### 🚀 Updates

Initial release of the .NET proto plugin:

- Installs .NET SDKs from Microsoft's published archives, verified against the
  SHA512 in the official release metadata. On Apple silicon, SDKs before 6.0
  install the x64 build, as `dotnet-install.sh` does.
- Resolves versions from the release metadata rather than git tags, so every
  published SDK back to 1.0 is available, previews included.
- `lts`, `sts` and `preview` aliases follow .NET's release cadence, and are
  resolved from the release index alone rather than by listing every channel.
- Detects `global.json`, mapping `sdk.version` and `rollForward` onto a
  version requirement the way the .NET host reads them: comments are allowed,
  `rollForward` is case-insensitive, and a file whose SDK settings the host
  ignores pins nothing. `proto pin --tool-native` and `proto unpin` write
  `sdk.version` back into it, for fully qualified versions.
- Exports `DOTNET_ROOT` for `proto activate`, `proto run` and the shims, so
  MSBuild, the SDK resolvers and global tools find the SDK, and puts global
  tools (`~/.dotnet/tools`) on `PATH`.
- Warns when a channel pin such as `8.0` spans SDK feature bands, since the
  highest is selected, and points at the compound requirement that pins a
  single band.

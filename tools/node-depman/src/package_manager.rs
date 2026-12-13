#![allow(dead_code)]

use crate::config::DEFAULT_REGISTRY;
use crate::yarn_compat::*;
use npmrc_config_rs::{
    Credentials, LoadOptions, NpmrcConfig, nerf_dart, registry::parse_registry_url,
};
use proto_pdk::{
    AnyResult, HostArch, HostEnvironment, HostLibc, HostOS, PluginError, VersionSpec, VirtualPath,
    get_host_environment, get_plugin_id,
};
use rustc_hash::FxHashMap;
use starbase_utils::{fs::find_upwards, yaml};
use tool_common::append_env_bin_dir;

#[derive(Debug, PartialEq)]
pub enum PackageManager {
    Npm,

    Nub,

    Pnpm,
    // Major changes / New shims
    Pnpm11,
    // Rust based
    Pnpm12,

    Yarn1,
    // Major rewrite with different APIs / PNP
    Yarn2to5,
    // Rust based
    Yarn6,
}

impl PackageManager {
    pub fn detect() -> AnyResult<PackageManager> {
        let id = get_plugin_id()?;

        Ok(if id.to_lowercase().contains("yarn") {
            Self::Yarn1
        } else if id.to_lowercase().contains("pnpm") {
            Self::Pnpm
        } else if id.to_lowercase().contains("nub") {
            Self::Nub
        } else {
            Self::Npm
        })
    }

    pub fn detect_from_version(version: &VersionSpec) -> AnyResult<PackageManager> {
        let mut manager = Self::detect()?;

        if manager == Self::Pnpm {
            manager = match version {
                VersionSpec::Canary => Self::Pnpm12,
                VersionSpec::Alias(alias) => {
                    if alias == "latest" || alias == "next" {
                        Self::Pnpm12
                    } else {
                        Self::Pnpm
                    }
                }
                VersionSpec::Version(version) => {
                    if version.major >= 12 {
                        Self::Pnpm12
                    } else if version.major >= 11 {
                        Self::Pnpm11
                    } else {
                        Self::Pnpm
                    }
                }
            };
        } else if manager == Self::Yarn1 {
            manager = match version {
                VersionSpec::Canary => Self::Yarn6,
                VersionSpec::Alias(alias) => {
                    if alias == "classic" || alias == "legacy" {
                        Self::Yarn1
                    } else if alias == "rust" || alias == "zpm" {
                        Self::Yarn6
                    } else {
                        Self::Yarn2to5
                    }
                }
                VersionSpec::Version(version) => {
                    if version.major >= 6 {
                        Self::Yarn6
                    } else if version.major >= 2 {
                        Self::Yarn2to5
                    } else {
                        Self::Yarn1
                    }
                }
            };
        }

        Ok(manager)
    }

    pub fn is_npm(&self) -> bool {
        matches!(self, Self::Npm)
    }

    pub fn is_nub(&self) -> bool {
        matches!(self, Self::Nub)
    }

    pub fn is_pnpm(&self) -> bool {
        matches!(self, Self::Pnpm | Self::Pnpm11 | Self::Pnpm12)
    }

    pub fn is_yarn(&self) -> bool {
        matches!(self, Self::Yarn1 | Self::Yarn2to5 | Self::Yarn6)
    }

    pub fn is_rust_based(&self) -> bool {
        matches!(self, Self::Nub | Self::Pnpm12 | Self::Yarn6)
    }

    pub fn get_bin_name(&self) -> String {
        match self {
            Self::Npm => "npm".into(),
            Self::Nub => "nub".into(),
            Self::Pnpm | Self::Pnpm11 | Self::Pnpm12 => "pnpm".into(),
            Self::Yarn1 | Self::Yarn2to5 | Self::Yarn6 => "yarn".into(),
        }
    }

    pub fn get_package_name(&self) -> String {
        match self {
            Self::Nub => "@nubjs/nub".into(),
            Self::Yarn2to5 => "@yarnpkg/cli-dist".into(),
            _ => self.get_bin_name(),
        }
    }

    pub fn get_package_name_for_download(&self, env: &HostEnvironment) -> AnyResult<String> {
        // pnpm v12.4+ also publishes these targets
        let is_pnpm12 = self == &Self::Pnpm12;

        let arch = match env.arch {
            HostArch::Arm64 => "arm64",
            HostArch::X64 => "x64",
            HostArch::Powerpc64 if is_pnpm12 => "ppc64",
            HostArch::Riscv64 if is_pnpm12 => "riscv64",
            HostArch::S390x if is_pnpm12 => "s390x",
            other => {
                return Err(PluginError::UnsupportedArch {
                    tool: self.get_bin_name(),
                    arch: other.to_string(),
                }
                .into());
            }
        };

        let os = match env.os {
            HostOS::MacOS => "darwin",
            HostOS::Linux => "linux",
            HostOS::Windows => "win32",
            HostOS::FreeBSD if is_pnpm12 && env.arch == HostArch::X64 => "freebsd",
            other => {
                return Err(PluginError::UnsupportedOS {
                    tool: self.get_bin_name(),
                    os: other.to_string(),
                }
                .into());
            }
        };

        match self {
            Self::Nub => {
                let mut name = format!("@nubjs/nub-{os}-{arch}");

                if env.libc == HostLibc::Musl {
                    name.push_str("-musl");
                }

                Ok(name)
            }
            Self::Pnpm12 => {
                let mut name = format!("@pnpm/exe.{os}-{arch}");

                if env.libc == HostLibc::Musl {
                    name.push_str("-musl");
                }

                Ok(name)
            }
            _ => Ok(self.get_package_name()),
        }
    }

    pub fn get_global_lookup_dirs(&self, env: &HostEnvironment) -> AnyResult<Vec<String>> {
        // npm links global bins directly into its prefix on Windows,
        // which defaults to the Node.js directory (it has no `bin` there)
        let npm_on_windows = self.is_npm() && env.os.is_windows();
        let bin = if npm_on_windows { "" } else { "/bin" };

        let mut dirs: Vec<String> = vec![
            if npm_on_windows {
                "$PREFIX".into()
            } else {
                append_env_bin_dir("PREFIX")?
            },
            "$PREFIX/shims".into(),
            format!("$PROTO_HOME/tools/node/$PROTO_NODE_VERSION{bin}"),
        ];

        match self {
            // https://docs.npmjs.com/cli/v11/configuring-npm/folders#executables
            // https://github.com/npm/cli/blob/latest/workspaces/config/lib/index.js#L339
            Self::Npm => {
                for var in ["NPM_CONFIG_PREFIX", "npm_config_prefix"] {
                    dirs.push(if npm_on_windows {
                        format!("${var}")
                    } else {
                        append_env_bin_dir(var)?
                    });
                }

                dirs.push("$TOOL_DIR/shims".into());
            }
            // Since v0.9, nub links bins into the `globalBinDir` setting,
            // or else the shared user bin directory
            // https://github.com/nubjs/nub/blob/main/vendor/aube/crates/aube/src/commands/global.rs
            Self::Nub => {
                dirs.push("$NPM_CONFIG_GLOBAL_BIN_DIR".into());
                dirs.push("$XDG_BIN_HOME".into());
                dirs.push("$XDG_DATA_HOME/../bin".into());
                dirs.push("$HOME/.local/bin".into());
            }
            // https://pnpm.io/npmrc#global-bin-dir
            // https://github.com/pnpm/pnpm/blob/v10.34.9/config/config/src/dirs.ts
            // https://github.com/pnpm/pnpm/blob/v11.28.9/pnpm11/config/reader/src/getConfig/globalInstall.ts
            Self::Pnpm | Self::Pnpm11 | Self::Pnpm12 => {
                // v11+ links bins into a `bin` folder of its home directory
                let has_bin = self != &Self::Pnpm;

                dirs.push(if has_bin {
                    append_env_bin_dir("PNPM_HOME")?
                } else {
                    "$PNPM_HOME".into()
                });

                let mut homes = vec![];

                if env.os.is_windows() {
                    homes.push("$LOCALAPPDATA/pnpm");
                } else {
                    homes.push("$XDG_DATA_HOME/pnpm");
                    homes.push(if env.os.is_mac() {
                        "$HOME/Library/pnpm"
                    } else {
                        "$HOME/.local/share/pnpm"
                    });
                }

                let bin = if has_bin { "/bin" } else { "" };

                dirs.extend(homes.into_iter().map(|home| format!("{home}{bin}")));
            }
            // https://github.com/yarnpkg/yarn/blob/master/src/cli/commands/global.js#L84
            Self::Yarn1 | Self::Yarn2to5 | Self::Yarn6 => {
                dirs.push(append_env_bin_dir("YARN_PREFIX")?);

                if env.os.is_windows() {
                    dirs.push("$LOCALAPPDATA/Yarn/bin".into());
                }

                dirs.push("$HOME/.yarn/bin".into());
            }
        }

        if env.os.is_windows() {
            return Ok(dirs.into_iter().map(|dir| dir.replace("/", "\\")).collect());
        }

        Ok(dirs)
    }

    pub fn get_http_headers(
        &self,
        registry_url: &str,
        working_dir: &VirtualPath,
    ) -> AnyResult<FxHashMap<String, String>> {
        let mut headers = FxHashMap::default();
        let url = parse_registry_url(registry_url)?;

        let credentials = match self {
            Self::Npm | Self::Nub | Self::Pnpm | Self::Pnpm11 | Self::Pnpm12 => {
                let env = get_host_environment()?;
                let rc = NpmrcConfig::load_with_options(LoadOptions {
                    cwd: Some(working_dir.into()),
                    global_prefix: None,
                    // ADR-0010.5
                    user_config: Some(env.home_dir.join(".npmrc").to_path_buf()),
                    skip_project: false,
                    skip_user: false,
                    skip_global: true,
                })?;

                rc.credentials_for(&url)
            }
            Self::Yarn1 | Self::Yarn2to5 | Self::Yarn6 => {
                if let Some(rc_path) = find_upwards(".yarnrc.yml", working_dir) {
                    let mut rc: YarnRcYaml = yaml::read_file(rc_path)?;
                    let registry_shorthand = nerf_dart(&url);
                    let registry_shorthand_without_slash = registry_shorthand.trim_end_matches('/');

                    let (token, basic) =
                        if let Some(config) = rc.npm_registries.remove(&registry_shorthand) {
                            (config.npm_auth_token, config.npm_auth_ident)
                        } else if let Some(config) =
                            rc.npm_registries.remove(registry_shorthand_without_slash)
                        {
                            (config.npm_auth_token, config.npm_auth_ident)
                        } else if rc.npm_registry_server.as_ref().is_none_or(|server| {
                            registry_url == server || registry_url == DEFAULT_REGISTRY
                        }) {
                            (rc.npm_auth_token, rc.npm_auth_ident)
                        } else {
                            (None, None)
                        };

                    if let Some(token) = token {
                        Some(Credentials::Token { token, cert: None })
                    } else if let Some(basic) = basic
                        && let Some((user, pass)) = basic.split_once(':')
                    {
                        Some(Credentials::BasicAuth {
                            username: user.into(),
                            password: pass.into(),
                            cert: None,
                        })
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        };

        // https://github.com/npm/registry/blob/main/docs/user/authentication.md
        if let Some(creds) = credentials {
            match &creds {
                Credentials::Token { token, .. } => {
                    headers.insert("Authorization".into(), format!("Bearer {token}"));
                }
                Credentials::BasicAuth { .. } | Credentials::LegacyAuth { .. } => {
                    if let Some(encoded) = creds.basic_auth_header() {
                        headers.insert("Authorization".into(), format!("Basic {encoded}"));
                    }
                }
                Credentials::ClientCertOnly(_) => {}
            };
        }

        Ok(headers)
    }
}

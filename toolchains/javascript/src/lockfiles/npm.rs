use moon_pdk_api::{
    AnyResult, LockDependency, ParseLockOutput, UnresolvedVersionSpec, VersionSpec, VirtualPath,
};
use npm_ecosystem::{PackageLockDependenciesMap, PackageLockJson, VersionProtocol};
use starbase_utils::json::{self, JsonValue};

fn update_lock_dep_with_version(version: VersionProtocol, dep: &mut LockDependency) {
    match version {
        VersionProtocol::Range(range) => {
            dep.req = Some(UnresolvedVersionSpec::Range(range));
        }
        VersionProtocol::Requirement(req) => {
            dep.req = Some(UnresolvedVersionSpec::Requirement(req));
        }
        VersionProtocol::Version(ver) => {
            dep.version = Some(VersionSpec::Version(ver));
        }
        other => {
            dep.meta = Some(other.to_string());
        }
    };
}

pub fn parse_package_lock_json(path: &VirtualPath, output: &mut ParseLockOutput) -> AnyResult<()> {
    let content: JsonValue = json::read_file(path)?;
    let lock = PackageLockJson::from_value(content)?;

    // >= v2
    if let Some(packages) = lock.packages {
        // moon uses the first version that satisfies a range,
        // so hoisted packages must come before nested ones
        let mut packages = packages.into_iter().collect::<Vec<_>>();
        packages.sort_by_key(|(path, _)| path.rfind("node_modules/") != Some(0));

        for (path, pkg) in packages {
            // The root package has no path, and linked packages have no version or data
            if path.is_empty() || pkg.link.unwrap_or_default() {
                continue;
            }

            let name = match path.rsplit_once("node_modules/") {
                // Extract "b" from "node_modules/a/node_modules/b", and ignore the
                // package's name, as manifests declare an alias and not its real name
                Some((_, name)) => name.to_owned(),
                // Workspace packages use the file path as the key
                None => pkg.name.unwrap_or(path),
            };

            output
                .dependencies
                .entry(name)
                .or_default()
                .push(LockDependency {
                    hash: pkg.integrity,
                    version: pkg.version.map(VersionSpec::Version),
                    ..Default::default()
                });
        }
    }
    // <= v1
    else if let Some(dependencies) = lock.dependencies {
        fn add_deps(
            deps: PackageLockDependenciesMap,
            output: &mut ParseLockOutput,
        ) -> AnyResult<()> {
            let mut nested_deps = vec![];

            for (name, dep) in deps {
                nested_deps.extend(dep.dependencies);

                let mut entry = LockDependency {
                    hash: dep.integrity,
                    ..Default::default()
                };

                if let Some(version) = dep.version {
                    update_lock_dep_with_version(version, &mut entry);
                }

                output.dependencies.entry(name).or_default().push(entry);
            }

            // After the hoisted packages, like above
            for deps in nested_deps {
                add_deps(deps, output)?;
            }

            Ok(())
        }

        add_deps(dependencies, output)?;
    }

    Ok(())
}

use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;
use toolchain_common::debug;

type Targets = BTreeMap<String, BTreeMap<String, NugetLockEntry>>;

/// A NuGet `packages.lock.json` file.
///
/// Shape: `{ "version": 1, "dependencies": { "<tfm>": { "<PackageName>":
/// { "type", "requested", "resolved", "contentHash", ... } } } }`
#[derive(Debug, Default, Deserialize)]
pub struct NugetLockFile {
    #[serde(default)]
    pub version: u32,

    #[serde(default, deserialize_with = "skip_invalid_entries")]
    pub dependencies: Targets,
}

// ADR-0008.5: Skip an entry that can't be parsed, instead of failing the whole lockfile
fn skip_invalid_entries<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Targets, D::Error> {
    let targets =
        BTreeMap::<String, BTreeMap<String, serde_json::Value>>::deserialize(deserializer)?;

    Ok(targets
        .into_iter()
        .map(|(target, entries)| {
            let entries = entries
                .into_iter()
                .filter_map(|(name, entry)| {
                    serde_json::from_value(entry)
                        .inspect_err(|error| {
                            debug!("Skipping {name} ({target}) in packages.lock.json: {error}")
                        })
                        .ok()
                        .map(|entry| (name, entry))
                })
                .collect();

            (target, entries)
        })
        .collect())
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NugetLockEntry {
    /// "Direct", "Transitive", "Project", or "CentralTransitive".
    #[serde(default, rename = "type")]
    pub dep_type: String,

    #[serde(default)]
    pub requested: Option<String>,

    #[serde(default)]
    pub resolved: Option<String>,

    #[serde(default)]
    pub content_hash: Option<String>,
}

pub fn parse_lock_file(content: &str) -> Result<NugetLockFile, serde_json::Error> {
    serde_json::from_str(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
  "version": 1,
  "dependencies": {
    "net8.0": {
      "Newtonsoft.Json": {
        "type": "Direct",
        "requested": "[13.0.3, )",
        "resolved": "13.0.3",
        "contentHash": "HrC5BXdl00IP9zeV+0Z848QWPAoCr9P3bDEZguI+gkLcBKAOxix/tLEAAHC+UvDNPv4a2d18lOReHMOagPa+zQ=="
      },
      "App": {
        "type": "Project",
        "dependencies": {
          "Lib": "[1.0.0, )"
        }
      }
    },
    "net9.0": {
      "Newtonsoft.Json": {
        "type": "Direct",
        "requested": "[13.0.3, )",
        "resolved": "13.0.3",
        "contentHash": "HrC5BXdl00IP9zeV+0Z848QWPAoCr9P3bDEZguI+gkLcBKAOxix/tLEAAHC+UvDNPv4a2d18lOReHMOagPa+zQ=="
      }
    }
  }
}"#;

    #[test]
    fn parses_lock_file() {
        let lock = parse_lock_file(SAMPLE).unwrap();

        assert_eq!(lock.version, 1);
        assert_eq!(lock.dependencies.len(), 2);

        let net8 = &lock.dependencies["net8.0"];
        let newtonsoft = &net8["Newtonsoft.Json"];

        assert_eq!(newtonsoft.dep_type, "Direct");
        assert_eq!(newtonsoft.requested.as_deref(), Some("[13.0.3, )"));
        assert_eq!(newtonsoft.resolved.as_deref(), Some("13.0.3"));
        assert!(
            newtonsoft
                .content_hash
                .as_deref()
                .unwrap()
                .starts_with("HrC5")
        );

        // Project-type entries carry no resolved version/hash.
        let project = &net8["App"];
        assert_eq!(project.dep_type, "Project");
        assert!(project.resolved.is_none());
    }

    #[test]
    fn skips_entries_that_cant_be_parsed() {
        let lock = parse_lock_file(
            r#"{
              "version": 1,
              "dependencies": {
                "net8.0": {
                  "Broken": { "type": null, "resolved": 13 },
                  "Newtonsoft.Json": { "type": "Direct", "resolved": "13.0.3" }
                }
              }
            }"#,
        )
        .unwrap();

        let net8 = &lock.dependencies["net8.0"];

        assert!(!net8.contains_key("Broken"));
        assert_eq!(net8["Newtonsoft.Json"].resolved.as_deref(), Some("13.0.3"));
    }

    #[test]
    fn tolerates_empty_file_shape() {
        let lock = parse_lock_file("{}").unwrap();

        assert_eq!(lock.version, 0);
        assert!(lock.dependencies.is_empty());
    }
}

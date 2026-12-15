use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Clippy {
    too_many_lines_threshold: Option<u64>,
    #[serde(default)]
    disallowed_types: Vec<Ban>,
    #[serde(default)]
    disallowed_methods: Vec<Ban>,
}

#[derive(Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
struct Ban {
    path: String,
    reason: String,
}

fn read(path: &Path) -> Clippy {
    let text = std::fs::read_to_string(path).unwrap();
    toml_edit::de::from_str(&text).unwrap()
}

#[test]
fn each_crates_clippy_config_keeps_every_rule_of_the_workspaces() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let root = read(&crates.parent().unwrap().join("clippy.toml"));
    let mut checked = 0;
    for entry in std::fs::read_dir(crates).unwrap() {
        let file = entry.unwrap().path().join("clippy.toml");
        if !file.exists() {
            continue;
        }
        let own = read(&file);
        assert_eq!(
            own.too_many_lines_threshold, root.too_many_lines_threshold,
            "{file:?}"
        );
        for ban in &root.disallowed_types {
            assert!(own.disallowed_types.contains(ban), "{file:?}: {ban:?}");
        }
        for ban in &root.disallowed_methods {
            assert!(own.disallowed_methods.contains(ban), "{file:?}: {ban:?}");
        }
        checked += 1;
    }
    assert!(checked > 0);
}

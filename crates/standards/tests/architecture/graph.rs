use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

const PACKAGES: [&str; 4] = ["cli", "cli-core", "factory-daemon", "standards"];

pub(super) fn validate(metadata: &Value) -> Vec<String> {
    let mut failures = Vec::new();
    let packages = metadata["packages"].as_array().expect("packages array");
    let workspace = metadata["workspace_members"]
        .as_array()
        .expect("workspace_members array");
    let members: BTreeMap<_, _> = packages
        .iter()
        .filter(|package| workspace.contains(&package["id"]))
        .map(|package| (package["name"].as_str().expect("package name"), package))
        .collect();
    let actual: Vec<_> = members.keys().copied().collect();
    if actual != PACKAGES || workspace.len() != PACKAGES.len() {
        failures.push(format!(
            "workspace members: expected {PACKAGES:?}, got {actual:?}"
        ));
    }

    for (&name, package) in &members {
        let manifest = format!("crates/{name}/Cargo.toml");
        if !Path::new(
            package["manifest_path"]
                .as_str()
                .expect("package manifest path"),
        )
        .ends_with(&manifest)
        {
            failures.push(format!("{name}: expected manifest at {manifest}"));
        }
        let expected: &[(&str, bool)] = match name {
            "cli" => &[
                ("cli-core", false),
                ("factory-daemon", true),
                ("standards", true),
            ],
            "factory-daemon" => &[("cli-core", false)],
            "standards" => &[("cli-core", false)],
            _ => &[],
        };
        let mut edges = BTreeSet::new();
        for dep in package["dependencies"]
            .as_array()
            .expect("dependencies array")
        {
            let target = dep["name"].as_str().expect("dependency name");
            if target == "factory"
                || target.starts_with("ailura-factory")
                || matches!(target, "versioning" | "standard-domain" | "tools")
            {
                failures.push(format!(
                    "{name} -> {target}: obsolete or foreign dependency"
                ));
            }
            // Check every kind of dependency; target-specific/build/test/renamed
            // variants are not an escape from the declared workspace graph.
            if dep["path"].is_string() || PACKAGES.contains(&target) || members.contains_key(target)
            {
                let optional = dep["optional"].as_bool().expect("dependency optionality");
                edges.insert((target, optional));
                let path_is_member = dep["path"]
                    .as_str()
                    .is_some_and(|path| Path::new(path).ends_with(format!("crates/{target}")));
                if !expected.contains(&(target, optional))
                    || !dep["kind"].is_null()
                    || !dep["target"].is_null()
                    || !dep["rename"].is_null()
                    || !path_is_member
                {
                    failures.push(format!("{name} -> {target}: forbidden workspace edge"));
                }
            }
        }
        for edge in expected {
            if !edges.contains(edge) {
                failures.push(format!(
                    "{name} -> {}: required workspace edge missing",
                    edge.0
                ));
            }
        }
    }

    if let Some(cli) = members.get("cli") {
        let features = &cli["features"];
        if features["standards"] != serde_json::json!(["dep:standards"])
            || features["factory"] != serde_json::json!(["dep:factory-daemon"])
            || !features["default"]
                .as_array()
                .is_some_and(|default| default.contains(&Value::from("standards")))
            || features["default"]
                .as_array()
                .is_some_and(|default| default.contains(&Value::from("factory")))
        {
            failures.push(
                "cli: standards is the only default feature; factory is opt-in behind dep:factory-daemon"
                    .into(),
            );
        }
        if features.as_object().is_some_and(|features| {
            features.iter().any(|(name, values)| {
                name != "standards"
                    && name != "factory"
                    && values.as_array().is_some_and(|values| {
                        values.iter().filter_map(Value::as_str).any(|value| {
                            value == "dep:standards"
                                || value.starts_with("standards/")
                                || value == "dep:factory-daemon"
                                || value.starts_with("factory-daemon/")
                        })
                    })
            })
        }) {
            failures.push("cli: a feature bypasses the standards or factory feature".into());
        }
    }
    failures
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    fn dependency(name: &str, optional: bool) -> Value {
        json!({"name": name, "optional": optional, "path": format!("/repo/crates/{name}")})
    }

    fn baseline() -> Value {
        let package = |name, dependencies: Vec<Value>| {
            json!({"name": name, "id": name,
                "manifest_path": format!("/repo/crates/{name}/Cargo.toml"),
                "dependencies": dependencies})
        };
        let mut cli = package(
            "cli",
            vec![
                dependency("cli-core", false),
                dependency("factory-daemon", true),
                dependency("standards", true),
            ],
        );
        cli["features"] = json!({
            "default": ["standards"],
            "standards": ["dep:standards"],
            "factory": ["dep:factory-daemon"]
        });
        json!({
            "workspace_members": ["cli", "cli-core", "factory-daemon", "standards"],
            "packages": [
                cli,
                package("cli-core", vec![]),
                package("factory-daemon", vec![dependency("cli-core", false)]),
                package("standards", vec![dependency("cli-core", false)])
            ]
        })
    }

    #[test]
    fn detects_obsolete_member_forbidden_edges_and_feature_bypasses() {
        assert!(super::validate(&baseline()).is_empty());

        let mut obsolete = baseline();
        obsolete["workspace_members"]
            .as_array_mut()
            .unwrap()
            .push(json!("versioning"));
        obsolete["packages"].as_array_mut().unwrap().push(json!({
            "id": "versioning", "name": "versioning",
            "manifest_path": "/repo/crates/versioning/Cargo.toml", "dependencies": []
        }));
        assert!(
            super::validate(&obsolete)
                .iter()
                .any(|error| error.contains("workspace members"))
        );

        for (index, pkg, target) in [
            (1, "cli-core", "standards"),
            (2, "factory-daemon", "standards"),
            (3, "standards", "factory-daemon"),
            (0, "cli", "tools"),
        ] {
            let mut illegal = baseline();
            illegal["packages"][index]["dependencies"]
                .as_array_mut()
                .unwrap()
                .push(dependency(target, false));
            assert!(
                super::validate(&illegal)
                    .iter()
                    .any(|error| error.contains(&format!("{pkg} -> {target}"))),
                "expected edge violation for {pkg} -> {target}"
            );
        }

        let mut required = baseline();
        required["packages"][0]["dependencies"][2]["optional"] = json!(false);
        assert!(
            super::validate(&required)
                .iter()
                .any(|error| error.contains("cli -> standards"))
        );

        let mut bypass = baseline();
        bypass["packages"][0]["features"]["hidden"] = json!(["dep:standards"]);
        assert!(
            super::validate(&bypass)
                .iter()
                .any(|error| error.contains("bypasses"))
        );

        let mut factory_default = baseline();
        factory_default["packages"][0]["features"]["default"]
            .as_array_mut()
            .unwrap()
            .push(json!("factory"));
        assert!(
            super::validate(&factory_default)
                .iter()
                .any(|error| error.contains("opt-in"))
        );
    }
}

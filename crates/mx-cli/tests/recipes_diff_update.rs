//! `mx add` records the recipe lock, and `mx recipes diff` / `mx recipes
//! update` read it, end to end against the real binary and the shipped
//! `rust-api` recipe (which runs no scaffolder, so the test needs no network).
//! The comparison rules themselves are covered in
//! `crates/mx-lib/tests/recipe_lock.rs` (bd:mech-crate-p6j).

use std::path::{Path, PathBuf};
use std::process::Output;

use assert_cmd::Command;

const LOCK: &str = "docker/.config/recipe-lock.json";
const DOCKERFILE: &str = "docker/dockerfiles/api/app";
const COMPOSE: &str = "docker/compose/api.yml";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("crates/mx-cli sits two levels below the repo root")
        .to_path_buf()
}

struct Sandbox {
    _home: tempfile::TempDir,
    _work: tempfile::TempDir,
    home: PathBuf,
    project: PathBuf,
}

impl Sandbox {
    /// `mx new shop` then `mx add api --recipe rust-api`.
    fn with_api_service() -> Self {
        let home = tempfile::tempdir().expect("setup: home tempdir");
        // `mx new` refuses to run until `mx init` has installed templates.
        std::fs::create_dir_all(home.path().join(".mech-crate/templates/recipes"))
            .expect("setup: fake mx init marker");
        let work = tempfile::tempdir().expect("setup: work tempdir");
        let sandbox = Self {
            home: home.path().to_path_buf(),
            project: work.path().join("shop"),
            _home: home,
            _work: work,
        };
        let out = sandbox.mx_in(
            sandbox.project.parent().unwrap(),
            &["new", "shop", "--no-prompt"],
        );
        assert!(out.status.success(), "mx new: {}", text(&out));
        let out = sandbox.mx(&["add", "api", "--recipe", "rust-api", "--no-prompt"]);
        assert!(out.status.success(), "mx add: {}", text(&out));
        assert!(
            text(&out).contains(LOCK),
            "mx add must say where it recorded the recipe: {}",
            text(&out)
        );
        sandbox
    }

    fn mx_in(&self, cwd: &Path, args: &[&str]) -> Output {
        Command::cargo_bin("mx")
            .expect("mx binary built")
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("MECH_CRATE_ROOT", repo_root())
            .env_remove("MX_HOME")
            .args(args)
            .output()
            .expect("setup: spawn mx")
    }

    fn mx(&self, args: &[&str]) -> Output {
        self.mx_in(&self.project, args)
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.project.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    fn write(&self, rel: &str, content: &str) {
        std::fs::write(self.project.join(rel), content).unwrap_or_else(|e| panic!("{rel}: {e}"));
    }
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_freshly_added_service_is_recorded_and_in_sync() {
    let sandbox = Sandbox::with_api_service();

    let lock: serde_json::Value = serde_json::from_str(&sandbox.read(LOCK)).expect("lock is JSON");
    let entry = &lock["services"]["api"];
    assert_eq!(entry["recipe"], "rust-api");
    assert_eq!(entry["mx_version"], env!("CARGO_PKG_VERSION"));
    assert!(entry["files"][DOCKERFILE]
        .as_str()
        .is_some_and(|h| h.len() == 64));

    let out = sandbox.mx(&["recipes", "diff", "api", "--exit-code"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("0 where the recipe differs"),
        "{}",
        text(&out)
    );
}

/// The update path this feature exists for: a recipe fix reaches a project
/// whose file is untouched, and a file the project edited is left alone.
#[test]
fn update_brings_in_a_recipe_change_and_keeps_a_local_edit() {
    let sandbox = Sandbox::with_api_service();
    let shipped_dockerfile = sandbox.read(DOCKERFILE);

    // Stand in for "the recipe changed since this service was added": the
    // project's file is an older render, and the lock's base agrees with it.
    let older = format!("{shipped_dockerfile}# line from an older recipe\n");
    sandbox.write(DOCKERFILE, &older);
    let mut lock: serde_json::Value = serde_json::from_str(&sandbox.read(LOCK)).unwrap();
    let older_hash = mx_lib::recipe::lock::hash_file(&sandbox.project.join(DOCKERFILE)).unwrap();
    lock["services"]["api"]["files"][DOCKERFILE] = serde_json::Value::String(older_hash);
    sandbox.write(LOCK, &serde_json::to_string_pretty(&lock).unwrap());
    // And the project edits its compose file.
    let edited_compose = format!("{}# local tweak\n", sandbox.read(COMPOSE));
    sandbox.write(COMPOSE, &edited_compose);

    let out = sandbox.mx(&["recipes", "diff", "api", "--exit-code"]);
    let shown = text(&out);
    assert_eq!(out.status.code(), Some(1), "drift must exit 1: {shown}");
    assert!(
        shown.contains("recipe changed") && shown.contains(DOCKERFILE),
        "{shown}"
    );
    assert!(
        shown.contains("edited locally") && shown.contains(COMPOSE),
        "{shown}"
    );
    assert!(shown.contains("-# line from an older recipe"), "{shown}");

    let out = sandbox.mx(&["recipes", "update", "api", "--dry-run"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(sandbox.read(DOCKERFILE), older, "a dry run writes nothing");

    // Not a terminal and no --yes: there is nobody to ask, so nothing is written.
    let out = sandbox.mx(&["recipes", "update", "api"]);
    let shown = text(&out);
    assert!(!out.status.success(), "{shown}");
    assert!(shown.contains("--yes"), "{shown}");
    assert_eq!(
        sandbox.read(DOCKERFILE),
        older,
        "a refused update writes nothing"
    );

    let out = sandbox.mx(&["recipes", "update", "api", "--yes"]);
    let shown = text(&out);
    assert!(out.status.success(), "{shown}");
    assert!(
        shown.contains("1 updated") && shown.contains("0 skipped"),
        "{shown}"
    );
    assert_eq!(sandbox.read(DOCKERFILE), shipped_dockerfile);
    assert_eq!(sandbox.read(COMPOSE), edited_compose);

    let out = sandbox.mx(&["recipes", "diff", "api", "--exit-code", "--stat"]);
    assert!(out.status.success(), "{}", text(&out));
}

/// A service added before the lock existed has to name its recipe, and then
/// one file can be taken from the recipe with `--only`.
#[test]
fn a_service_with_no_lock_entry_needs_its_recipe_named() {
    let sandbox = Sandbox::with_api_service();
    std::fs::remove_file(sandbox.project.join(LOCK)).unwrap();
    let shipped = sandbox.read(DOCKERFILE);
    sandbox.write(DOCKERFILE, "FROM scratch\n");

    let out = sandbox.mx(&["recipes", "diff", "api"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("--recipe"), "{}", text(&out));

    let out = sandbox.mx(&["recipes", "diff", "api", "--recipe", "rust-api", "--stat"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("differs"), "{}", text(&out));

    let out = sandbox.mx(&[
        "recipes", "update", "api", "--recipe", "rust-api", "--only", DOCKERFILE, "--yes",
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(sandbox.read(DOCKERFILE), shipped);
    assert_eq!(sandbox.read(&format!("{DOCKERFILE}.bak")), "FROM scratch\n");

    // Now recorded: the recipe no longer has to be named, and naming a
    // different one is refused.
    let out = sandbox.mx(&["recipes", "diff", "api", "--stat", "--exit-code"]);
    assert!(out.status.success(), "{}", text(&out));
    let out = sandbox.mx(&["recipes", "diff", "api", "--recipe", "zola"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("rust-api"), "{}", text(&out));
}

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
        let out = sandbox.mx(&["add", "api", "--blueprint", "rust-api", "--no-prompt"]);
        assert!(out.status.success(), "mx add: {}", text(&out));
        assert!(
            text(&out).contains(LOCK),
            "mx add must say where it recorded the blueprint: {}",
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

    let out = sandbox.mx(&["blueprints", "diff", "api", "--exit-code"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("0 where the blueprint differs"),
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
    let older = format!("{shipped_dockerfile}# line from an older blueprint\n");
    sandbox.write(DOCKERFILE, &older);
    let mut lock: serde_json::Value = serde_json::from_str(&sandbox.read(LOCK)).unwrap();
    let older_hash = mx_lib::recipe::lock::hash_file(&sandbox.project.join(DOCKERFILE)).unwrap();
    lock["services"]["api"]["files"][DOCKERFILE] = serde_json::Value::String(older_hash);
    sandbox.write(LOCK, &serde_json::to_string_pretty(&lock).unwrap());
    // And the project edits its compose file.
    let edited_compose = format!("{}# local tweak\n", sandbox.read(COMPOSE));
    sandbox.write(COMPOSE, &edited_compose);

    let out = sandbox.mx(&["blueprints", "diff", "api", "--exit-code"]);
    let shown = text(&out);
    assert_eq!(out.status.code(), Some(1), "drift must exit 1: {shown}");
    assert!(
        shown.contains("blueprint changed") && shown.contains(DOCKERFILE),
        "{shown}"
    );
    assert!(
        shown.contains("edited locally") && shown.contains(COMPOSE),
        "{shown}"
    );
    assert!(shown.contains("-# line from an older blueprint"), "{shown}");

    let out = sandbox.mx(&["blueprints", "update", "api", "--dry-run"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(sandbox.read(DOCKERFILE), older, "a dry run writes nothing");

    // Not a terminal and no --yes: there is nobody to ask, so nothing is written.
    let out = sandbox.mx(&["blueprints", "update", "api"]);
    let shown = text(&out);
    assert!(!out.status.success(), "{shown}");
    assert!(shown.contains("--yes"), "{shown}");
    assert_eq!(
        sandbox.read(DOCKERFILE),
        older,
        "a refused update writes nothing"
    );

    let out = sandbox.mx(&["blueprints", "update", "api", "--yes"]);
    let shown = text(&out);
    assert!(out.status.success(), "{shown}");
    assert!(
        shown.contains("1 updated") && shown.contains("0 skipped"),
        "{shown}"
    );
    assert_eq!(sandbox.read(DOCKERFILE), shipped_dockerfile);
    assert_eq!(sandbox.read(COMPOSE), edited_compose);

    let out = sandbox.mx(&["blueprints", "diff", "api", "--exit-code", "--stat"]);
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

    let out = sandbox.mx(&["blueprints", "diff", "api"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("--blueprint"), "{}", text(&out));

    let out = sandbox.mx(&[
        "blueprints",
        "diff",
        "api",
        "--blueprint",
        "rust-api",
        "--stat",
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("differs"), "{}", text(&out));

    let out = sandbox.mx(&[
        "blueprints",
        "update",
        "api",
        "--blueprint",
        "rust-api",
        "--only",
        DOCKERFILE,
        "--yes",
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(sandbox.read(DOCKERFILE), shipped);
    assert_eq!(sandbox.read(&format!("{DOCKERFILE}.bak")), "FROM scratch\n");

    // Now recorded: the recipe no longer has to be named, and naming a
    // different one is refused.
    let out = sandbox.mx(&["blueprints", "diff", "api", "--stat", "--exit-code"]);
    assert!(out.status.success(), "{}", text(&out));
    let out = sandbox.mx(&["blueprints", "diff", "api", "--blueprint", "zola"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("rust-api"), "{}", text(&out));
}

/// Blueprints were called recipes until 0.1.13. Scripts and habits written
/// for the old names keep working: `mx recipes` and `--recipe` are accepted
/// wherever `mx blueprints` and `--blueprint` are, but help shows only the
/// new names.
#[test]
fn the_old_recipe_names_still_work_and_help_shows_only_the_new_ones() {
    let sandbox = Sandbox::with_api_service();

    let new = sandbox.mx(&["blueprints", "diff", "api", "--stat"]);
    let old = sandbox.mx(&["recipes", "diff", "api", "--stat"]);
    assert!(old.status.success(), "{}", text(&old));
    assert_eq!(text(&old), text(&new));

    let out = sandbox.mx(&["add", "web", "--recipe", "rust-api", "--no-prompt"]);
    assert!(out.status.success(), "mx add --recipe: {}", text(&out));
    let out = sandbox.mx(&["recipes", "diff", "web", "--recipe", "rust-api", "--stat"]);
    assert!(out.status.success(), "{}", text(&out));

    let help = text(&sandbox.mx(&["--help"]));
    assert!(help.contains("blueprints"), "{help}");
    assert!(!help.contains("recipes"), "{help}");
    let help = text(&sandbox.mx(&["add", "--help"]));
    assert!(help.contains("--blueprint"), "{help}");
    assert!(!help.contains("--recipe"), "{help}");
}

/// Both sides changed one file in different places: the project added a
/// line at the top, the blueprint dropped one at the bottom. Update merges
/// them, says so, and overlapping changes are left alone unless
/// `--conflict-markers` asks for both versions in the file.
#[test]
fn update_merges_a_file_both_sides_changed_in_different_places() {
    let sandbox = Sandbox::with_api_service();
    let shipped = sandbox.read(DOCKERFILE);
    let base_copy = format!("docker/.config/recipe-base/api/{DOCKERFILE}");
    assert_eq!(
        sandbox.read(&base_copy),
        shipped,
        "mx add keeps the original"
    );

    // "The blueprint changed since": lock and original describe an older render.
    let rebase = |sandbox: &Sandbox, older: &str| {
        sandbox.write(&base_copy, older);
        let mut lock: serde_json::Value = serde_json::from_str(&sandbox.read(LOCK)).unwrap();
        let hash = mx_lib::recipe::lock::hash_file(&sandbox.project.join(&base_copy)).unwrap();
        lock["services"]["api"]["files"][DOCKERFILE] = serde_json::Value::String(hash);
        sandbox.write(LOCK, &serde_json::to_string_pretty(&lock).unwrap());
    };
    let older = format!("{shipped}# line from an older blueprint\n");
    rebase(&sandbox, &older);
    sandbox.write(DOCKERFILE, &format!("# my header\n{older}"));

    let out = sandbox.mx(&["blueprints", "diff", "api", "--stat"]);
    let shown = text(&out);
    assert!(
        shown.contains("both changed") && shown.contains("merges cleanly"),
        "{shown}"
    );

    let out = sandbox.mx(&["blueprints", "update", "api", "--no-merge", "--yes"]);
    assert!(text(&out).contains("0 merged"), "{}", text(&out));
    assert_eq!(sandbox.read(DOCKERFILE), format!("# my header\n{older}"));

    let out = sandbox.mx(&["blueprints", "update", "api", "--yes"]);
    let shown = text(&out);
    assert!(out.status.success(), "{shown}");
    assert!(
        shown.contains("1 merged") && shown.contains("0 skipped"),
        "{shown}"
    );
    assert_eq!(sandbox.read(DOCKERFILE), format!("# my header\n{shipped}"));
    assert!(!sandbox.project.join(format!("{DOCKERFILE}.bak")).exists());

    // Now the same line on both sides: the first line of the file.
    let first_line_end = shipped.find('\n').unwrap() + 1;
    let older = format!("# older first line\n{}", &shipped[first_line_end..]);
    rebase(&sandbox, &older);
    let mine = format!("# my first line\n{}", &shipped[first_line_end..]);
    sandbox.write(DOCKERFILE, &mine);

    let out = sandbox.mx(&["blueprints", "update", "api", "--yes"]);
    let shown = text(&out);
    assert!(
        shown.contains("cannot merge") && shown.contains("1 skipped"),
        "{shown}"
    );
    assert_eq!(sandbox.read(DOCKERFILE), mine);

    let out = sandbox.mx(&["blueprints", "update", "api", "--yes", "--conflict-markers"]);
    let shown = text(&out);
    assert!(out.status.success(), "{shown}");
    let marked = sandbox.read(DOCKERFILE);
    assert!(
        marked.starts_with("<<<<<<< yours\n# my first line\n=======\n")
            && marked.contains(">>>>>>> blueprint\n"),
        "{marked}"
    );
    assert_eq!(sandbox.read(&format!("{DOCKERFILE}.bak")), mine);
}

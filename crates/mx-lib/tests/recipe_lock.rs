//! The recipe lock, `render`, and the three-way comparison behind
//! `mx recipes diff` / `mx recipes update` (bd:mech-crate-p6j).
//!
//! Everything runs against a small recipe written into a tempdir, so the
//! recipe itself can be changed between "install" and "update".

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use mx_lib::recipe::lock::{
    self, ApplyOptions, FileState, FileStatus, Merge, NoMerge, Overlap, RecipeLock, Rendered,
    LOCK_PATH,
};
use mx_lib::recipe::{Recipe, RecipeInstaller};

/// A templates root holding one recipe, `demo`, and a project to install into.
struct Fixture {
    _tmp: tempfile::TempDir,
    templates: PathBuf,
    project: PathBuf,
}

const RECIPE_JSON: &str = r#"{
  "name": "demo",
  "version": "1.0",
  "options": {
    "port": { "default": "8080" },
    "worker": { "default": "false" }
  },
  "placeholders": {
    "SERVICE_NAME": { "source": "name" },
    "PORT": { "source": "option:port" },
    "WORKER": { "source": "option:worker" }
  },
  "init_app": { "cwd": ".", "command": "touch SCAFFOLDER_RAN" },
  "templates": [
    { "from": "compose.yml", "to": "docker/compose/{{SERVICE_NAME}}.yml" },
    { "from": "Dockerfile", "to": "docker/dockerfiles/{{SERVICE_NAME}}/app" },
    { "from": "app", "to": "apps/{{SERVICE_NAME}}" },
    { "from": "worker.yml", "to": "docker/compose/{{SERVICE_NAME}}-worker.yml", "condition": "{{WORKER}}" }
  ],
  "post_install": {
    "rename": [
      { "from": "apps/{{SERVICE_NAME}}/gitignore.template", "to": "apps/{{SERVICE_NAME}}/.gitignore" }
    ],
    "run": [ { "command": "touch POST_INSTALL_RAN" } ],
    "gitignore": [ "tmp/" ]
  }
}"#;

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let templates = tmp.path().join("templates");
    let recipe = templates.join("recipes/demo");
    write(&recipe.join("recipe.json"), RECIPE_JSON);
    write(
        &recipe.join("compose.yml"),
        "services:\n  {{SERVICE_NAME}}:\n    ports: [\"{{PORT}}\"]\n",
    );
    write(
        &recipe.join("Dockerfile"),
        "FROM scratch\nEXPOSE {{PORT}}\n",
    );
    write(
        &recipe.join("worker.yml"),
        "services:\n  {{SERVICE_NAME}}-worker: {}\n",
    );
    write(
        &recipe.join("app/main.txt"),
        "hello from {{SERVICE_NAME}}\n",
    );
    write(&recipe.join("app/notes.txt"), "notes\n");
    write(&recipe.join("app/gitignore.template"), "target/\n");
    let project = tmp.path().join("project");
    std::fs::create_dir_all(&project).unwrap();
    Fixture {
        _tmp: tmp,
        templates,
        project,
    }
}

impl Fixture {
    fn recipe_file(&self, rel: &str) -> PathBuf {
        self.templates.join("recipes/demo").join(rel)
    }

    fn installer(&self) -> (RecipeInstaller, Recipe) {
        let installer = RecipeInstaller::new(&self.templates).unwrap();
        let recipe = installer.load_recipe("demo").unwrap();
        (installer, recipe)
    }

    /// What `mx add api --recipe demo` does: install, then record.
    fn add(&self, options: &HashMap<String, String>) {
        let (mut installer, recipe) = self.installer();
        installer
            .install(&recipe, &self.project, "api", options)
            .unwrap();
        lock::record_install(&mut installer, &recipe, &self.project, "api", options).unwrap();
    }

    /// Render the recipe as it is now and compare, as `mx recipes diff` does.
    fn plan(&self, options: &HashMap<String, String>) -> (Recipe, Rendered, Vec<FileStatus>) {
        let (mut installer, recipe) = self.installer();
        let rendered = lock::render_to_scratch(&mut installer, &recipe, "api", options).unwrap();
        let previous = RecipeLock::load(&self.project).unwrap();
        let statuses = lock::compare(
            &self.project,
            &rendered,
            previous.services.get("api").map(|e| &e.files),
        )
        .unwrap();
        (recipe, rendered, statuses)
    }

    fn update(&self, options: &HashMap<String, String>, apply: ApplyOptions) -> lock::Applied {
        let (recipe, rendered, statuses) = self.plan(options);
        let previous = RecipeLock::load(&self.project).unwrap();
        lock::apply(
            &self.project,
            "api",
            &recipe,
            options,
            &rendered,
            &statuses,
            previous.services.get("api"),
            &apply,
        )
        .unwrap()
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.project.join(rel)).unwrap()
    }
}

fn state_of(statuses: &[FileStatus], path: &str) -> FileState {
    statuses
        .iter()
        .find(|s| s.path == path)
        .unwrap_or_else(|| panic!("{path} not reported; got {statuses:?}"))
        .state
}

fn no_options() -> HashMap<String, String> {
    HashMap::new()
}

const COMPOSE: &str = "docker/compose/api.yml";
const DOCKERFILE: &str = "docker/dockerfiles/api/app";
const MAIN: &str = "apps/api/main.txt";
const NOTES: &str = "apps/api/notes.txt";

#[test]
fn render_writes_only_the_recipes_files_and_runs_nothing() {
    let fx = fixture();
    let (mut installer, recipe) = fx.installer();
    let out = fx.project.join("scratch");

    let files = installer
        .render(&recipe, &out, "api", &no_options())
        .unwrap();

    assert_eq!(
        files,
        vec![
            "apps/api/.gitignore", // renamed by post_install
            MAIN,
            NOTES,
            COMPOSE,
            DOCKERFILE,
        ]
    );
    assert_eq!(
        std::fs::read_to_string(out.join(DOCKERFILE)).unwrap(),
        "FROM scratch\nEXPOSE 8080\n"
    );
    for side_effect in ["SCAFFOLDER_RAN", "POST_INSTALL_RAN", ".gitignore"] {
        assert!(
            !out.join(side_effect).exists(),
            "render must not run the scaffolder, post_install commands or .gitignore edits: {side_effect}"
        );
    }
}

#[test]
fn add_records_the_recipe_its_options_and_a_base_hash_per_file() {
    let fx = fixture();
    let options = HashMap::from([("port".to_string(), "9000".to_string())]);
    fx.add(&options);

    let lock = RecipeLock::load(&fx.project).unwrap();
    let entry = &lock.services["api"];
    assert_eq!(entry.recipe, "demo");
    assert_eq!(entry.recipe_version.as_deref(), Some("1.0"));
    assert_eq!(entry.mx_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(entry.options.get("port").map(String::as_str), Some("9000"));
    assert_eq!(entry.options.len(), 1, "defaults are not recorded");
    assert_eq!(entry.files.len(), 5);
    assert_eq!(
        entry.files[DOCKERFILE],
        lock::hash_file(&fx.project.join(DOCKERFILE)).unwrap()
    );

    // A second service does not disturb the first.
    let (mut installer, recipe) = fx.installer();
    installer
        .install(&recipe, &fx.project, "web", &no_options())
        .unwrap();
    lock::record_install(&mut installer, &recipe, &fx.project, "web", &no_options()).unwrap();
    let lock = RecipeLock::load(&fx.project).unwrap();
    assert_eq!(lock.services.len(), 2);
    assert_eq!(lock.services["api"], *entry);

    // The lock is a committable file with a trailing newline.
    let raw = fx.read(LOCK_PATH);
    assert!(raw.ends_with("}\n"));

    // Straight after an add, everything is in sync.
    let (_, _, statuses) = fx.plan(&options);
    assert!(
        statuses.iter().all(|s| s.state == FileState::InSync),
        "{statuses:?}"
    );
}

#[test]
fn with_a_lock_each_change_is_attributed_to_the_side_that_made_it() {
    let fx = fixture();
    fx.add(&no_options());

    // The project edits one file and deletes another...
    write(&fx.project.join(COMPOSE), "services: {} # mine\n");
    std::fs::remove_file(fx.project.join(NOTES)).unwrap();
    // ...the recipe changes the Dockerfile, adds a file and drops one...
    write(
        &fx.recipe_file("Dockerfile"),
        "FROM scratch\nEXPOSE {{PORT}}\nUSER app\n",
    );
    write(&fx.recipe_file("app/health.txt"), "ok\n");
    std::fs::remove_file(fx.recipe_file("app/gitignore.template")).unwrap();
    // ...and both sides change main.txt.
    write(&fx.project.join(MAIN), "hello, edited here\n");
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");

    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, COMPOSE), FileState::EditedLocally);
    assert_eq!(state_of(&statuses, NOTES), FileState::DeletedLocally);
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::RecipeChanged);
    assert_eq!(
        state_of(&statuses, "apps/api/health.txt"),
        FileState::NewInRecipe
    );
    assert_eq!(
        state_of(&statuses, "apps/api/.gitignore"),
        FileState::RemovedFromRecipe
    );
    assert_eq!(state_of(&statuses, MAIN), FileState::Conflict);
}

#[test]
fn update_applies_recipe_changes_and_never_overwrites_a_local_edit() {
    let fx = fixture();
    fx.add(&no_options());
    write(&fx.project.join(COMPOSE), "services: {} # mine\n");
    std::fs::remove_file(fx.project.join(NOTES)).unwrap();
    write(
        &fx.recipe_file("Dockerfile"),
        "FROM scratch\nEXPOSE {{PORT}}\nUSER app\n",
    );
    write(&fx.recipe_file("app/health.txt"), "ok\n");
    std::fs::remove_file(fx.recipe_file("app/gitignore.template")).unwrap();
    write(&fx.project.join(MAIN), "hello, edited here\n");
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");

    // Nothing is deleted unless the file is named: the recipe dropping a
    // file is not permission to remove it from the project.
    let applied = fx.update(&no_options(), ApplyOptions::default());

    assert_eq!(applied.written, vec!["apps/api/health.txt", DOCKERFILE]);
    assert!(applied.removed.is_empty());
    let skipped: Vec<&str> = applied.skipped.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(skipped, vec!["apps/api/.gitignore", MAIN]);
    assert!(applied.backups.is_empty());
    assert!(fx.project.join("apps/api/.gitignore").exists());
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(
        state_of(&statuses, "apps/api/.gitignore"),
        FileState::RemovedFromRecipe,
        "a kept file is offered again next time"
    );

    // Named, it goes.
    let applied = fx.update(
        &no_options(),
        ApplyOptions {
            delete: vec!["apps/api/.gitignore".to_string()],
            ..ApplyOptions::default()
        },
    );
    assert!(applied.written.is_empty());
    assert_eq!(applied.removed, vec!["apps/api/.gitignore"]);
    assert_eq!(applied.skipped.len(), 1);
    assert_eq!(applied.skipped[0].path, MAIN);
    assert!(applied.backups.is_empty());

    assert_eq!(fx.read(DOCKERFILE), "FROM scratch\nEXPOSE 8080\nUSER app\n");
    assert_eq!(fx.read("apps/api/health.txt"), "ok\n");
    assert!(!fx.project.join("apps/api/.gitignore").exists());
    // Local work is untouched: the edit, the deletion and the conflict.
    assert_eq!(fx.read(COMPOSE), "services: {} # mine\n");
    assert!(!fx.project.join(NOTES).exists());
    assert_eq!(fx.read(MAIN), "hello, edited here\n");

    // The lock moved forward for what was applied, and the conflict is still
    // a conflict next time rather than being forgotten.
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::InSync);
    assert_eq!(state_of(&statuses, MAIN), FileState::Conflict);
    assert_eq!(state_of(&statuses, COMPOSE), FileState::EditedLocally);
    assert_eq!(state_of(&statuses, NOTES), FileState::DeletedLocally);
    assert!(statuses.iter().all(|s| s.path != "apps/api/.gitignore"));

    // Running it again changes nothing.
    let again = fx.update(&no_options(), ApplyOptions::default());
    assert!(again.written.is_empty() && again.removed.is_empty());
}

#[test]
fn only_takes_one_file_from_the_recipe_and_backs_the_local_version_up() {
    let fx = fixture();
    fx.add(&no_options());
    write(&fx.project.join(MAIN), "hello, edited here\n");
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");
    write(&fx.recipe_file("Dockerfile"), "FROM scratch\nUSER app\n");

    let applied = fx.update(
        &no_options(),
        ApplyOptions {
            force: false,
            only: vec![MAIN.to_string()],
            delete: vec![],
            ..ApplyOptions::default()
        },
    );

    assert_eq!(applied.written, vec![MAIN]);
    assert_eq!(applied.backups, vec![format!("{MAIN}.bak")]);
    assert_eq!(fx.read(MAIN), "hello, edited upstream\n");
    assert_eq!(fx.read(&format!("{MAIN}.bak")), "hello, edited here\n");
    // `--only` means only: the safe Dockerfile change waits.
    assert_eq!(fx.read(DOCKERFILE), "FROM scratch\nEXPOSE 8080\n");
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::RecipeChanged);

    // A path the recipe does not manage is an error, not a silent no-op.
    let (recipe, rendered, statuses) = fx.plan(&no_options());
    let err = lock::apply(
        &fx.project,
        "api",
        &recipe,
        &no_options(),
        &rendered,
        &statuses,
        None,
        &ApplyOptions {
            force: false,
            only: vec!["README.md".to_string()],
            delete: vec![],
            ..ApplyOptions::default()
        },
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("README.md"), "{err}");
}

#[test]
fn force_resets_every_file_to_the_recipe_with_backups() {
    let fx = fixture();
    fx.add(&no_options());
    write(&fx.project.join(COMPOSE), "services: {} # mine\n");
    std::fs::remove_file(fx.project.join(NOTES)).unwrap();

    let applied = fx.update(
        &no_options(),
        ApplyOptions {
            force: true,
            only: vec![],
            delete: vec![],
            ..ApplyOptions::default()
        },
    );

    assert_eq!(applied.written, vec![NOTES, COMPOSE]);
    assert_eq!(applied.backups, vec![format!("{COMPOSE}.bak")]);
    assert_eq!(fx.read(&format!("{COMPOSE}.bak")), "services: {} # mine\n");
    let (_, _, statuses) = fx.plan(&no_options());
    assert!(
        statuses.iter().all(|s| s.state == FileState::InSync),
        "{statuses:?}"
    );
}

/// A service added before mx recorded recipes: the comparison is two-way, an
/// update without `--only`/`--force` writes nothing but adopts the service,
/// and files that already differed are remembered as "base unknown" rather
/// than mistaken for new recipe files.
#[test]
fn a_service_with_no_lock_entry_is_compared_two_way_and_adopted_on_update() {
    let fx = fixture();
    let (mut installer, recipe) = fx.installer();
    installer
        .install(&recipe, &fx.project, "api", &no_options())
        .unwrap();
    assert!(!fx.project.join(LOCK_PATH).exists());
    write(
        &fx.project.join(DOCKERFILE),
        "FROM scratch\n# from an older recipe\n",
    );
    std::fs::remove_file(fx.project.join(NOTES)).unwrap();

    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::Differs);
    assert_eq!(state_of(&statuses, NOTES), FileState::Missing);
    assert_eq!(state_of(&statuses, MAIN), FileState::InSync);

    let applied = fx.update(&no_options(), ApplyOptions::default());
    assert!(applied.written.is_empty(), "nothing is safe without a base");
    assert_eq!(applied.skipped.len(), 2);
    assert_eq!(
        fx.read(DOCKERFILE),
        "FROM scratch\n# from an older recipe\n"
    );

    let entry = RecipeLock::load(&fx.project).unwrap().services["api"].clone();
    assert_eq!(
        entry.files[DOCKERFILE], "",
        "base unknown is recorded as such"
    );
    assert_eq!(entry.files[NOTES], "");
    assert!(!entry.files[MAIN].is_empty());

    // Still two-way for those files, not "new in recipe" / "both changed".
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::Differs);
    assert_eq!(state_of(&statuses, NOTES), FileState::Missing);

    // Taking the Dockerfile from the recipe gives it a base from then on.
    fx.update(
        &no_options(),
        ApplyOptions {
            force: false,
            only: vec![DOCKERFILE.to_string()],
            delete: vec![],
            ..ApplyOptions::default()
        },
    );
    assert_eq!(fx.read(DOCKERFILE), "FROM scratch\nEXPOSE 8080\n");
    write(
        &fx.recipe_file("Dockerfile"),
        "FROM scratch\nEXPOSE {{PORT}}\nUSER app\n",
    );
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::RecipeChanged);
}

/// Options are part of the render: the recorded ones reproduce it, and a
/// feature switched on later shows up as new files.
#[test]
fn recorded_options_reproduce_the_render_and_a_new_option_adds_files() {
    let fx = fixture();
    let options = HashMap::from([("port".to_string(), "9000".to_string())]);
    fx.add(&options);
    assert_eq!(fx.read(DOCKERFILE), "FROM scratch\nEXPOSE 9000\n");

    // Rendering with the defaults instead would call the port a recipe change.
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, DOCKERFILE), FileState::RecipeChanged);

    let recorded: HashMap<String, String> = RecipeLock::load(&fx.project).unwrap().services["api"]
        .options
        .clone()
        .into_iter()
        .collect();
    let (_, _, statuses) = fx.plan(&recorded);
    assert!(statuses.iter().all(|s| s.state == FileState::InSync));

    let mut with_worker = recorded.clone();
    with_worker.insert("worker".to_string(), "true".to_string());
    let (_, _, statuses) = fx.plan(&with_worker);
    assert_eq!(
        state_of(&statuses, "docker/compose/api-worker.yml"),
        FileState::NewInRecipe
    );
    fx.update(&with_worker, ApplyOptions::default());
    assert!(fx.project.join("docker/compose/api-worker.yml").is_file());
    assert_eq!(
        RecipeLock::load(&fx.project).unwrap().services["api"].options["worker"],
        "true"
    );
}

#[test]
fn the_diff_text_goes_from_the_project_to_the_recipe() {
    let fx = fixture();
    fx.add(&no_options());
    write(
        &fx.recipe_file("Dockerfile"),
        "FROM scratch\nEXPOSE {{PORT}}\nUSER app\n",
    );
    write(&fx.recipe_file("app/health.txt"), "ok\n");
    let (_, rendered, _) = fx.plan(&no_options());

    let diff = lock::unified_diff(&fx.project, &rendered, DOCKERFILE).unwrap();
    assert!(diff.contains(&format!("--- a/{DOCKERFILE}")), "{diff}");
    assert!(diff.contains(&format!("+++ b/{DOCKERFILE}")), "{diff}");
    assert!(diff.contains("+USER app"), "{diff}");

    let added = lock::unified_diff(&fx.project, &rendered, "apps/api/health.txt").unwrap();
    assert!(
        added.contains("--- /dev/null") && added.contains("+ok"),
        "{added}"
    );

    assert_eq!(lock::unified_diff(&fx.project, &rendered, MAIN), None);
}

// ── The lock is a committed file: nothing in it may reach outside the project ──

/// A destination built from a hostile service name is refused by the
/// installer itself, for `render` and `install` alike.
#[test]
fn a_destination_that_leaves_the_project_is_refused() {
    let fx = fixture();
    let (mut installer, recipe) = fx.installer();
    let outside = fx.project.parent().unwrap().join("escaped");

    for service in ["../../escaped", "x/../../../escaped"] {
        let scratch = fx.project.join("scratch");
        let err = installer
            .render(&recipe, &scratch, service, &no_options())
            .expect_err("a traversing service name must be refused")
            .to_string();
        assert!(err.contains("not a path inside the project"), "{err}");
    }
    assert!(!outside.exists());

    let err = lock::record_install(&mut installer, &recipe, &fx.project, "../x", &no_options())
        .unwrap_err()
        .to_string();
    assert!(err.contains("service name"), "{err}");
}

/// `update` must not write through, back up over, or delete a symlink, and a
/// symlinked directory must not carry a write out of the project.
#[cfg(unix)]
#[test]
fn update_refuses_symlinks_instead_of_following_them() {
    use std::os::unix::fs::symlink;

    let fx = fixture();
    fx.add(&no_options());
    let outside = fx.project.parent().unwrap().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    write(&outside.join("victim.txt"), "precious\n");
    write(&fx.recipe_file("Dockerfile"), "FROM scratch\nUSER app\n");
    let try_update = || {
        let (recipe, rendered, statuses) = fx.plan(&no_options());
        let previous = RecipeLock::load(&fx.project).unwrap();
        lock::apply(
            &fx.project,
            "api",
            &recipe,
            &no_options(),
            &rendered,
            &statuses,
            previous.services.get("api"),
            &ApplyOptions {
                force: true,
                only: vec![],
                delete: vec![],
                ..ApplyOptions::default()
            },
        )
    };
    let victim = || std::fs::read_to_string(outside.join("victim.txt")).unwrap();

    // The managed file itself is a link to a file outside the project.
    std::fs::remove_file(fx.project.join(DOCKERFILE)).unwrap();
    symlink(outside.join("victim.txt"), fx.project.join(DOCKERFILE)).unwrap();
    let err = try_update().unwrap_err().to_string();
    assert!(err.contains("symbolic link"), "{err}");
    assert_eq!(victim(), "precious\n");

    // The backup name is a link to a file outside the project.
    std::fs::remove_file(fx.project.join(DOCKERFILE)).unwrap();
    write(&fx.project.join(DOCKERFILE), "FROM scratch\n# local\n");
    symlink(
        outside.join("victim.txt"),
        fx.project.join(format!("{DOCKERFILE}.bak")),
    )
    .unwrap();
    let err = try_update().unwrap_err().to_string();
    assert!(err.contains("symbolic link"), "{err}");
    assert_eq!(victim(), "precious\n");
    assert_eq!(
        fx.read(DOCKERFILE),
        "FROM scratch\n# local\n",
        "nothing was overwritten"
    );
    std::fs::remove_file(fx.project.join(format!("{DOCKERFILE}.bak"))).unwrap();

    // The file's directory is a link to a directory outside the project.
    std::fs::remove_dir_all(fx.project.join("docker/dockerfiles/api")).unwrap();
    symlink(&outside, fx.project.join("docker/dockerfiles/api")).unwrap();
    let err = try_update().unwrap_err().to_string();
    assert!(err.contains("outside the project"), "{err}");
    assert!(
        !outside.join("app").exists(),
        "nothing was written through the link"
    );
}

// ── base copies (bd:mech-crate-smir) ─────────────────────────────────────

use mx_lib::recipe::lock::BASE_DIR;

impl Fixture {
    fn base_path(&self, path: &str) -> PathBuf {
        self.project.join(BASE_DIR).join("api").join(path)
    }

    fn lock_hash(&self, path: &str) -> String {
        RecipeLock::load(&self.project).unwrap().services["api"].files[path].clone()
    }

    /// The base content on record for `path`, as the merge will read it.
    fn base(&self, path: &str) -> Option<String> {
        lock::base_content(&self.project, "api", path, &self.lock_hash(path))
            .unwrap()
            .map(|bytes| String::from_utf8(bytes).unwrap())
    }
}

/// `mx add` keeps a copy of every file as the blueprint rendered it, so a
/// later merge has the original to work from, not just its hash.
#[test]
fn add_keeps_a_copy_of_each_file_as_the_blueprint_rendered_it() {
    let fx = fixture();
    fx.add(&no_options());

    assert_eq!(
        fx.base(DOCKERFILE).as_deref(),
        Some("FROM scratch\nEXPOSE 8080\n")
    );
    assert_eq!(fx.base(MAIN).as_deref(), Some("hello from api\n"));
    // The copy is the render, not the project's file: an edit made straight
    // after `mx add` does not leak into it.
    write(&fx.project.join(MAIN), "edited\n");
    assert_eq!(fx.base(MAIN).as_deref(), Some("hello from api\n"));
    // One copy per locked file, nothing else.
    let lock = RecipeLock::load(&fx.project).unwrap();
    for path in lock.services["api"].files.keys() {
        assert!(fx.base_path(path).is_file(), "no copy of {path}");
    }
    assert!(!fx.base_path("SCAFFOLDER_RAN").exists());
}

/// Update moves the copy forward for a file it applied and keeps the old
/// one for a file it skipped: for a conflict the copy is still the content
/// both sides started from.
#[test]
fn update_moves_the_copy_forward_only_for_files_it_applied() {
    let fx = fixture();
    fx.add(&no_options());
    write(
        &fx.recipe_file("Dockerfile"),
        "FROM scratch\nEXPOSE {{PORT}}\nUSER app\n",
    );
    write(&fx.project.join(MAIN), "hello, edited here\n");
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");

    fx.update(&no_options(), ApplyOptions::default());

    assert_eq!(
        fx.base(DOCKERFILE).as_deref(),
        Some("FROM scratch\nEXPOSE 8080\nUSER app\n")
    );
    assert_eq!(fx.read(MAIN), "hello, edited here\n");
    assert_eq!(
        fx.base(MAIN).as_deref(),
        Some("hello from api\n"),
        "a skipped conflict keeps the common ancestor"
    );
}

/// A lock written by mx 0.1.12 or 0.1.13 has hashes and no copies. The next
/// update fills in every file whose content can be known: one the project
/// never edited is its own base. An edited one stays without a copy.
#[test]
fn update_backfills_copies_for_a_lock_that_has_only_hashes() {
    let fx = fixture();
    fx.add(&no_options());
    std::fs::remove_dir_all(fx.project.join(BASE_DIR)).unwrap();
    assert_eq!(fx.base(DOCKERFILE), None);
    // The project edited one file, and the blueprint then changed it too.
    write(&fx.project.join(MAIN), "hello, edited here\n");
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");
    // The project edited another that the blueprint left alone.
    write(&fx.project.join(NOTES), "my notes\n");

    let applied = fx.update(&no_options(), ApplyOptions::default());

    assert!(applied.bases_stored.contains(&DOCKERFILE.to_string()));
    assert_eq!(
        fx.base(DOCKERFILE).as_deref(),
        Some("FROM scratch\nEXPOSE 8080\n")
    );
    // Edited here, unchanged upstream: the render is still the base.
    assert_eq!(fx.base(NOTES).as_deref(), Some("notes\n"));
    // Edited on both sides: the original is gone, and nothing is made up.
    assert_eq!(fx.base(MAIN), None);
    assert!(!fx.base_path(MAIN).exists());

    // A second run has nothing left to store.
    let again = fx.update(&no_options(), ApplyOptions::default());
    assert!(again.bases_stored.is_empty(), "{:?}", again.bases_stored);
}

/// The copies are committed, so they are as untrusted as the lock: one that
/// no longer matches the lock's hash is ignored, a symlink is not followed,
/// and a copy the lock does not account for is removed.
#[test]
fn a_copy_counts_only_while_it_matches_the_lock() {
    let fx = fixture();
    fx.add(&no_options());

    write(&fx.base_path(DOCKERFILE), "FROM evil\n");
    assert_eq!(fx.base(DOCKERFILE), None, "a tampered copy is not the base");

    #[cfg(unix)]
    {
        let outside = fx.project.parent().unwrap().join("outside.txt");
        write(&outside, "hello from api\n");
        std::fs::remove_file(fx.base_path(MAIN)).unwrap();
        std::os::unix::fs::symlink(&outside, fx.base_path(MAIN)).unwrap();
        assert_eq!(fx.base(MAIN), None, "a link is not read through");
    }

    write(&fx.base_path("apps/api/stray.txt"), "not the blueprint's\n");
    fx.update(&no_options(), ApplyOptions::default());

    // The tampered copy is replaced by the real one, the stray is gone, and
    // the link was replaced without writing through it.
    assert_eq!(
        fx.base(DOCKERFILE).as_deref(),
        Some("FROM scratch\nEXPOSE 8080\n")
    );
    assert!(!fx.base_path("apps/api/stray.txt").exists());
    #[cfg(unix)]
    {
        assert_eq!(fx.base(MAIN).as_deref(), Some("hello from api\n"));
        assert!(!fx
            .base_path(MAIN)
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
        let outside = fx.project.parent().unwrap().join("outside.txt");
        assert_eq!(
            std::fs::read_to_string(outside).unwrap(),
            "hello from api\n"
        );
    }
}

/// A file the blueprint dropped and the project agreed to delete takes its
/// copy with it.
#[test]
fn a_deleted_file_takes_its_copy_with_it() {
    let fx = fixture();
    fx.add(&no_options());
    assert!(fx.base_path("apps/api/.gitignore").is_file());
    std::fs::remove_file(fx.recipe_file("app/gitignore.template")).unwrap();

    fx.update(
        &no_options(),
        ApplyOptions {
            delete: vec!["apps/api/.gitignore".to_string()],
            ..ApplyOptions::default()
        },
    );

    assert!(!fx.project.join("apps/api/.gitignore").exists());
    assert!(!fx.base_path("apps/api/.gitignore").exists());
}

// ── three-way merge (bd:mech-crate-6ne0) ─────────────────────────────────

const LONG: &str = "apps/api/long.txt";

/// A fixture whose blueprint has a file long enough for the two sides to
/// change different parts of it.
fn fixture_with_a_long_file() -> Fixture {
    let fx = fixture();
    write(
        &fx.recipe_file("app/long.txt"),
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    fx.add(&no_options());
    fx
}

impl Fixture {
    fn preview(&self, path: &str) -> Merge {
        let (_, rendered, _) = self.plan(&no_options());
        let hash = self.lock_hash(path);
        lock::merge_preview(&self.project, "api", &rendered, path, Some(&hash)).unwrap()
    }
}

/// The case merging exists for: the project changed the top of a file, the
/// blueprint changed the bottom. Update keeps both, with no flag and no
/// backup, because nothing is lost.
#[test]
fn changes_to_different_parts_of_a_file_are_merged() {
    let fx = fixture_with_a_long_file();
    write(
        &fx.project.join(LONG),
        "ONE, mine\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    write(
        &fx.recipe_file("app/long.txt"),
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n",
    );
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, LONG), FileState::Conflict);
    let merged = "ONE, mine\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n";
    assert_eq!(fx.preview(LONG), Merge::Clean(merged.as_bytes().to_vec()));

    let applied = fx.update(&no_options(), ApplyOptions::default());

    assert_eq!(applied.merged, vec![LONG]);
    assert!(applied.skipped.is_empty() && applied.backups.is_empty());
    assert_eq!(fx.read(LONG), merged);
    // The blueprint's side is now accounted for: what remains is the
    // project's own edit, and the copy is the blueprint's new version.
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, LONG), FileState::EditedLocally);
    assert_eq!(
        fx.base(LONG).as_deref(),
        Some("one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n")
    );
    // And the next blueprint change merges against that.
    write(
        &fx.recipe_file("app/long.txt"),
        "one\ntwo\nthree\nfour\nFIVE, upstream\nsix\nseven\neight\nnine\nTEN, upstream\n",
    );
    let applied = fx.update(&no_options(), ApplyOptions::default());
    assert_eq!(applied.merged, vec![LONG]);
    assert_eq!(
        fx.read(LONG),
        "ONE, mine\ntwo\nthree\nfour\nFIVE, upstream\nsix\nseven\neight\nnine\nTEN, upstream\n"
    );
}

/// `no_merge` is the behaviour before merging existed: both changed, skipped.
#[test]
fn no_merge_skips_a_file_both_sides_changed() {
    let fx = fixture_with_a_long_file();
    let mine = "ONE, mine\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n";
    write(&fx.project.join(LONG), mine);
    write(
        &fx.recipe_file("app/long.txt"),
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n",
    );

    let applied = fx.update(
        &no_options(),
        ApplyOptions {
            no_merge: true,
            ..ApplyOptions::default()
        },
    );

    assert!(applied.merged.is_empty());
    assert_eq!(applied.skipped.len(), 1);
    assert_eq!(fx.read(LONG), mine);
}

/// Changes to the same line cannot be merged. By default the file is left
/// alone; each of the three choices does what it says.
#[test]
fn overlapping_changes_are_skipped_unless_a_choice_is_made() {
    let overlap = |choice: Option<Overlap>| {
        let fx = fixture();
        fx.add(&no_options());
        write(&fx.project.join(MAIN), "hello, edited here\n");
        write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");
        let applied = fx.update(
            &no_options(),
            ApplyOptions {
                overlap_default: choice,
                ..ApplyOptions::default()
            },
        );
        (fx, applied)
    };

    // No choice: untouched, and reported again next time.
    let (fx, applied) = overlap(None);
    assert_eq!(applied.skipped.len(), 1);
    assert_eq!(fx.read(MAIN), "hello, edited here\n");
    assert!(matches!(fx.preview(MAIN), Merge::Overlapping(_)));

    // Markers: both versions in the file, the project's version backed up.
    let (fx, applied) = overlap(Some(Overlap::Markers));
    assert_eq!(applied.marked, vec![MAIN]);
    assert_eq!(applied.backups, vec![format!("{MAIN}.bak")]);
    assert_eq!(
        fx.read(MAIN),
        "<<<<<<< yours\nhello, edited here\n=======\nhello, edited upstream\n>>>>>>> blueprint\n"
    );
    assert_eq!(fx.read(&format!("{MAIN}.bak")), "hello, edited here\n");
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(
        state_of(&statuses, MAIN),
        FileState::EditedLocally,
        "resolving the markers is the project's edit, not a new conflict"
    );

    // Take the blueprint's: its version, the project's backed up.
    let (fx, applied) = overlap(Some(Overlap::TakeBlueprint));
    assert_eq!(applied.written, vec![MAIN]);
    assert_eq!(fx.read(MAIN), "hello, edited upstream\n");
    assert_eq!(fx.read(&format!("{MAIN}.bak")), "hello, edited here\n");

    // Keep mine: nothing written, and it stops being a conflict.
    let (fx, applied) = overlap(Some(Overlap::KeepMine));
    assert_eq!(applied.kept_mine, vec![MAIN]);
    assert!(applied.backups.is_empty());
    assert_eq!(fx.read(MAIN), "hello, edited here\n");
    let (_, _, statuses) = fx.plan(&no_options());
    assert_eq!(state_of(&statuses, MAIN), FileState::EditedLocally);
}

/// A choice made for one path applies to that path only.
#[test]
fn a_choice_can_be_made_per_file() {
    let fx = fixture();
    fx.add(&no_options());
    write(&fx.project.join(MAIN), "hello, edited here\n");
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");
    write(&fx.project.join(NOTES), "my notes\n");
    write(&fx.recipe_file("app/notes.txt"), "their notes\n");

    let applied = fx.update(
        &no_options(),
        ApplyOptions {
            overlaps: [(MAIN.to_string(), Overlap::KeepMine)].into(),
            ..ApplyOptions::default()
        },
    );

    assert_eq!(applied.kept_mine, vec![MAIN]);
    assert_eq!(applied.skipped.len(), 1);
    assert_eq!(applied.skipped[0].path, NOTES);
}

/// Without the blueprint's original there is nothing to merge against, and
/// a file that is not text is never merged. Both stay skipped.
#[test]
fn a_file_with_no_original_or_that_is_not_text_is_not_merged() {
    let fx = fixture_with_a_long_file();
    write(
        &fx.project.join(LONG),
        "ONE, mine\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    write(
        &fx.recipe_file("app/long.txt"),
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n",
    );
    std::fs::remove_file(fx.base_path(LONG)).unwrap();
    assert_eq!(fx.preview(LONG), Merge::Unavailable(NoMerge::NoOriginal));

    std::fs::write(fx.project.join(MAIN), b"mine\0binary").unwrap();
    write(&fx.recipe_file("app/main.txt"), "hello, edited upstream\n");
    assert_eq!(fx.preview(MAIN), Merge::Unavailable(NoMerge::NotText));

    let applied = fx.update(&no_options(), ApplyOptions::default());
    assert!(applied.merged.is_empty());
    assert_eq!(applied.skipped.len(), 2);
}

/// The scratch render is private to the user, and a merge leaves no staging
/// file behind in the project.
#[cfg(unix)]
#[test]
fn nothing_is_staged_where_another_user_could_read_it() {
    use std::os::unix::fs::PermissionsExt;
    let fx = fixture_with_a_long_file();
    let (_, rendered, _) = fx.plan(&no_options());
    let mode = std::fs::metadata(rendered.dir.path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(
        mode & 0o777,
        0o700,
        "the scratch render is the user's alone"
    );

    write(
        &fx.project.join(LONG),
        "ONE, mine\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
    );
    std::fs::set_permissions(
        fx.project.join(LONG),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    write(
        &fx.recipe_file("app/long.txt"),
        "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n",
    );
    let applied = fx.update(&no_options(), ApplyOptions::default());
    assert_eq!(applied.merged, vec![LONG]);
    let mode = std::fs::metadata(fx.project.join(LONG))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(
        mode & 0o777,
        0o600,
        "a private file stays private through a merge"
    );
    let leftovers: Vec<_> = std::fs::read_dir(fx.project.join("apps/api"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.contains(".mx-"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

/// A merged file keeps its mode, and is never written through a link.
#[cfg(unix)]
#[test]
fn a_merge_keeps_the_file_mode_and_refuses_a_link() {
    use std::os::unix::fs::PermissionsExt;
    let edit = |fx: &Fixture| {
        write(
            &fx.project.join(LONG),
            "ONE, mine\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nten\n",
        );
        write(
            &fx.recipe_file("app/long.txt"),
            "one\ntwo\nthree\nfour\nfive\nsix\nseven\neight\nnine\nTEN, upstream\n",
        );
    };

    let fx = fixture_with_a_long_file();
    edit(&fx);
    std::fs::set_permissions(
        fx.project.join(LONG),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    fx.update(&no_options(), ApplyOptions::default());
    let mode = std::fs::metadata(fx.project.join(LONG))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);

    let fx = fixture_with_a_long_file();
    edit(&fx);
    let outside = fx.project.parent().unwrap().join("outside.txt");
    std::fs::rename(fx.project.join(LONG), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, fx.project.join(LONG)).unwrap();
    let before = std::fs::read_to_string(&outside).unwrap();
    let applied = fx.update(&no_options(), ApplyOptions::default());
    assert!(applied.merged.is_empty());
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), before);
}

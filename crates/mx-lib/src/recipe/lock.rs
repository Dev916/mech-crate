//! Recipe provenance: which recipe produced a service, and what it produced.
//!
//! `mx add` records each service in `docker/.config/recipe-lock.json`: the
//! recipe, its version, the options it was rendered with, and a hash of every
//! file the recipe rendered. That hash is the *base*: what the recipe gave
//! the project, before anyone edited it.
//!
//! With a base, rendering the recipe again and comparing three things per
//! file (base, the file in the project now, the new render) says who changed
//! it: the recipe, the project, or both. `mx recipes diff` reports that and
//! `mx recipes update` applies the changes that are safe to apply. Without a
//! lock entry (a service added before this existed) the comparison is
//! two-way: the file either matches the recipe or it does not.
//!
//! Beside the lock, `docker/.config/recipe-base/<service>/` holds a copy of
//! each file as the recipe rendered it ([`BASE_DIR`], [`base_content`]): the
//! hash says whether a file changed, the copy says what it was, which is what
//! a three-way merge needs. Locks written by mx 0.1.12 and 0.1.13 have no
//! copies; `mx recipes update` fills in every one it can.
//!
//! Commit the lock file and the copies. They contain no secrets: only names,
//! option values as typed, hashes, and rendered templates (the secrets file
//! is not copied).

use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

use super::{Recipe, RecipeInstaller};

/// Project-relative path of the lock file.
pub const LOCK_PATH: &str = "docker/.config/recipe-lock.json";

/// Project-relative directory holding, per service, a copy of each file as
/// the blueprint rendered it: `<BASE_DIR>/<service>/<path>`.
///
/// The lock's hash says *whether* a file changed; a three-way merge also
/// needs *what* the blueprint gave the project. These copies are that. The
/// hash stays the authority: a stored copy counts only while its SHA-256
/// equals the lock's hash for the file, so a stale or edited copy is ignored
/// rather than trusted.
pub const BASE_DIR: &str = "docker/.config/recipe-base";

/// Current lock file format.
const LOCK_VERSION: u32 = 1;

/// `docker/.config/recipe-lock.json`
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RecipeLock {
    /// Format version of this file.
    pub version: u32,
    /// One entry per service a recipe produced, by service name.
    #[serde(default)]
    pub services: BTreeMap<String, LockedService>,
}

/// What `mx add` (or `mx recipes update`) last rendered for one service.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LockedService {
    /// Recipe name, e.g. `zola`.
    pub recipe: String,
    /// The recipe's own `version` field at render time, if it declares one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe_version: Option<String>,
    /// The mx release whose templates were rendered.
    pub mx_version: String,
    /// The options the recipe was rendered with, exactly as given. Options
    /// left at their defaults are not listed, so a changed default shows up
    /// as a recipe change.
    #[serde(default)]
    pub options: BTreeMap<String, String>,
    /// When this entry was last written, RFC 3339.
    pub rendered_at: String,
    /// SHA-256 of each rendered file, by project-relative path: the base the
    /// project's file is compared against. An empty string means the file is
    /// the recipe's but its base is not known (it already differed from the
    /// recipe when the service was first recorded). A path that is absent was
    /// not part of the recipe at the last render.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
}

/// Whether `name` is safe to use as a single path segment: a recipe or
/// service name. Letters, digits, `.`, `_` and `-`, and not `.` or `..`.
///
/// The lock file is committed, so its contents are only as trustworthy as
/// the repository. A recipe name is joined onto the templates directory and a
/// service name is substituted into destination paths; neither may carry a
/// separator.
pub fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Whether `path` stays inside the directory it is joined onto: relative,
/// non-empty, and made only of ordinary components (no `..`, no root, no
/// drive prefix).
pub fn is_contained_path(path: &str) -> bool {
    let path = Path::new(path);
    let mut any = false;
    for component in path.components() {
        if !matches!(component, Component::Normal(_)) {
            return false;
        }
        any = true;
    }
    any
}

fn unsafe_path(path: &str) -> Error {
    Error::Config(format!(
        "refusing `{path}`: recipe-managed paths must be relative and stay inside the project"
    ))
}

/// Refuse to write through, back up to, or delete a symlink, and require the
/// target's directory to really be inside the project. A committed symlink
/// (or a symlinked directory) must not redirect a write somewhere else.
fn checked_target(project_root: &Path, rel: &str) -> Result<PathBuf> {
    if !is_contained_path(rel) {
        return Err(unsafe_path(rel));
    }
    let target = project_root.join(rel);
    if let Ok(meta) = std::fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() {
            return Err(Error::Config(format!(
                "refusing `{rel}`: it is a symbolic link; replace it with a regular file first"
            )));
        }
    }
    let root = project_root.canonicalize()?;
    let mut parent = target.parent().unwrap_or(project_root).to_path_buf();
    // The nearest directory that exists decides where the path really lands.
    while !parent.exists() {
        match parent.parent() {
            Some(up) => parent = up.to_path_buf(),
            None => break,
        }
    }
    if !parent.canonicalize()?.starts_with(&root) {
        return Err(Error::Config(format!(
            "refusing `{rel}`: its directory resolves outside the project"
        )));
    }
    Ok(target)
}

/// Copy `from` to the project-relative `rel` without ever following a link
/// at the destination: written beside the target, then renamed over it.
fn write_into_project(project_root: &Path, rel: &str, from: &Path) -> Result<()> {
    let target = checked_target(project_root, rel)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // The directories may have just been created; check again now they exist.
    let target = checked_target(project_root, rel)?;
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let staging = target.with_file_name(format!(".{file_name}.mx-{}", uuid::Uuid::new_v4()));
    // `copy` carries the mode, so an executable stays executable.
    std::fs::copy(from, &staging)?;
    if let Err(e) = std::fs::rename(&staging, &target) {
        let _ = std::fs::remove_file(&staging);
        return Err(e.into());
    }
    Ok(())
}

/// Whether a base copy is kept for `path`. The secrets file is left out: its
/// rendered form holds only placeholders, but a second copy of a file whose
/// first line says "do not commit" has no business in the repository, and a
/// secrets file is never merged.
fn keeps_base(path: &str) -> bool {
    !path.ends_with(".env.secrets")
}

/// Project-relative path of the base copy of `path` for `service`.
fn base_rel(service: &str, path: &str) -> Result<String> {
    if !is_safe_name(service) {
        return Err(Error::Config(format!(
            "`{service}` is not a valid service name"
        )));
    }
    if !is_contained_path(path) {
        return Err(unsafe_path(path));
    }
    Ok(format!("{BASE_DIR}/{service}/{path}"))
}

/// The content the blueprint rendered for `path` in `service`, when a copy
/// is on record and still matches `expected_hash` (the lock's hash for the
/// file). `None` when there is no copy, it is not a regular file, or it no
/// longer matches: the caller then has a hash but no content, as with a lock
/// written by mx 0.1.12 or 0.1.13.
pub fn base_content(
    project_root: &Path,
    service: &str,
    path: &str,
    expected_hash: &str,
) -> Result<Option<Vec<u8>>> {
    if expected_hash.is_empty() {
        return Ok(None);
    }
    let rel = base_rel(service, path)?;
    let target = match checked_target(project_root, &rel) {
        Ok(target) => target,
        // A symlink or an escaping directory where the copy should be: not ours.
        Err(_) => return Ok(None),
    };
    if !target.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(&target)?;
    if hex::encode(Sha256::digest(&bytes)) != expected_hash {
        return Ok(None);
    }
    Ok(Some(bytes))
}

/// Bring a service's base copies in line with the lock entry about to be
/// written. For each file with a known hash:
///
/// - a copy that already matches is left alone;
/// - otherwise the render is copied when it is what the hash describes
///   (a fresh install, a file just updated, a file in sync);
/// - otherwise the project's own file is copied when it still equals the
///   hash. This is the backfill for locks written before copies were kept:
///   an unedited file *is* its base.
///
/// A file whose content cannot be found this way keeps its hash and simply
/// has no copy. Copies of files the entry no longer lists are removed.
/// Returns the paths whose copy was written.
fn sync_bases(
    project_root: &Path,
    service: &str,
    files: &BTreeMap<String, String>,
    rendered_dir: &Path,
) -> Result<Vec<String>> {
    let mut stored = Vec::new();
    for (path, hash) in files {
        if hash.is_empty() || !keeps_base(path) {
            continue;
        }
        if base_content(project_root, service, path, hash)?.is_some() {
            continue;
        }
        let in_render = rendered_dir.join(path);
        let in_project = project_root.join(path);
        let source = if in_render.is_file() && &hash_file(&in_render)? == hash {
            Some(in_render)
        } else if in_project.is_file()
            && !in_project
                .symlink_metadata()
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(true)
            && &hash_file(&in_project)? == hash
        {
            Some(in_project)
        } else {
            None
        };
        if let Some(source) = source {
            let rel = base_rel(service, path)?;
            // This directory is mx's own. A link where a copy belongs is
            // removed (which does not follow it), never written through.
            let at = project_root.join(&rel);
            if at
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink())
            {
                std::fs::remove_file(&at)?;
            }
            write_into_project(project_root, &rel, &source)?;
            stored.push(path.clone());
        }
    }
    prune_bases(project_root, service, files)?;
    Ok(stored)
}

/// Remove base copies for `service` that its lock entry no longer accounts
/// for, then any directories left empty.
fn prune_bases(project_root: &Path, service: &str, files: &BTreeMap<String, String>) -> Result<()> {
    let rel = format!("{BASE_DIR}/{service}");
    let Ok(root) = checked_target(project_root, &rel) else {
        return Ok(());
    };
    // `is_dir` follows links; `checked_target` has already refused one here.
    if !root.is_dir() {
        return Ok(());
    }
    fn walk(dir: &Path, root: &Path, files: &BTreeMap<String, String>) -> Result<bool> {
        let mut empty = true;
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                if walk(&path, root, files)? {
                    std::fs::remove_dir(&path)?;
                } else {
                    empty = false;
                }
                continue;
            }
            let key = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let wanted = files
                .get(&key)
                .is_some_and(|hash| !hash.is_empty() && keeps_base(&key));
            // A link is never ours to keep; removing it does not follow it.
            if wanted && file_type.is_file() {
                empty = false;
            } else {
                std::fs::remove_file(&path)?;
            }
        }
        Ok(empty)
    }
    if walk(&root, &root, files)? {
        std::fs::remove_dir(&root)?;
    }
    Ok(())
}

impl RecipeLock {
    /// The lock file's path in a project.
    pub fn path(project_root: &Path) -> PathBuf {
        project_root.join(LOCK_PATH)
    }

    /// Load a project's lock. A project without one has an empty lock.
    pub fn load(project_root: &Path) -> Result<Self> {
        let path = Self::path(project_root);
        if !path.exists() {
            return Ok(Self {
                version: LOCK_VERSION,
                ..Self::default()
            });
        }
        let lock: Self = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
        if lock.version > LOCK_VERSION {
            return Err(Error::Config(format!(
                "{} is format version {}, newer than this mx understands ({}); update mx",
                LOCK_PATH, lock.version, LOCK_VERSION
            )));
        }
        // The file is committed: treat it as untrusted input.
        for (service, entry) in &lock.services {
            if !is_safe_name(service) || !is_safe_name(&entry.recipe) {
                return Err(Error::Config(format!(
                    "{LOCK_PATH}: `{service}` / `{}` is not a valid service or blueprint name",
                    entry.recipe
                )));
            }
            if let Some(bad) = entry.files.keys().find(|path| !is_contained_path(path)) {
                return Err(Error::Config(format!(
                    "{LOCK_PATH}: `{service}` lists `{bad}`, which is not a path inside the project"
                )));
            }
        }
        Ok(lock)
    }

    /// Write the lock, creating `docker/.config` when needed.
    pub fn save(&self, project_root: &Path) -> Result<()> {
        let path = Self::path(project_root);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut content = serde_json::to_string_pretty(self)?;
        content.push('\n');
        std::fs::write(&path, content)?;
        Ok(())
    }
}

/// SHA-256 of a file's bytes, hex.
pub fn hash_file(path: &Path) -> Result<String> {
    Ok(hex::encode(Sha256::digest(std::fs::read(path)?)))
}

/// A scratch directory that is removed when dropped.
#[derive(Debug)]
pub struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("mx-render-{}", uuid::Uuid::new_v4()));
        // Private to this user: the temp directory may be shared, and what is
        // rendered here is a project's files. `create`, not `create_all`: a
        // directory someone else made first is refused, not adopted.
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir)?;
        Ok(Self(dir))
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A recipe rendered into a scratch directory.
#[derive(Debug)]
pub struct Rendered {
    /// Where the files are. Removed when this value is dropped.
    pub dir: ScratchDir,
    /// Rendered files, project-relative, sorted.
    pub files: Vec<String>,
}

/// Render `recipe` for `service` into a fresh scratch directory.
pub fn render_to_scratch(
    installer: &mut RecipeInstaller,
    recipe: &Recipe,
    service: &str,
    options: &HashMap<String, String>,
) -> Result<Rendered> {
    let dir = ScratchDir::new()?;
    let files = installer.render(recipe, dir.path(), service, options)?;
    Ok(Rendered { dir, files })
}

/// Build the lock entry for a render: every rendered file's hash is its base.
fn entry_for(
    recipe: &Recipe,
    options: &HashMap<String, String>,
    files: BTreeMap<String, String>,
) -> LockedService {
    LockedService {
        recipe: recipe.name.clone(),
        recipe_version: recipe.version.clone(),
        mx_version: env!("CARGO_PKG_VERSION").to_string(),
        options: options
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        rendered_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        files,
    }
}

/// Record a fresh install in the project's lock: called right after
/// `RecipeInstaller::install`, with the same recipe, service and options.
///
/// The base hashes come from rendering the recipe again into a scratch
/// directory, not from the project, so a framework scaffolder or a
/// `post_install` command that rewrote a file in the project cannot poison
/// the base.
pub fn record_install(
    installer: &mut RecipeInstaller,
    recipe: &Recipe,
    project_root: &Path,
    service: &str,
    options: &HashMap<String, String>,
) -> Result<LockedService> {
    if !is_safe_name(service) {
        return Err(Error::Config(format!(
            "`{service}` cannot be recorded: a service name may hold only letters, digits, `.`, `_` and `-`"
        )));
    }
    let rendered = render_to_scratch(installer, recipe, service, options)?;
    let mut files = BTreeMap::new();
    for file in &rendered.files {
        files.insert(file.clone(), hash_file(&rendered.dir.path().join(file))?);
    }
    // Copies first: one that is written but not yet in the lock is inert,
    // while a lock entry without its copies would look like an old lock.
    sync_bases(project_root, service, &files, rendered.dir.path())?;
    let entry = entry_for(recipe, options, files);

    let mut lock = RecipeLock::load(project_root)?;
    lock.version = LOCK_VERSION;
    lock.services.insert(service.to_string(), entry.clone());
    lock.save(project_root)?;
    Ok(entry)
}

/// How one recipe-managed file stands against the recipe as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileState {
    /// The project's file is what the recipe renders now.
    InSync,
    /// The recipe changed and the project's file is still the one the recipe
    /// installed. Safe to update.
    RecipeChanged,
    /// The recipe renders a file it did not before, and the project has no
    /// file there. Safe to add.
    NewInRecipe,
    /// The project deleted a file the recipe still renders unchanged.
    DeletedLocally,
    /// The project edited the file; the recipe has not changed it.
    EditedLocally,
    /// Both the recipe and the project changed the file.
    Conflict,
    /// The recipe no longer renders this file; the project still has the
    /// copy the recipe installed.
    RemovedFromRecipe,
    /// No base is on record for this file and it differs from the recipe, so
    /// it is not known which side changed.
    Differs,
    /// No base is on record and the project has no such file.
    Missing,
}

impl FileState {
    /// Whether the recipe has something for this file that the project lacks.
    /// (An `EditedLocally` or `DeletedLocally` file is the project's own
    /// choice, not recipe drift.)
    pub fn is_drift(self) -> bool {
        !matches!(
            self,
            FileState::InSync | FileState::EditedLocally | FileState::DeletedLocally
        )
    }

    /// Whether `mx recipes update` applies this file without being forced:
    /// the project has made no change of its own that would be lost.
    pub fn is_safe_to_apply(self) -> bool {
        matches!(self, FileState::RecipeChanged | FileState::NewInRecipe)
    }

    /// A short label for listings.
    pub fn label(self) -> &'static str {
        match self {
            FileState::InSync => "in sync",
            FileState::RecipeChanged => "blueprint changed",
            FileState::NewInRecipe => "new in blueprint",
            FileState::DeletedLocally => "deleted locally",
            FileState::EditedLocally => "edited locally",
            FileState::Conflict => "both changed",
            FileState::RemovedFromRecipe => "removed from blueprint",
            FileState::Differs => "differs",
            FileState::Missing => "missing",
        }
    }
}

/// One file's comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStatus {
    /// Project-relative path.
    pub path: String,
    /// Where it stands.
    pub state: FileState,
}

/// Classify one file from the three hashes. `None` means "no such file" for
/// `current` and `rendered`, and "no base on record" for `base`.
pub fn classify(base: Option<&str>, current: Option<&str>, rendered: Option<&str>) -> FileState {
    match (base, current, rendered) {
        // The recipe renders the file.
        (_, Some(cur), Some(new)) if cur == new => FileState::InSync,
        (Some(base), Some(cur), Some(new)) => {
            if cur == base {
                FileState::RecipeChanged
            } else if new == base {
                FileState::EditedLocally
            } else {
                FileState::Conflict
            }
        }
        (Some(base), None, Some(new)) => {
            if new == base {
                FileState::DeletedLocally
            } else {
                // Deleted here, changed there: the project has to decide.
                FileState::Conflict
            }
        }
        (None, Some(_), Some(_)) => FileState::Differs,
        (None, None, Some(_)) => FileState::Missing,
        // The recipe no longer renders the file.
        (Some(base), Some(cur), None) => {
            if cur == base {
                FileState::RemovedFromRecipe
            } else {
                FileState::EditedLocally
            }
        }
        // Gone on both sides, or never the recipe's.
        (_, None, None) | (None, Some(_), None) => FileState::InSync,
    }
}

/// Compare a project against a render. `base` is the service's lock entry
/// files, when it has one. Every file in the render or the base is reported,
/// sorted by path.
pub fn compare(
    project_root: &Path,
    rendered: &Rendered,
    base: Option<&BTreeMap<String, String>>,
) -> Result<Vec<FileStatus>> {
    let mut paths: Vec<&String> = rendered.files.iter().collect();
    if let Some(base) = base {
        paths.extend(base.keys());
    }
    paths.sort();
    paths.dedup();

    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        if !is_contained_path(path) {
            return Err(unsafe_path(path));
        }
        let in_project = project_root.join(path);
        let current = if in_project.is_file() {
            Some(hash_file(&in_project)?)
        } else {
            None
        };
        let in_render = rendered.dir.path().join(path);
        let new = if in_render.is_file() {
            Some(hash_file(&in_render)?)
        } else {
            None
        };
        let recorded = base.and_then(|b| b.get(path)).map(String::as_str);
        // An empty recorded hash is "ours, base unknown".
        let base_hash = recorded.filter(|hash| !hash.is_empty());
        // A base-less path that the recipe does not render is not ours.
        if base_hash.is_none() && new.is_none() {
            continue;
        }
        let mut state = classify(base_hash, current.as_deref(), new.as_deref());
        // With a lock, a path it does not list at all is one the recipe has
        // started rendering since: new, not unknown.
        if base.is_some() && recorded.is_none() {
            state = match state {
                FileState::Missing => FileState::NewInRecipe,
                FileState::Differs => FileState::Conflict,
                other => other,
            };
        }
        out.push(FileStatus {
            path: path.clone(),
            state,
        });
    }
    Ok(out)
}

/// A unified diff from the project's file to the recipe's, or a one-line note
/// for a file that is not text. `None` when the two are identical.
pub fn unified_diff(project_root: &Path, rendered: &Rendered, path: &str) -> Option<String> {
    let read = |p: PathBuf| std::fs::read(p).ok();
    let old = read(project_root.join(path));
    let new = read(rendered.dir.path().join(path));
    if old == new {
        return None;
    }
    let text = |bytes: &Option<Vec<u8>>| match bytes {
        None => Some(String::new()),
        Some(b) => String::from_utf8(b.clone()).ok(),
    };
    let (Some(old_text), Some(new_text)) = (text(&old), text(&new)) else {
        return Some(format!("Binary files differ: {path}\n"));
    };
    let from = if old.is_some() {
        format!("a/{path}")
    } else {
        "/dev/null".to_string()
    };
    let to = if new.is_some() {
        format!("b/{path}")
    } else {
        "/dev/null".to_string()
    };
    Some(
        similar::TextDiff::from_lines(&old_text, &new_text)
            .unified_diff()
            .context_radius(3)
            .header(&from, &to)
            .to_string(),
    )
}

/// What a three-way merge of one `Conflict` file would produce: the
/// blueprint's original (the base copy), the project's file, and the new
/// render.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merge {
    /// The two sides changed different parts of the file: the merged text,
    /// holding both sets of changes.
    Clean(Vec<u8>),
    /// They changed the same part: the text with a conflict marker around
    /// each overlap (`<<<<<<< yours` / `=======` / `>>>>>>> blueprint`).
    Overlapping(Vec<u8>),
    /// The file cannot be merged.
    Unavailable(NoMerge),
}

/// Why a file cannot be merged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoMerge {
    /// The blueprint's original is not on record: a lock from before copies
    /// were kept, for a file edited on both sides since.
    NoOriginal,
    /// One of the three versions is not text.
    NotText,
    /// The project no longer has the file.
    Deleted,
}

impl NoMerge {
    /// A short reason for listings.
    pub fn label(self) -> &'static str {
        match self {
            NoMerge::NoOriginal => "no original on record",
            NoMerge::NotText => "not text",
            NoMerge::Deleted => "deleted locally",
        }
    }
}

fn as_text(bytes: &[u8]) -> Option<&str> {
    if bytes.contains(&0) {
        return None;
    }
    std::str::from_utf8(bytes).ok()
}

/// Merge the blueprint's changes to `path` into the project's edited file,
/// without writing anything. `base_hash` is the lock's hash for the file.
pub fn merge_preview(
    project_root: &Path,
    service: &str,
    rendered: &Rendered,
    path: &str,
    base_hash: Option<&str>,
) -> Result<Merge> {
    if !is_contained_path(path) {
        return Err(unsafe_path(path));
    }
    let Some(base) = base_content(project_root, service, path, base_hash.unwrap_or_default())?
    else {
        return Ok(Merge::Unavailable(NoMerge::NoOriginal));
    };
    let in_project = project_root.join(path);
    let is_link = in_project
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_link || !in_project.is_file() {
        return Ok(Merge::Unavailable(NoMerge::Deleted));
    }
    let ours = std::fs::read(&in_project)?;
    let theirs = std::fs::read(rendered.dir.path().join(path))?;
    let (Some(base), Some(ours), Some(theirs)) = (as_text(&base), as_text(&ours), as_text(&theirs))
    else {
        return Ok(Merge::Unavailable(NoMerge::NotText));
    };
    let mut options = diffy::MergeOptions::new();
    options.set_conflict_style(diffy::ConflictStyle::Merge);
    Ok(match options.merge(base, ours, theirs) {
        Ok(merged) => Merge::Clean(merged.into_bytes()),
        Err(marked) => Merge::Overlapping(name_the_sides(&marked).into_bytes()),
    })
}

/// diffy labels the two sides `ours` and `theirs`; say whose they are.
fn name_the_sides(marked: &str) -> String {
    let mut out = String::with_capacity(marked.len() + 16);
    for line in marked.split_inclusive('\n') {
        let (body, ending) = match line.strip_suffix('\n') {
            Some(body) => (body, "\n"),
            None => (line, ""),
        };
        match body {
            "<<<<<<< ours" => out.push_str("<<<<<<< yours"),
            ">>>>>>> theirs" => out.push_str(">>>>>>> blueprint"),
            other => out.push_str(other),
        }
        out.push_str(ending);
    }
    out
}

/// Write `bytes` to the project-relative `rel`, keeping the permissions of
/// the file already there (an executable script stays executable).
///
/// The bytes are staged beside the target, inside the project, in a file
/// created with the target's own mode, and then renamed over it. They never
/// pass through the shared temp directory, where another local user could
/// read them, and are never readable more widely than the file they become.
fn write_bytes_into_project(project_root: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    let target = checked_target(project_root, rel)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // The directories may have just been created; check again now they exist.
    let target = checked_target(project_root, rel)?;
    let file_name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let staging = target.with_file_name(format!(".{file_name}.mx-{}", uuid::Uuid::new_v4()));

    let mut open = std::fs::OpenOptions::new();
    // `create_new` fails on anything already at the name, a link included.
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mode = std::fs::metadata(&target)
            .map(|meta| meta.permissions().mode() & 0o777)
            .unwrap_or(0o600);
        open.mode(mode);
    }
    let written = open
        .open(&staging)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&staging, &target));
    if let Err(e) = written {
        let _ = std::fs::remove_file(&staging);
        return Err(e.into());
    }
    Ok(())
}

/// What to do with a `Conflict` file whose changes overlap, so that it
/// cannot be merged cleanly. Without a choice the file is skipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlap {
    /// Write the merge with conflict markers into the file, after backing
    /// the project's version up to `<file>.bak`.
    Markers,
    /// Take the blueprint's version, after backing the project's up.
    TakeBlueprint,
    /// Leave the file as it is and record the blueprint's new version as
    /// seen: the file is "edited locally" from then on.
    KeepMine,
}

/// What `apply` did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Files written from the render (updated or added).
    pub written: Vec<String>,
    /// Files removed because the recipe no longer renders them.
    pub removed: Vec<String>,
    /// Files left alone because applying them would lose a local change.
    pub skipped: Vec<FileStatus>,
    /// Backups made of overwritten files that had local changes.
    pub backups: Vec<String>,
    /// Files whose base copy (see [`BASE_DIR`]) was written by this run.
    pub bases_stored: Vec<String>,
    /// Files both sides changed whose changes were merged cleanly.
    pub merged: Vec<String>,
    /// Files written with conflict markers for the project to resolve.
    pub marked: Vec<String>,
    /// Files left as the project has them, with the blueprint's new version
    /// recorded as seen.
    pub kept_mine: Vec<String>,
}

/// Which files `apply` may touch beyond the safe ones.
#[derive(Debug, Clone, Default)]
pub struct ApplyOptions {
    /// Also apply files with local changes (`Conflict`, `Differs`,
    /// `EditedLocally`, `DeletedLocally`, `Missing`), backing each
    /// overwritten file up to `<file>.bak` first.
    pub force: bool,
    /// Apply exactly these paths, whatever their state (with a backup when
    /// they have local changes), and nothing else.
    pub only: Vec<String>,
    /// Files the recipe no longer renders (`RemovedFromRecipe`) that may be
    /// deleted from the project. A file is never deleted just because the
    /// recipe dropped it: someone has to name it here, or in `only`, or pass
    /// `force`. One that is not named stays, and is reported again next time.
    pub delete: Vec<String>,
    /// Do not merge: a file both sides changed is skipped, as it was before
    /// merging existed.
    pub no_merge: bool,
    /// What to do with each file whose changes overlap, by path.
    pub overlaps: BTreeMap<String, Overlap>,
    /// What to do with overlapping files not named in `overlaps`.
    pub overlap_default: Option<Overlap>,
}

impl ApplyOptions {
    /// Whether `apply` acts on this file under these options.
    pub fn selects(&self, status: &FileStatus) -> bool {
        if status.state == FileState::InSync {
            return false;
        }
        if !self.only.is_empty() {
            return self.only.contains(&status.path);
        }
        self.force
            || status.state.is_safe_to_apply()
            || (status.state == FileState::RemovedFromRecipe && self.delete.contains(&status.path))
    }
}

/// Bring a project's recipe-managed files up to the render, then record the
/// new base in the lock.
///
/// By default only changes that lose nothing are made: a file the project
/// has not changed is updated, a file both sides changed is merged when the
/// changes do not overlap (see [`merge_preview`]), and no file is deleted
/// (see [`ApplyOptions::delete`]). A file that is skipped keeps its old base
/// in the lock (or none), so it is reported again next time.
#[allow(clippy::too_many_arguments)]
pub fn apply(
    project_root: &Path,
    service: &str,
    recipe: &Recipe,
    options: &HashMap<String, String>,
    rendered: &Rendered,
    statuses: &[FileStatus],
    previous: Option<&LockedService>,
    apply_options: &ApplyOptions,
) -> Result<Applied> {
    for path in &apply_options.only {
        if !statuses.iter().any(|s| &s.path == path) {
            return Err(Error::NotFound(format!(
                "{path} is not a file the `{}` blueprint manages for `{service}`",
                recipe.name
            )));
        }
    }

    let mut applied = Applied::default();
    let mut files: BTreeMap<String, String> = BTreeMap::new();

    for status in statuses {
        let path = &status.path;
        let in_project = project_root.join(path);
        let in_render = rendered.dir.path().join(path);
        let old_base = previous.and_then(|p| p.files.get(path));

        let mut selected = apply_options.selects(status);

        // A file both sides changed: merge it if that loses nothing, else do
        // what was chosen for it, else leave it to be skipped below.
        if !selected && status.state == FileState::Conflict && apply_options.only.is_empty() {
            let choice = apply_options
                .overlaps
                .get(path)
                .copied()
                .or(apply_options.overlap_default);
            let merge = if apply_options.no_merge {
                None
            } else {
                Some(merge_preview(
                    project_root,
                    service,
                    rendered,
                    path,
                    old_base.map(String::as_str),
                )?)
            };
            match (merge, choice) {
                (Some(Merge::Clean(merged)), _) => {
                    write_bytes_into_project(project_root, path, &merged)?;
                    files.insert(path.clone(), hash_file(&in_render)?);
                    applied.merged.push(path.clone());
                    continue;
                }
                (Some(Merge::Overlapping(marked)), Some(Overlap::Markers)) => {
                    checked_target(project_root, path)?;
                    let backup = format!("{path}.bak");
                    write_into_project(project_root, &backup, &in_project)?;
                    applied.backups.push(backup);
                    write_bytes_into_project(project_root, path, &marked)?;
                    files.insert(path.clone(), hash_file(&in_render)?);
                    applied.marked.push(path.clone());
                    continue;
                }
                (_, Some(Overlap::KeepMine)) if in_render.is_file() => {
                    files.insert(path.clone(), hash_file(&in_render)?);
                    applied.kept_mine.push(path.clone());
                    continue;
                }
                (_, Some(Overlap::TakeBlueprint)) => selected = true,
                _ => {}
            }
        }

        if status.state == FileState::InSync {
            if in_render.is_file() {
                files.insert(path.clone(), hash_file(&in_render)?);
            }
            continue;
        }

        if !selected {
            // Keep whatever base was known, so the file is classified the
            // same way next time. With none, record the file as the recipe's
            // with an unknown base (empty hash).
            if in_render.is_file() || old_base.is_some() {
                files.insert(path.clone(), old_base.cloned().unwrap_or_default());
            }
            if status.state.is_drift() {
                applied.skipped.push(status.clone());
            }
            continue;
        }

        if in_render.is_file() {
            let has_local_change = !status.state.is_safe_to_apply() && in_project.is_file();
            // Checked before the backup, so a refused target leaves nothing behind.
            checked_target(project_root, path)?;
            if has_local_change {
                let backup = format!("{path}.bak");
                write_into_project(project_root, &backup, &in_project)?;
                applied.backups.push(backup);
            }
            write_into_project(project_root, path, &in_render)?;
            files.insert(path.clone(), hash_file(&in_render)?);
            applied.written.push(path.clone());
        } else if in_project.is_file() {
            // The recipe dropped the file and the project never changed it
            // (or the caller forced it).
            let target = checked_target(project_root, path)?;
            if status.state != FileState::RemovedFromRecipe {
                let backup = format!("{path}.bak");
                write_into_project(project_root, &backup, &in_project)?;
                applied.backups.push(backup);
            }
            std::fs::remove_file(&target)?;
            applied.removed.push(path.clone());
        }
    }

    applied.bases_stored = sync_bases(project_root, service, &files, rendered.dir.path())?;

    let mut lock = RecipeLock::load(project_root)?;
    lock.version = LOCK_VERSION;
    lock.services
        .insert(service.to_string(), entry_for(recipe, options, files));
    lock.save(project_root)?;
    Ok(applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_with_a_base_says_who_changed_the_file() {
        use FileState::*;
        let (a, b, c) = (Some("a"), Some("b"), Some("c"));
        // base, current, rendered
        assert_eq!(classify(a, a, a), InSync);
        assert_eq!(classify(a, a, b), RecipeChanged);
        assert_eq!(classify(a, b, a), EditedLocally);
        assert_eq!(classify(a, b, c), Conflict);
        // Both sides made the same change: nothing to do.
        assert_eq!(classify(a, b, b), InSync);
        assert_eq!(classify(a, None, a), DeletedLocally);
        assert_eq!(classify(a, None, b), Conflict);
        assert_eq!(classify(a, a, None), RemovedFromRecipe);
        assert_eq!(classify(a, b, None), EditedLocally);
        assert_eq!(classify(a, None, None), InSync);
    }

    #[test]
    fn classification_without_a_base_cannot_assign_blame() {
        use FileState::*;
        let (a, b) = (Some("a"), Some("b"));
        assert_eq!(classify(None, a, a), InSync);
        assert_eq!(classify(None, a, b), Differs);
        assert_eq!(classify(None, None, a), Missing);
    }

    #[test]
    fn only_recipe_side_changes_are_applied_without_force() {
        use FileState::*;
        for state in [RecipeChanged, NewInRecipe] {
            assert!(state.is_safe_to_apply() && state.is_drift(), "{state:?}");
        }
        for state in [Conflict, Differs, Missing, RemovedFromRecipe] {
            assert!(!state.is_safe_to_apply() && state.is_drift(), "{state:?}");
        }
        for state in [InSync, EditedLocally, DeletedLocally] {
            assert!(!state.is_safe_to_apply() && !state.is_drift(), "{state:?}");
        }
    }

    #[test]
    fn names_and_paths_from_a_committed_lock_cannot_leave_their_directory() {
        for ok in ["zola", "rust-api", "web_2", "v1.2"] {
            assert!(is_safe_name(ok), "{ok}");
        }
        for bad in ["", ".", "..", "../x", "a/b", "a\\b", "/abs", "a b", "é"] {
            assert!(!is_safe_name(bad), "{bad:?}");
        }
        for ok in ["a", "docker/compose/web.yml", "apps/web/.gitignore"] {
            assert!(is_contained_path(ok), "{ok}");
        }
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "./a"] {
            assert!(!is_contained_path(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_lock_naming_paths_outside_the_project_is_refused_on_load() {
        let dir = tempfile::tempdir().unwrap();
        let write = |body: &str| {
            std::fs::create_dir_all(dir.path().join("docker/.config")).unwrap();
            std::fs::write(dir.path().join(LOCK_PATH), body).unwrap();
        };
        let entry = |recipe: &str, file: &str| {
            format!(
                r#"{{ "version": 1, "services": {{ "web": {{
                    "recipe": "{recipe}", "mx_version": "0", "rendered_at": "t",
                    "files": {{ "{file}": "abc" }} }} }} }}"#
            )
        };

        write(&entry("zola", "docker/compose/web.yml"));
        assert!(RecipeLock::load(dir.path()).is_ok());

        for (recipe, file) in [
            ("zola", "../outside.txt"),
            ("zola", "/etc/hosts"),
            ("zola", "a/../../outside.txt"),
            ("../../evil", "docker/compose/web.yml"),
            ("a/b", "docker/compose/web.yml"),
        ] {
            write(&entry(recipe, file));
            let err = RecipeLock::load(dir.path())
                .expect_err(&format!("{recipe} {file} must be refused"))
                .to_string();
            assert!(err.contains(LOCK_PATH), "{err}");
        }
    }

    #[test]
    fn a_project_without_a_lock_has_an_empty_one_and_a_newer_format_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let lock = RecipeLock::load(dir.path()).unwrap();
        assert!(lock.services.is_empty());

        lock.save(dir.path()).unwrap();
        assert!(dir.path().join(LOCK_PATH).is_file());
        assert_eq!(RecipeLock::load(dir.path()).unwrap(), lock);

        std::fs::write(
            dir.path().join(LOCK_PATH),
            r#"{ "version": 99, "services": {} }"#,
        )
        .unwrap();
        let err = RecipeLock::load(dir.path()).unwrap_err().to_string();
        assert!(err.contains("update mx"), "{err}");
    }
}

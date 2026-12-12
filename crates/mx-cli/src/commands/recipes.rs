//! `mx blueprints` command - Manage blueprints

use anyhow::Result;
use clap::{Args, Subcommand};
use console::style;

use mx_lib::project::ProjectDetector;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use mx_lib::recipe::lock::{self, ApplyOptions, FileState, Merge, Overlap};
use mx_lib::recipe::{Recipe, RecipeInstaller};
use mx_lib::unyform::UnyformClient;
use mx_lib::{is_initialized, templates_dir};

/// Manage blueprints
#[derive(Args, Debug)]
pub struct RecipesCommand {
    #[command(subcommand)]
    command: Option<RecipesSubcommand>,
}

#[derive(Subcommand, Debug)]
enum RecipesSubcommand {
    /// List available blueprints
    List,
    /// Alias for list
    Ls,
    /// Show blueprint details
    Info {
        /// Blueprint name
        name: String,
    },
    /// Pull a blueprint from Unyform
    Pull {
        /// Blueprint name (optionally with @version)
        name: String,
    },
    /// Apply a blueprint to the current project
    Apply {
        /// Blueprint name (optionally with @version)
        name: String,
        /// Auto-fix dependency drift
        #[arg(long)]
        fix: bool,
    },
    /// List available versions for a blueprint
    Versions {
        /// Blueprint name
        name: String,
    },
    /// Compare a service's files with what its blueprint renders now
    Diff {
        /// Service name (as given to `mx add`)
        service: String,
        /// Blueprint to compare against, for a service with no lock entry
        #[arg(long = "blueprint", value_name = "BLUEPRINT", alias = "recipe")]
        recipe: Option<String>,
        /// Blueprint options as key=value (replaces the recorded ones)
        #[arg(long = "opt", value_name = "KEY=VALUE")]
        options: Vec<String>,
        /// List the files only, without the line-by-line differences
        #[arg(long)]
        stat: bool,
        /// Exit 1 when the blueprint has changes the project lacks
        #[arg(long)]
        exit_code: bool,
    },
    /// Bring a service's files up to its blueprint, keeping local edits
    Update {
        /// Service name (as given to `mx add`)
        service: String,
        /// Blueprint to update from, for a service with no lock entry
        #[arg(long = "blueprint", value_name = "BLUEPRINT", alias = "recipe")]
        recipe: Option<String>,
        /// Blueprint options as key=value (replaces the recorded ones)
        #[arg(long = "opt", value_name = "KEY=VALUE")]
        options: Vec<String>,
        /// Show what would change and write nothing
        #[arg(long)]
        dry_run: bool,
        /// Also overwrite files with local changes (each is backed up to <file>.bak)
        #[arg(long)]
        force: bool,
        /// Apply only this file, whatever its state (repeatable; backed up if changed)
        #[arg(long, value_name = "PATH")]
        only: Vec<String>,
        /// Apply without asking. Files the blueprint dropped are kept
        #[arg(long, short = 'y')]
        yes: bool,
        /// Do not merge files both sides changed; skip them
        #[arg(long)]
        no_merge: bool,
        /// Where both sides changed the same lines, write both versions into the
        /// file between conflict markers (your version is backed up to <file>.bak)
        #[arg(long)]
        conflict_markers: bool,
    },
    /// Manage cached blueprints
    Cache {
        /// Action: list, clear
        action: Option<String>,
    },
}

/// A service's blueprint, rendered now, compared with the project.
struct ServicePlan {
    project_root: PathBuf,
    recipe: Recipe,
    options: HashMap<String, String>,
    rendered: lock::Rendered,
    statuses: Vec<lock::FileStatus>,
    previous: Option<lock::LockedService>,
    /// For each file both sides changed: what merging it would give.
    merges: BTreeMap<String, Merge>,
}

impl ServicePlan {
    /// Files both sides changed in different places: merged without loss.
    fn clean_merges(&self) -> usize {
        self.merges
            .values()
            .filter(|m| matches!(m, Merge::Clean(_)))
            .count()
    }

    /// Files both sides changed in the same place, by path.
    fn overlapping(&self) -> Vec<&String> {
        self.merges
            .iter()
            .filter(|(_, m)| matches!(m, Merge::Overlapping(_)))
            .map(|(path, _)| path)
            .collect()
    }
}

impl RecipesCommand {
    pub async fn run(&self) -> Result<()> {
        match &self.command {
            Some(RecipesSubcommand::List) | Some(RecipesSubcommand::Ls) | None => {
                self.list_recipes().await
            }
            Some(RecipesSubcommand::Info { name }) => self.show_info(name).await,
            Some(RecipesSubcommand::Pull { name }) => self.pull_recipe(name).await,
            Some(RecipesSubcommand::Apply { name, fix }) => self.apply_recipe(name, *fix).await,
            Some(RecipesSubcommand::Versions { name }) => self.show_versions(name).await,
            Some(RecipesSubcommand::Diff {
                service,
                recipe,
                options,
                stat,
                exit_code,
            }) => self.diff_service(service, recipe.as_deref(), options, *stat, *exit_code),
            Some(RecipesSubcommand::Update {
                service,
                recipe,
                options,
                dry_run,
                force,
                only,
                yes,
                no_merge,
                conflict_markers,
            }) => self.update_service(
                service,
                recipe.as_deref(),
                options,
                *dry_run,
                *yes,
                ApplyOptions {
                    force: *force,
                    only: only.clone(),
                    delete: Vec::new(),
                    no_merge: *no_merge,
                    overlaps: BTreeMap::new(),
                    overlap_default: conflict_markers.then_some(Overlap::Markers),
                },
            ),
            Some(RecipesSubcommand::Cache { action }) => {
                self.manage_cache(action.as_deref().unwrap_or("list")).await
            }
        }
    }

    async fn list_recipes(&self) -> Result<()> {
        if !is_initialized() {
            anyhow::bail!("MechCrate not initialized. Run 'mx init' first to install templates.");
        }

        let templates_root = templates_dir()?;
        let installer = RecipeInstaller::new(&templates_root)?;
        let recipes = installer.list_recipes()?;

        println!("{}", style("Local Blueprints").bold());
        println!("{}", style("─".repeat(40)).dim());

        if recipes.is_empty() {
            println!("  No local blueprints found");
        } else {
            for recipe in &recipes {
                println!(
                    "  {} {} - {}",
                    style("•").cyan(),
                    style(&recipe.name).green(),
                    recipe.display_description()
                );
            }
        }

        // Try to list remote recipes if logged in
        let unyform = UnyformClient::new();
        if unyform.is_logged_in() {
            println!();
            println!("{}", style("Organization Blueprints").bold());
            println!("{}", style("─".repeat(40)).dim());

            match unyform.list_recipes().await {
                Ok(response) => {
                    if response.recipes.is_empty() {
                        println!("  No organization blueprints found");
                    } else {
                        for recipe in &response.recipes {
                            println!(
                                "  {} {} @ {} - {}",
                                style("•").magenta(),
                                style(&recipe.name).green(),
                                recipe.version,
                                recipe.description.as_deref().unwrap_or("No description")
                            );
                        }
                    }
                }
                Err(e) => {
                    println!("  {} Failed to fetch: {}", style("!").yellow(), e);
                }
            }
        }

        Ok(())
    }

    async fn show_info(&self, name: &str) -> Result<()> {
        if !is_initialized() {
            anyhow::bail!("MechCrate not initialized. Run 'mx init' first to install templates.");
        }

        let templates_root = templates_dir()?;
        let installer = RecipeInstaller::new(&templates_root)?;
        let recipe = installer.load_recipe(name)?;

        println!("{}", style(&recipe.display_title()).bold());
        println!("{}", style("─".repeat(40)).dim());
        println!();
        println!("{}", recipe.display_description());

        if !recipe.features.is_empty() {
            println!();
            println!("{}", style("Features:").bold());
            for feature in &recipe.features {
                println!("  {} {}", style("•").cyan(), feature);
            }
        }

        if !recipe.options.is_empty() {
            println!();
            println!("{}", style("Options:").bold());
            for (name, opt) in &recipe.options {
                let default = opt.default.as_deref().unwrap_or("(none)");
                let desc = opt.description.as_deref().unwrap_or("");
                println!(
                    "  {} {} = {} - {}",
                    style("--").dim(),
                    style(name).green(),
                    style(default).yellow(),
                    desc
                );
            }
        }

        if !recipe.services.is_empty() {
            println!();
            println!("{}", style("Services:").bold());
            for service in &recipe.services {
                let desc = service.description.as_deref().unwrap_or("");
                println!("  {} {} - {}", style("•").cyan(), service.name, desc);
            }
        }

        Ok(())
    }

    /// Render the service's blueprint as it is now and compare it with the
    /// project. Shared by `diff` and `update`.
    fn plan_service(
        &self,
        service: &str,
        recipe_flag: Option<&str>,
        option_flags: &[String],
    ) -> Result<ServicePlan> {
        if !lock::is_safe_name(service) {
            anyhow::bail!(
                "`{service}` is not a service name: use the name given to `mx add` \
                 (letters, digits, `.`, `_`, `-`)"
            );
        }
        let project_root = ProjectDetector::new().find_root_from_cwd()?;
        let recipe_lock = lock::RecipeLock::load(&project_root)?;
        let previous = recipe_lock.services.get(service).cloned();

        let recipe_name = match (recipe_flag, &previous) {
            (Some(name), Some(entry)) if name != entry.recipe => anyhow::bail!(
                "`{service}` was added from the `{}` blueprint ({}); it cannot be compared with `{name}`",
                entry.recipe,
                lock::LOCK_PATH
            ),
            (Some(name), _) => name.to_string(),
            (None, Some(entry)) => entry.recipe.clone(),
            (None, None) => anyhow::bail!(
                "`{service}` has no entry in {}: it was added before mx recorded blueprints. \
                 Name its blueprint: mx blueprints diff {service} --blueprint <blueprint>",
                lock::LOCK_PATH
            ),
        };

        // Options: the ones given now, else the ones recorded at add time.
        let mut options: HashMap<String, String> = HashMap::new();
        if option_flags.is_empty() {
            if let Some(entry) = &previous {
                options.extend(entry.options.clone());
            }
        } else {
            for opt in option_flags {
                let (key, value) = opt
                    .split_once('=')
                    .ok_or_else(|| anyhow::anyhow!("--opt takes key=value, got `{opt}`"))?;
                options.insert(key.to_string(), value.to_string());
            }
        }

        // The name comes from a flag or from the committed lock, and is joined
        // onto the templates directory: it has to be one of the recipes there.
        let mut installer = RecipeInstaller::new(templates_dir()?)?;
        if !lock::is_safe_name(&recipe_name)
            || !installer
                .list_recipes()?
                .iter()
                .any(|recipe| recipe.name == recipe_name)
        {
            anyhow::bail!("there is no `{recipe_name}` blueprint (see `mx blueprints list`)");
        }
        let recipe = installer
            .load_recipe(&recipe_name)
            .map_err(|e| anyhow::anyhow!("cannot load the `{recipe_name}` blueprint: {e}"))?;
        // An option given now has to be one the recipe declares: a typo
        // would otherwise render the defaults and look like "no change".
        // (Whatever the values hold, a rendered destination that leaves the
        // project is refused by the installer.)
        if let Some(unknown) = option_flags
            .iter()
            .filter_map(|opt| opt.split_once('=').map(|(key, _)| key))
            .find(|key| !recipe.options.contains_key(*key))
        {
            anyhow::bail!(
                "the `{recipe_name}` blueprint has no option `{unknown}` (see `mx blueprints info {recipe_name}`)"
            );
        }
        let rendered = lock::render_to_scratch(&mut installer, &recipe, service, &options)?;
        let statuses = lock::compare(
            &project_root,
            &rendered,
            previous.as_ref().map(|entry| &entry.files),
        )?;

        let mut merges = BTreeMap::new();
        for status in statuses.iter().filter(|s| s.state == FileState::Conflict) {
            let base_hash = previous
                .as_ref()
                .and_then(|entry| entry.files.get(&status.path))
                .map(String::as_str);
            merges.insert(
                status.path.clone(),
                lock::merge_preview(&project_root, service, &rendered, &status.path, base_hash)?,
            );
        }

        Ok(ServicePlan {
            project_root,
            recipe,
            options,
            rendered,
            statuses,
            previous,
            merges,
        })
    }

    fn print_plan_header(&self, service: &str, plan: &ServicePlan) {
        let recipe_version = plan.recipe.version.as_deref().unwrap_or("unversioned");
        println!(
            "{} {} against blueprint {} ({}, mx {})",
            style("Service").bold(),
            style(service).green(),
            style(&plan.recipe.name).green(),
            recipe_version,
            env!("CARGO_PKG_VERSION")
        );
        match &plan.previous {
            Some(entry) => println!(
                "  added from {} {} with mx {} on {}",
                entry.recipe,
                entry.recipe_version.as_deref().unwrap_or("unversioned"),
                entry.mx_version,
                entry.rendered_at
            ),
            None => println!(
                "  no lock entry: files can only be compared with the blueprint, \
                 not attributed to a side"
            ),
        }
        println!();
    }

    fn print_statuses(&self, plan: &ServicePlan) {
        for status in &plan.statuses {
            if status.state == FileState::InSync {
                continue;
            }
            let merge = plan.merges.get(&status.path);
            let clean = matches!(merge, Some(Merge::Clean(_)));
            let label = format!("{:<20}", status.state.label());
            let label = if status.state.is_safe_to_apply() || clean {
                style(label).green()
            } else if status.state.is_drift() {
                style(label).yellow()
            } else {
                style(label).dim()
            };
            // For a file both sides changed, say what a merge would do.
            let note = match merge {
                Some(Merge::Clean(_)) => " (different parts: merges cleanly)".to_string(),
                Some(Merge::Overlapping(_)) => " (same lines: cannot merge)".to_string(),
                Some(Merge::Unavailable(why)) => format!(" ({}: cannot merge)", why.label()),
                None => String::new(),
            };
            println!("  {} {}{}", label, status.path, style(note).dim());
        }
    }

    fn diff_service(
        &self,
        service: &str,
        recipe: Option<&str>,
        options: &[String],
        stat: bool,
        exit_code: bool,
    ) -> Result<()> {
        let plan = self.plan_service(service, recipe, options)?;
        self.print_plan_header(service, &plan);

        let in_sync = plan
            .statuses
            .iter()
            .filter(|s| s.state == FileState::InSync)
            .count();
        let drift: Vec<&lock::FileStatus> = plan
            .statuses
            .iter()
            .filter(|s| s.state.is_drift())
            .collect();
        let local = plan.statuses.len() - in_sync - drift.len();

        self.print_statuses(&plan);
        if plan.statuses.len() != in_sync {
            println!();
        }
        println!(
            "{} files: {} in sync, {} where the blueprint differs, {} changed only in this project",
            plan.statuses.len(),
            in_sync,
            drift.len(),
            local
        );

        if !stat {
            for status in &drift {
                // The whole file as deletions says nothing the listing did not.
                if status.state == FileState::RemovedFromRecipe {
                    continue;
                }
                if let Some(diff) =
                    lock::unified_diff(&plan.project_root, &plan.rendered, &status.path)
                {
                    println!();
                    println!(
                        "{}",
                        style(format!("── {} ({})", status.path, status.state.label())).bold()
                    );
                    print!("{diff}");
                }
            }
        }

        if !drift.is_empty() {
            println!();
            if drift.iter().any(|s| s.state.is_safe_to_apply()) || plan.clean_merges() > 0 {
                println!(
                    "Run `mx blueprints update {service}` to apply the changes that lose no local edit \
                     (files changed on both sides in different places are merged)."
                );
            } else {
                println!(
                    "Every difference touches a file this project changed (or has no recorded base). \
                     Apply one with `mx blueprints update {service} --only <path>`, or all with `--force`; \
                     each overwritten file is backed up to <file>.bak."
                );
            }
            if exit_code {
                std::process::exit(1);
            }
        }
        Ok(())
    }

    fn update_service(
        &self,
        service: &str,
        recipe: Option<&str>,
        options: &[String],
        dry_run: bool,
        yes: bool,
        mut apply_options: ApplyOptions,
    ) -> Result<()> {
        let plan = self.plan_service(service, recipe, options)?;
        self.print_plan_header(service, &plan);

        if dry_run {
            self.print_statuses(&plan);
            println!();
            println!("Dry run: nothing written.");
            return Ok(());
        }

        // Nothing in the project changes without a yes: from `--yes`, or from
        // the person at the terminal. A file the recipe dropped is asked about
        // on its own, and is kept when nobody is there to ask.
        let merging = apply_options.only.is_empty() && !apply_options.force;
        let clean = if merging && !apply_options.no_merge {
            plan.clean_merges()
        } else {
            0
        };
        let overlapping = if merging && !apply_options.no_merge {
            plan.overlapping()
        } else {
            Vec::new()
        };
        let marking = if apply_options.overlap_default == Some(Overlap::Markers) {
            overlapping.len()
        } else {
            0
        };
        let writes = plan
            .statuses
            .iter()
            .filter(|s| apply_options.selects(s))
            .count()
            + clean
            + marking;
        let dropped: Vec<&lock::FileStatus> = plan
            .statuses
            .iter()
            .filter(|s| s.state == FileState::RemovedFromRecipe && !apply_options.selects(s))
            .collect();
        if writes > 0 || !dropped.is_empty() || !overlapping.is_empty() {
            self.print_statuses(&plan);
            println!();
        }
        use std::io::IsTerminal;
        let at_terminal = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
        let asks_overlaps = !overlapping.is_empty() && marking == 0;
        if !yes && !at_terminal {
            if writes > 0 || (!dropped.is_empty() && apply_options.only.is_empty()) {
                anyhow::bail!(
                    "`mx blueprints update` asks before it writes, and this is not a terminal. \
                     Pass --yes to apply (see the plan first with --dry-run)."
                );
            }
        } else if !yes
            && (writes > 0
                || (!dropped.is_empty() && apply_options.only.is_empty())
                || asks_overlaps)
        {
            let mut chosen = 0;
            if asks_overlaps {
                let choices = [
                    "Skip it for now",
                    "Write both versions into the file, between conflict markers (mine kept as .bak)",
                    "Take the blueprint's version (mine kept as .bak)",
                    "Keep mine and stop reporting this change",
                ];
                for path in &overlapping {
                    let pick = dialoguer::Select::new()
                        .with_prompt(format!(
                            "{path}: you and the blueprint changed the same lines"
                        ))
                        .items(&choices)
                        .default(0)
                        .interact()?;
                    let choice = match pick {
                        1 => Overlap::Markers,
                        2 => Overlap::TakeBlueprint,
                        3 => Overlap::KeepMine,
                        _ => continue,
                    };
                    if choice != Overlap::KeepMine {
                        chosen += 1;
                    }
                    apply_options.overlaps.insert((*path).clone(), choice);
                }
            }
            if apply_options.only.is_empty() {
                for status in &dropped {
                    let delete = dialoguer::Confirm::new()
                        .with_prompt(format!(
                            "The blueprint no longer has {}. Delete it from this project?",
                            status.path
                        ))
                        .default(false)
                        .interact()?;
                    if delete {
                        apply_options.delete.push(status.path.clone());
                    }
                }
            }
            let changes = writes + apply_options.delete.len() + chosen;
            if changes == 0 {
                println!("Nothing to apply.");
            } else if !dialoguer::Confirm::new()
                .with_prompt(format!("Apply {changes} change(s) to this project?"))
                .default(false)
                .interact()?
            {
                println!("Nothing written.");
                return Ok(());
            }
        }

        let applied = lock::apply(
            &plan.project_root,
            service,
            &plan.recipe,
            &plan.options,
            &plan.rendered,
            &plan.statuses,
            plan.previous.as_ref(),
            &apply_options,
        )?;

        for path in &applied.written {
            println!("  {} {}", style("updated").green(), path);
        }
        for path in &applied.merged {
            println!("  {} {}", style("merged ").green(), path);
        }
        for path in &applied.marked {
            println!("  {} {}", style("markers").yellow(), path);
        }
        for path in &applied.kept_mine {
            println!("  {} {}", style("kept   ").dim(), path);
        }
        for path in &applied.removed {
            println!("  {} {}", style("removed").green(), path);
        }
        for backup in &applied.backups {
            println!("  {} {}", style("backup ").dim(), backup);
        }
        for status in &applied.skipped {
            println!(
                "  {} {} ({})",
                style("skipped").yellow(),
                status.path,
                status.state.label()
            );
        }

        println!();
        println!(
            "{} {} updated, {} merged, {} removed, {} skipped. {} now records this render.",
            style("✓").green().bold(),
            applied.written.len(),
            applied.merged.len(),
            applied.removed.len(),
            applied.skipped.len(),
            lock::LOCK_PATH
        );
        let kept: Vec<&lock::FileStatus> = applied
            .skipped
            .iter()
            .filter(|s| s.state == FileState::RemovedFromRecipe)
            .collect();
        if applied.skipped.len() > kept.len() {
            println!(
                "Skipped files have local changes that could not be merged. Review them with \
                 `mx blueprints diff {service}`, then take the blueprint's version of one with \
                 `--only <path>` or of all with `--force`, or get both versions in the file with \
                 `--conflict-markers` (each replaced file is backed up to <file>.bak)."
            );
        }
        if !applied.marked.is_empty() {
            println!(
                "{} file(s) now hold both versions between `<<<<<<< yours` and `>>>>>>> blueprint`. \
                 Edit each to the result you want; your version before this is in <file>.bak.",
                applied.marked.len()
            );
        }
        if !kept.is_empty() {
            println!(
                "The blueprint no longer has {} file(s) this project still holds; they were kept. \
                 Delete one with `mx blueprints update {service} --only <path>`.",
                kept.len()
            );
        }
        if !applied.bases_stored.is_empty() {
            println!(
                "Kept the blueprint's original of {} file(s) in {}/{service}. Commit it with the lock.",
                applied.bases_stored.len(),
                lock::BASE_DIR
            );
        }
        if !applied.written.is_empty() || !applied.removed.is_empty() || !applied.merged.is_empty()
        {
            println!("Rebuild to pick the changes up: make dev s={service}");
        }
        Ok(())
    }

    async fn pull_recipe(&self, name_spec: &str) -> Result<()> {
        let (name, version) = Self::parse_name_version(name_spec);

        let unyform = UnyformClient::new();
        if !unyform.is_logged_in() {
            anyhow::bail!("Not logged in. Run 'mx login' first.");
        }

        println!(
            "{} Pulling blueprint: {}{}",
            style("→").cyan().bold(),
            style(name).green(),
            version.map(|v| format!("@{}", v)).unwrap_or_default()
        );

        let recipe = unyform.get_recipe(name, version).await?;
        let org = unyform.get_default_org()?;
        let cache_path = unyform.cache_recipe(&org, &recipe)?;

        println!(
            "{} Blueprint cached: {}",
            style("✓").green().bold(),
            cache_path.display()
        );

        Ok(())
    }

    async fn apply_recipe(&self, name_spec: &str, _fix: bool) -> Result<()> {
        let (name, version) = Self::parse_name_version(name_spec);

        let detector = ProjectDetector::new();
        let project_root = detector.find_root_from_cwd()?;

        let unyform = UnyformClient::new();
        if !unyform.is_logged_in() {
            anyhow::bail!("Not logged in. Run 'mx login' first.");
        }

        println!(
            "{} Applying blueprint: {}{}",
            style("→").cyan().bold(),
            style(name).green(),
            version.map(|v| format!("@{}", v)).unwrap_or_default()
        );

        let recipe = unyform.get_recipe(name, version).await?;

        // Create coding rules from patterns
        let rules_dir = project_root.join(".cursor").join("rules");
        std::fs::create_dir_all(&rules_dir)?;

        let rules_file = rules_dir.join(format!("{}-patterns.md", name));
        let mut rules_content = format!("# {} Coding Patterns\n\n", recipe.name);
        rules_content.push_str("Generated from organizational blueprint.\n\n");

        for pattern in &recipe.patterns {
            if let Some(obj) = pattern.as_object() {
                if let (Some(name), Some(desc)) = (obj.get("name"), obj.get("description")) {
                    rules_content.push_str(&format!(
                        "## {}\n\n{}\n\n",
                        name.as_str().unwrap_or(""),
                        desc.as_str().unwrap_or("")
                    ));

                    if let Some(rules) = obj.get("rules").and_then(|r| r.as_array()) {
                        rules_content.push_str("### Rules\n\n");
                        for rule in rules {
                            if let Some(r) = rule.as_str() {
                                rules_content.push_str(&format!("- {}\n", r));
                            }
                        }
                        rules_content.push('\n');
                    }
                }
            }
        }

        std::fs::write(&rules_file, &rules_content)?;

        println!("{} Created: {}", style("✓").green(), rules_file.display());
        println!(
            "{} Applied {} coding patterns",
            style("✓").green().bold(),
            recipe.patterns.len()
        );

        Ok(())
    }

    async fn show_versions(&self, name: &str) -> Result<()> {
        let unyform = UnyformClient::new();
        if !unyform.is_logged_in() {
            anyhow::bail!("Not logged in. Run 'mx login' first.");
        }

        let response = unyform.get_recipe_versions(name).await?;

        println!("{} {}", style("Versions for").bold(), style(name).green());
        println!("{}", style("─".repeat(40)).dim());

        for version in &response.versions {
            let latest = if version.is_latest {
                style(" (latest)").yellow()
            } else {
                style("").dim()
            };
            println!(
                "  {} {}{} - {}",
                style("•").cyan(),
                version.version,
                latest,
                version.generated_at
            );
        }

        Ok(())
    }

    async fn manage_cache(&self, action: &str) -> Result<()> {
        let unyform = UnyformClient::new();

        match action {
            "clear" => {
                unyform.clear_cache()?;
                println!("{} Blueprint cache cleared", style("✓").green().bold());
            }
            _ => {
                let cached = unyform.list_cached_recipes()?;

                println!("{}", style("Cached Blueprints").bold());
                println!("{}", style("─".repeat(40)).dim());

                if cached.is_empty() {
                    println!("  No cached blueprints");
                    println!();
                    println!("  Pull blueprints with: mx blueprints pull <name>");
                } else {
                    for (org, name, versions) in &cached {
                        println!(
                            "  {} {}/{}: {}",
                            style("•").cyan(),
                            org,
                            style(name).green(),
                            versions.join(", ")
                        );
                    }
                }
            }
        }

        Ok(())
    }

    fn parse_name_version(spec: &str) -> (&str, Option<&str>) {
        if let Some((name, version)) = spec.split_once('@') {
            (name, Some(version))
        } else {
            (spec, None)
        }
    }
}

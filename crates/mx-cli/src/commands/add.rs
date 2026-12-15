//! `mx add` command - Add a service to the project

use std::collections::HashMap;

use anyhow::Result;
use clap::Args;
use console::style;
use dialoguer::{Confirm, Input, Select};
use std::io::IsTerminal;

use mx_lib::project::ProjectDetector;
use mx_lib::recipe::{InitAppOutcome, Recipe, RecipeInstaller};
use mx_lib::{is_initialized, templates_dir};

/// Add a service to the project
#[derive(Args, Debug)]
pub struct AddCommand {
    /// Service name
    name: String,

    /// Blueprint to use
    #[arg(
        short = 'b',
        long = "blueprint",
        value_name = "BLUEPRINT",
        short_alias = 'r',
        alias = "recipe"
    )]
    recipe: Option<String>,

    /// Custom domain
    #[arg(long)]
    domain: Option<String>,

    /// Additional options (key=value)
    #[arg(long = "opt", value_name = "KEY=VALUE")]
    options: Vec<String>,

    /// Switch on optional blueprint features, e.g. `--with scheduler,ssr`
    /// (shorthand for `--opt <feature>=true`)
    #[arg(long = "with", value_name = "FEATURE", value_delimiter = ',')]
    with: Vec<String>,

    /// Never ask about blueprint options; take the defaults for anything not
    /// passed with --opt or --with
    #[arg(long)]
    no_prompt: bool,
}

impl AddCommand {
    pub async fn run(&self) -> Result<()> {
        // Check if MechCrate is initialized
        if !is_initialized() {
            anyhow::bail!("MechCrate not initialized. Run 'mx init' first to install templates.");
        }

        // Find project root
        let detector = ProjectDetector::new();
        let project_root = detector.find_root_from_cwd()?;

        println!(
            "{} Adding service: {}",
            style("→").cyan().bold(),
            style(&self.name).green()
        );

        // Get templates directory
        let templates_root = templates_dir()?;
        let mut installer = RecipeInstaller::new(&templates_root)?;

        // Get recipe
        let recipe_name = match &self.recipe {
            Some(r) => r.clone(),
            None => self.prompt_recipe(&installer)?,
        };

        let recipe = installer.load_recipe(&recipe_name)?;

        // Build options
        let mut option_values = HashMap::new();

        // Add domain if specified
        if let Some(domain) = &self.domain {
            option_values.insert("domain".to_string(), domain.clone());
        }

        // Parse additional options
        for opt in &self.options {
            if let Some((key, value)) = opt.split_once('=') {
                option_values.insert(key.to_string(), value.to_string());
            }
        }

        // `--with a,b` is `--opt a=true --opt b=true`, checked against what the
        // recipe actually declares so a typo is an error, not a silent no-op.
        for feature in self.with.iter().map(|f| f.trim()).filter(|f| !f.is_empty()) {
            if !recipe.options.contains_key(feature) {
                let mut known = promptable_options(&recipe)
                    .into_iter()
                    .map(|(name, _)| name)
                    .collect::<Vec<_>>();
                known.sort();
                anyhow::bail!(
                    "blueprint `{}` has no option `{}` to switch on with --with (it offers: {})",
                    recipe.name,
                    feature,
                    if known.is_empty() {
                        "none".to_string()
                    } else {
                        known.join(", ")
                    }
                );
            }
            option_values.insert(feature.to_string(), "true".to_string());
        }

        // Ask about the options the recipe marks as worth asking about, but
        // only on a real terminal: scripts, CI and agents get the defaults.
        if !self.no_prompt && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            self.prompt_options(&recipe, &mut option_values)?;
        }

        // Recipes with an app scaffolder shell out to `npm create` / `nuxi init`
        // / `zola init`, which download before they print anything. Say so, or a
        // minute of silence reads as a hang.
        if recipe.init_app.is_some() {
            println!(
                "{} Scaffolding the app (running the framework's own initializer)…",
                style("→").cyan()
            );
        }

        // Install the recipe
        let result = installer.install(&recipe, &project_root, &self.name, &option_values)?;

        // Record what was rendered, so `mx recipes diff` can later tell a
        // recipe change from a local edit. The service is installed either
        // way; a lock that cannot be written is a warning, not a failure.
        let locked = mx_lib::recipe::lock::record_install(
            &mut installer,
            &recipe,
            &project_root,
            &self.name,
            &option_values,
        );

        // Print results
        println!();
        match &result.init_app {
            Some(InitAppOutcome::Ran { command }) => {
                println!("Scaffolded with: {}", style(command).dim());
            }
            Some(InitAppOutcome::Reinitialized {
                command,
                target_dir,
            }) => {
                println!(
                    "{} force_init: deleted {} and re-scaffolded",
                    style("!").yellow().bold(),
                    style(target_dir).dim()
                );
                println!("Scaffolded with: {}", style(command).dim());
            }
            Some(InitAppOutcome::SkippedExisting { target_dir }) => {
                println!(
                    "Scaffolder skipped: {} already holds an app",
                    style(target_dir).dim()
                );
            }
            None => {}
        }
        println!(
            "{} Service added: {}",
            style("✓").green().bold(),
            style(&self.name).green()
        );

        if !result.directories_created.is_empty() {
            println!();
            println!("Directories created:");
            for dir in &result.directories_created {
                println!("  {}", style(dir).dim());
            }
        }

        if !result.files_created.is_empty() {
            println!();
            println!("Files created:");
            for file in result.files_created.iter().take(10) {
                println!("  {}", style(file).dim());
            }
            if result.files_created.len() > 10 {
                println!("  ... and {} more", result.files_created.len() - 10);
            }
        }

        println!();
        match locked {
            Ok(entry) => println!(
                "Recorded in {} ({} files), with the originals beside it. Commit both: `mx blueprints diff {}` uses them.",
                style(mx_lib::recipe::lock::LOCK_PATH).dim(),
                entry.files.len(),
                self.name
            ),
            Err(e) => println!(
                "{} could not record the blueprint in {}: {}",
                style("!").yellow().bold(),
                mx_lib::recipe::lock::LOCK_PATH,
                e
            ),
        }

        if !result.next_steps.is_empty() {
            println!();
            println!("Next steps:");
            for step in &result.next_steps {
                println!("  {}", step);
            }
        }

        Ok(())
    }

    /// Ask for every option that carries a `prompt` and was not already given.
    fn prompt_options(
        &self,
        recipe: &Recipe,
        option_values: &mut HashMap<String, String>,
    ) -> Result<()> {
        for (name, question) in promptable_options(recipe) {
            if option_values.contains_key(&name) {
                continue;
            }
            let default = recipe.get_option_default(&name).unwrap_or_default();
            let value = if is_boolean_default(default) {
                Confirm::new()
                    .with_prompt(question)
                    .default(mx_lib::template::is_truthy(default))
                    .interact()?
                    .to_string()
            } else {
                Input::<String>::new()
                    .with_prompt(question)
                    .default(default.to_string())
                    .interact_text()?
            };
            option_values.insert(name, value);
        }
        Ok(())
    }

    fn prompt_recipe(&self, installer: &RecipeInstaller) -> Result<String> {
        let recipes = installer.list_recipes()?;

        if recipes.is_empty() {
            anyhow::bail!("No blueprints found");
        }

        let items: Vec<String> = recipes
            .iter()
            .map(|r| format!("{} - {}", r.name, r.display_description()))
            .collect();

        let selection = Select::new()
            .with_prompt("Select a blueprint")
            .items(&items)
            .default(0)
            .interact()?;

        Ok(recipes[selection].name.clone())
    }
}

/// `(option name, question)` for each option that declares a `prompt`, in name
/// order so the questions arrive in the same order on every run.
fn promptable_options(recipe: &Recipe) -> Vec<(String, String)> {
    let mut options: Vec<(String, String)> = recipe
        .options
        .iter()
        .filter_map(|(name, option)| Some((name.clone(), option.prompt.clone()?)))
        .collect();
    options.sort();
    options
}

/// A yes/no option is one whose default is a boolean word.
fn is_boolean_default(default: &str) -> bool {
    matches!(
        default.trim().to_ascii_lowercase().as_str(),
        "true" | "false" | "yes" | "no" | "on" | "off"
    )
}

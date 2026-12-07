//! Tool Registry and Definitions
//!
//! Defines all MCP tools available for LLM interaction with MechCrate.
//! Each tool includes comprehensive documentation for LLM understanding.

use serde_json::{json, Value};
use tracing::{debug, info};

use crate::error::{McpError, McpResult};
use crate::mcp::protocol::{Tool, ToolCallResult, ToolInputSchema};
use crate::mx::{MakeExecutor, MxExecutor};
use crate::project::ProjectDetector;
use crate::unyform::UnyformClient;
use mx_lib::corpus::{CorpusStore, SearchMode, TechHit, TechQuery};

const CORPUS_OFFLINE: &str = "Techniques corpus is offline: could not reach Neon or local Postgres.\n\
Configure ~/.mech-crate/config/rag.toml (database_url / fallback_database_url) or start a local pgvector:\n\
  docker run -d --name mx-rag -p 5432:5432 -e POSTGRES_DB=mx_rag -e POSTGRES_HOST_AUTH_METHOD=trust pgvector/pgvector:pg17\n\
Then run: mx rag ingest\n\
The server retries the connection on the next RAG call once 30s have passed, so a database that was briefly unreachable needs no restart.";

/// Render hits grouped by source doc, with metadata and scores.
fn format_hits(header: &str, hits: &[TechHit], mode: SearchMode) -> String {
    if hits.is_empty() {
        return format!("{header}\n\nNo relevant techniques found. Try different phrasing, or check `rag_health` and `mx rag ingest`.");
    }
    let mut out = format!("{header}\n");
    if matches!(mode, SearchMode::TrigramOnly) {
        out.push_str(
            "\n> Note: lexical-only search (embedding unavailable: missing key, exhausted provider credits, or provider error — `mx rag status` shows the key state); results may be weaker.\n",
        );
    }
    let mut by_doc: Vec<(&str, Vec<&TechHit>)> = Vec::new();
    for h in hits {
        match by_doc.iter_mut().find(|(p, _)| *p == h.path.as_str()) {
            Some((_, v)) => v.push(h),
            None => by_doc.push((h.path.as_str(), vec![h])),
        }
    }
    for (path, doc_hits) in by_doc {
        let first = doc_hits[0];
        out.push_str(&format!("\n## {} ({})\n", first.title, path));
        out.push_str(&format!(
            "category: {} | languages: {} | use cases: {}\n",
            first.category,
            first.languages.join(", "),
            first.use_cases.join("; ")
        ));
        if let Some(s) = &first.summary {
            out.push_str(&format!("> {}\n", s));
        }
        for h in doc_hits {
            out.push_str(&format!(
                "\n### {} (score {:.2})\n\n{}\n",
                h.heading_path, h.score, h.content
            ));
        }
        out.push_str("\n---\n");
    }
    out
}

/// Tool registry containing all available tools
pub struct ToolRegistry {
    tools: Vec<ToolDefinition>,
}

struct ToolDefinition {
    tool: Tool,
    handler: ToolHandler,
}

enum ToolHandler {
    // Global mx commands
    MxNew,
    MxRecipesList,
    MxRecipeInfo,
    MxRouterInstall,
    MxRouterUp,
    MxRouterDown,
    MxRouterStatus,
    MxRouterInspect,
    MxInfraSetup,
    MxInfraList,
    MxInfraLink,
    MxDoctor,
    MxHelp,

    // Project-level mx commands
    MxAddService,
    MxUpgrade,
    MxBuild,

    // Make commands (project-level)
    MakeDev,
    MakeUp,
    MakeDown,
    MakeLogs,
    MakeRestart,
    MakeShell,
    MakePs,
    MakeHelp,
    MakeKey,

    // Project analysis
    ProjectAnalyze,
    ProjectList,
    ProjectDetect,
    ServiceInfo,

    // RAG queries
    RagContext,
    RagSearch,
    RagSearchCategory,
    RagFindImplementation,
    RagGetGuidance,
    RagCompareApproaches,
    RagFindRelated,
    RagHealth,

    // Document compilation
    MxDocsCompile,
    MxDocsList,

    // Unyform integration
    UnyformLogin,
    UnyformLogout,
    UnyformWhoami,
    UnyformRecipesList,
    UnyformRecipesPull,
    UnyformRecipesApply,
    UnyformRecipesVersions,
    UnyformRecipesCache,
}

impl ToolRegistry {
    pub fn new() -> Self {
        let tools = Self::define_all_tools();
        Self { tools }
    }

    /// Define all tools with comprehensive descriptions
    fn define_all_tools() -> Vec<ToolDefinition> {
        vec![
            // ─────────────────────────────────────────────────────────────────
            // Global MX Commands
            // ─────────────────────────────────────────────────────────────────
            ToolDefinition {
                tool: Tool {
                    name: "mx_new".to_string(),
                    description: r#"Create a new MechCrate project.

This command scaffolds a complete project structure with:
- Docker configuration (compose files, Dockerfiles, system files)
- Make modules for common operations (dev, up, down, logs, sh, etc.)
- Scripts for project automation
- Optional infrastructure setup (Cloudflare, AWS, etc.)

The project follows MechCrate conventions:
- apps/ contains service source code
- docker/ contains all Docker-related files
- make/ contains Make modules
- scripts/ contains shell scripts

IMPORTANT: This command should be run in the parent directory where you want the project created.
After creation, cd into the project directory.

Example workflow:
1. Run mx_new to create project
2. cd into the project
3. Run mx_add_service to add services
4. Run make_dev to start development"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "name": {
                                "type": "string",
                                "description": "Project name (will be used as directory name)"
                            },
                            "with_infra": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Infrastructure providers to include: cloudflare, aws, digitalocean, hetzner"
                            },
                            "working_directory": {
                                "type": "string",
                                "description": "Directory where the project should be created (defaults to current directory)"
                            }
                        })),
                        required: Some(vec!["name".to_string()]),
                    },
                },
                handler: ToolHandler::MxNew,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_blueprints_list".to_string(),
                    description: r#"List all available MechCrate blueprints.

Blueprints are pre-packaged stack components that include:
- Application source code template
- Docker configuration (multi-stage Dockerfile)
- System files (supervisor, nginx/haproxy configs)
- Compose files (production and development)
- Environment templates
- Traefik routing labels

Available blueprints typically include:
- laravel: PHP Laravel with Nginx, PHP-FPM, queues
- laravel-rust: Laravel for Rust (Axum, Inertia + React) scaffolded by `laravel new --rust`
- nuxt: Nuxt app scaffolded by nuxi init (blueprint adds infra + health endpoint)
- astro: Astro static sites with Vue components
- rust-api: Rust Axum API with hexagonal architecture
- rust-leptos: Rust Leptos full-stack SSR
- rust-worker: Cloudflare Worker in Rust
- zola: Static site generator

Use mx_blueprint_info for detailed information about a specific blueprint."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxRecipesList,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_blueprint_info".to_string(),
                    description: r#"Get detailed information about a specific blueprint.

Returns:
- Blueprint description and features
- Available options (domain, port, etc.)
- Services created by the blueprint
- Usage examples"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "blueprint": {
                                "type": "string",
                                "description": "Blueprint name (e.g., laravel, nuxt, rust-api)"
                            }
                        })),
                        required: Some(vec!["blueprint".to_string()]),
                    },
                },
                handler: ToolHandler::MxRecipeInfo,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_router_install".to_string(),
                    description: r#"Install the global Traefik router for MechCrate.

The router enables:
- Running multiple projects simultaneously
- Hostname-based routing (e.g., myapp.localhost, api.localhost)
- No port conflicts between services
- Automatic service discovery via Docker labels

This should be run once per workstation. The router is installed to ~/.mech-crate/router.

After installation, run mx_router_up to start the router."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxRouterInstall,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_router_up".to_string(),
                    description: r#"Start or update the global Traefik router.

This starts Traefik on ports 80 and 443, plus a dynamically allocated dashboard port.

After starting, services can be accessed via hostnames like:
- http://myapp.localhost
- http://api.localhost

Use mx_router_inspect to see the dashboard URL and connected services."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxRouterUp,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_router_down".to_string(),
                    description: "Stop the global Traefik router.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxRouterDown,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_router_status".to_string(),
                    description: "Show the status of the global Traefik router containers.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxRouterStatus,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_router_inspect".to_string(),
                    description: r#"Show detailed router information including:
- State directory location
- Docker network name
- Dashboard URL and port
- Currently connected services

This is useful for debugging routing issues or finding the dashboard URL."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxRouterInspect,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_infra_setup".to_string(),
                    description: r#"Configure global infrastructure credentials for a provider.

Supported providers:
- cloudflare: Workers & Containers (account ID, API token)
- digitalocean: Droplets & App Platform (API token, Spaces keys)
- aws: Amazon Web Services (access keys, region)
- hetzner: Hetzner Cloud (API token, location)

Credentials are stored in ~/.mech-crate/config/infra/ and can be shared across projects using mx_infra_link."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "provider": {
                                "type": "string",
                                "description": "Infrastructure provider: cloudflare, digitalocean, aws, hetzner"
                            }
                        })),
                        required: None,
                    },
                },
                handler: ToolHandler::MxInfraSetup,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_infra_list".to_string(),
                    description: "List all configured infrastructure providers (global and project-level).".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxInfraList,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_infra_link".to_string(),
                    description: r#"Link a project to global infrastructure credentials.

This allows the project to use globally configured credentials instead of project-specific ones.
Must be run from within a MechCrate project."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "provider": {
                                "type": "string",
                                "description": "Infrastructure provider to link: cloudflare, digitalocean, aws, hetzner"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["provider".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MxInfraLink,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_doctor".to_string(),
                    description: r#"Check system health and dependencies.

Verifies:
- Docker installation and status
- Required commands (make, bash, etc.)
- MechCrate installation
- Project structure (if in a project)"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "project_path": {
                                "type": "string",
                                "description": "Optional: path to a project to check"
                            }
                        })),
                        required: None,
                    },
                },
                handler: ToolHandler::MxDoctor,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_help".to_string(),
                    description: "Show complete mx command help and usage information.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::MxHelp,
            },

            // ─────────────────────────────────────────────────────────────────
            // Project-Level MX Commands
            // ─────────────────────────────────────────────────────────────────

            ToolDefinition {
                tool: Tool {
                    name: "mx_add_service".to_string(),
                    description: r#"Add a new service to an existing MechCrate project.

This creates:
- Source code directory in apps/<name>/
- Docker compose files in docker/compose/
- Dockerfile in docker/dockerfiles/<name>/
- System files in docker/system/<name>/
- Environment config in docker/.config/

When using a blueprint (recommended), all configuration is pre-populated with best practices including:
- Multi-stage Dockerfile with dev/prod targets
- Supervisor configuration for process management
- Nginx or HAProxy for internal reverse proxy
- Traefik labels for routing

IMPORTANT: Must be run from within a MechCrate project."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "name": {
                                "type": "string",
                                "description": "Service name (used for directory names, compose service names, etc.)"
                            },
                            "blueprint": {
                                "type": "string",
                                "description": "Blueprint to use: laravel, laravel-rust, nuxt, rust-api, rust-leptos, astro, zola, etc."
                            },
                            "domain": {
                                "type": "string",
                                "description": "Custom domain for Traefik routing (defaults to <name>.localhost)"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["name".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MxAddService,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_upgrade".to_string(),
                    description: r#"Update a project with the latest MechCrate scaffolding.

This updates:
- Make modules
- Scripts
- Docker templates

Does NOT modify:
- Application source code
- Project-specific configuration
- Environment files

Use --diff to preview changes before applying."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            },
                            "diff": {
                                "type": "boolean",
                                "description": "Show diffs before updating"
                            },
                            "yes": {
                                "type": "boolean",
                                "description": "Auto-accept all updates"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MxUpgrade,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_build".to_string(),
                    description: r#"Build a Docker image for a service.

Build modes:
- Development (default): Full dev dependencies, debug tools
- Production (--prod): Optimized, minimal image

Options:
- tag: Custom image tag (e.g., v1.0.0)
- push: Push to registry after build"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Service to build"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            },
                            "prod": {
                                "type": "boolean",
                                "description": "Build production-optimized image"
                            },
                            "tag": {
                                "type": "string",
                                "description": "Custom image tag"
                            },
                            "push": {
                                "type": "boolean",
                                "description": "Push image after build"
                            }
                        })),
                        required: Some(vec!["service".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MxBuild,
            },

            // ─────────────────────────────────────────────────────────────────
            // Make Commands (Project-Level Operations)
            // ─────────────────────────────────────────────────────────────────

            ToolDefinition {
                tool: Tool {
                    name: "make_dev".to_string(),
                    description: r#"Start services in development mode.

This runs docker compose with development overrides:
- Source code mounted for hot-reload
- Debug ports exposed
- Development environment variables
- Relaxed health checks

Requires the global router to be running (mx_router_up).
Access services via hostname (e.g., http://myapp.localhost)."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Specific service to start (omit for all services)"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeDev,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_up".to_string(),
                    description: r#"Start services in production mode.

Uses production compose configuration:
- Optimized container settings
- No source code mounting
- Production environment variables
- Full health checks enabled"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Specific service to start (omit for all)"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeUp,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_down".to_string(),
                    description: "Stop running services.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Specific service to stop (omit for all)"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeDown,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_logs".to_string(),
                    description: r#"View service logs.

Returns recent log output from running containers.
Useful for debugging issues or monitoring service behavior."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Specific service (omit for all)"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeLogs,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_restart".to_string(),
                    description: "Restart a specific service.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Service to restart"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["service".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeRestart,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_shell".to_string(),
                    description: r#"Get shell access information for a service.

NOTE: Interactive shell sessions cannot be executed via MCP.
This tool provides the command to run manually."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Service to shell into"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["service".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeShell,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_ps".to_string(),
                    description: "List running services in the project.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakePs,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_help".to_string(),
                    description: "Show available make targets for a project.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeHelp,
            },

            ToolDefinition {
                tool: Tool {
                    name: "make_key".to_string(),
                    description: r#"Generate a cryptographically secure secret key.

Formats:
- hex: Hexadecimal string (default)
- base64: Base64 encoded
- uuid: UUID v4

Useful for generating API keys, JWT secrets, encryption keys, etc."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            },
                            "bytes": {
                                "type": "integer",
                                "description": "Number of bytes (default: 32)"
                            },
                            "format": {
                                "type": "string",
                                "description": "Output format: hex, base64, uuid"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::MakeKey,
            },

            // ─────────────────────────────────────────────────────────────────
            // Project Analysis
            // ─────────────────────────────────────────────────────────────────

            ToolDefinition {
                tool: Tool {
                    name: "project_analyze".to_string(),
                    description: r#"Analyze a MechCrate project structure.

Returns detailed information about:
- Project name and root directory
- All services and their configuration
- Infrastructure providers configured
- Available compose files
- Make targets available"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["project_path".to_string()]),
                    },
                },
                handler: ToolHandler::ProjectAnalyze,
            },

            ToolDefinition {
                tool: Tool {
                    name: "project_list".to_string(),
                    description: "Find all MechCrate projects in a directory.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "search_path": {
                                "type": "string",
                                "description": "Directory to search for projects"
                            }
                        })),
                        required: Some(vec!["search_path".to_string()]),
                    },
                },
                handler: ToolHandler::ProjectList,
            },

            ToolDefinition {
                tool: Tool {
                    name: "project_detect".to_string(),
                    description: r#"Detect if a path is within a MechCrate project.

Walks up the directory tree to find the project root.
Returns the root path if found, or indicates no project was found."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "path": {
                                "type": "string",
                                "description": "Path to check"
                            }
                        })),
                        required: Some(vec!["path".to_string()]),
                    },
                },
                handler: ToolHandler::ProjectDetect,
            },

            ToolDefinition {
                tool: Tool {
                    name: "service_info".to_string(),
                    description: r#"Get detailed information about a specific service.

Returns:
- Whether Dockerfile exists
- Compose file presence
- App directory location
- Configuration status"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "service": {
                                "type": "string",
                                "description": "Service name"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the MechCrate project"
                            }
                        })),
                        required: Some(vec!["service".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::ServiceInfo,
            },

            // ─────────────────────────────────────────────────────────────────
            // RAG Techniques Corpus Queries
            // ─────────────────────────────────────────────────────────────────

            ToolDefinition {
                tool: Tool {
                    name: "rag_context".to_string(),
                    description: r#"Get development techniques relevant to what you are working on RIGHT NOW.

This is the primary entry point to the techniques corpus (theory, patterns,
architecture, concurrency, API design, databases, Docker, FSM/FRP, and more,
drawn from mech-crate docs/development). Describe the task in 1-2 sentences
and get back the most relevant technique chunks, grouped by source document.

The `repos` category holds profiles of our own repositories — ask things like
working_on: "understanding what the hq repo does and how it is built".

Examples:
- working_on: "designing a retry/backoff strategy for an async Rust job queue", language: "rust"
- working_on: "structuring a Laravel service layer so business logic stays testable", language: "php"
- working_on: "choosing between embedding and referencing for MongoDB order documents""#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "working_on": {
                                "type": "string",
                                "description": "1-2 sentence description of the current task/problem"
                            },
                            "language": {
                                "type": "string",
                                "description": "Optional language filter (e.g. rust, typescript, php, python)"
                            },
                            "category": {
                                "type": "string",
                                "description": "Optional category filter (e.g. theory, patterns, architecture, concurrency, api-design, database, docker, shell, blockchain, ml, security, process, frontend, infra, repos)"
                            },
                            "limit": {
                                "type": "integer",
                                "description": "Maximum chunks to return (default: 5)"
                            }
                        })),
                        required: Some(vec!["working_on".to_string()]),
                    },
                },
                handler: ToolHandler::RagContext,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_search".to_string(),
                    description: "Semantic + lexical hybrid search over the development-techniques corpus (theory, patterns, architecture, concurrency, API design, databases, Docker, and more). Prefer rag_context when you can describe your current task.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "query": {
                                "type": "string",
                                "description": "Search query (natural language)"
                            },
                            "limit": {
                                "type": "integer",
                                "description": "Maximum number of results (default: 5)"
                            }
                        })),
                        required: Some(vec!["query".to_string()]),
                    },
                },
                handler: ToolHandler::RagSearch,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_search_category".to_string(),
                    description: "Search the techniques corpus within one category. Categories: theory, patterns, architecture, concurrency, api-design, database, frontend, docker, infra, shell, blockchain, ml, security, process, repos (profiles of our own repositories), other.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "query": {
                                "type": "string",
                                "description": "Search query"
                            },
                            "category": {
                                "type": "string",
                                "description": "Category to search: theory, patterns, architecture, concurrency, api-design, database, frontend, docker, infra, shell, blockchain, ml, security, process, repos, other."
                            },
                            "limit": {
                                "type": "integer",
                                "description": "Maximum results (default: 5)"
                            }
                        })),
                        required: Some(vec!["query".to_string(), "category".to_string()]),
                    },
                },
                handler: ToolHandler::RagSearchCategory,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_find_implementation".to_string(),
                    description: "Find code-bearing technique content for a pattern in a given language (filters on the corpus languages metadata; e.g. 'lens/prism optics' + language 'typescript').".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "pattern": {
                                "type": "string",
                                "description": "The pattern or feature to find implementations for (e.g., 'multi-stage Dockerfile', 'supervisor config')"
                            },
                            "language": {
                                "type": "string",
                                "description": "Optional language filter: dockerfile, yaml, bash, rust, php, etc."
                            }
                        })),
                        required: Some(vec!["pattern".to_string()]),
                    },
                },
                handler: ToolHandler::RagFindImplementation,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_get_guidance".to_string(),
                    description: "Get architecture/design guidance from the techniques corpus for a specific problem, optionally with constraints (e.g. 'must be lock-free', 'PHP 8').".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "problem": {
                                "type": "string",
                                "description": "The design problem or decision to get guidance on"
                            },
                            "constraints": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional constraints to consider (e.g., 'must use Rust', 'needs hot-reload')"
                            }
                        })),
                        required: Some(vec!["problem".to_string()]),
                    },
                },
                handler: ToolHandler::RagGetGuidance,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_compare_approaches".to_string(),
                    description: "Compare two or more approaches/technologies using the techniques corpus (e.g. ['mutex', 'atomics'] or ['embedding documents', 'referencing documents']).".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "approaches": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "List of approaches/technologies to compare (e.g., ['laravel', 'nuxt'] or ['cloudflare', 'hetzner'])"
                            },
                            "criteria": {
                                "type": "array",
                                "items": { "type": "string" },
                                "description": "Optional criteria to focus comparison on (e.g., ['performance', 'ease of use'])"
                            }
                        })),
                        required: Some(vec!["approaches".to_string()]),
                    },
                },
                handler: ToolHandler::RagCompareApproaches,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_find_related".to_string(),
                    description: "Find techniques related to a topic or document, excluding the topic's own doc — useful to expand context around a chosen approach.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "topic": {
                                "type": "string",
                                "description": "Topic or document name to find related documentation for"
                            },
                            "max_results": {
                                "type": "integer",
                                "description": "Maximum number of related documents (default: 5)"
                            }
                        })),
                        required: Some(vec!["topic".to_string()]),
                    },
                },
                handler: ToolHandler::RagFindRelated,
            },

            ToolDefinition {
                tool: Tool {
                    name: "rag_health".to_string(),
                    description: "Check techniques corpus availability: backend (neon/local/offline), doc/chunk counts, embedding model, last ingest time.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::RagHealth,
            },

            // ─────────────────────────────────────────────────────────────────
            // Document Compilation
            // ─────────────────────────────────────────────────────────────────

            ToolDefinition {
                tool: Tool {
                    name: "mx_docs_compile".to_string(),
                    description: r#"Compile Markdown documents to professional PDF and HTML.

Converts markdown files to beautifully formatted PDF and HTML documents with:
- Mermaid diagram rendering (auto-converted to PNG images)
- Syntax-highlighted code blocks
- Table of contents generation
- Cover page with optional logo and company name
- YAML frontmatter support for metadata (title, subtitle, author, date, abstract)

Modes of operation:
1. Single file: Provide 'input' pointing to a .md file
2. Directory: Provide 'input' pointing to a folder (compiles all .md files)
3. Config-based (specific doc): Provide 'config' path and 'doc' name
4. Config-based (all docs): Provide 'config' path and set 'all' to true

The config mode uses a docs.json file that defines document collections:
```json
{
  "name": "My Docs",
  "logo": "path/to/logo.png",
  "companyName": "My Company",
  "outputDir": "artifacts/docs",
  "defaults": { "author": "Team", "theme": "light" },
  "documents": {
    "readme": { "file": "README.md", "title": "Overview" },
    "guide": { "file": "guide.md", "title": "User Guide" }
  }
}
```

Output: Creates a directory with PDF, HTML, processed Markdown, and diagram images.

Requirements: Node.js 18+ (dependencies auto-installed on first run)."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "input": {
                                "type": "string",
                                "description": "Path to a markdown file (.md) or directory containing markdown files"
                            },
                            "output": {
                                "type": "string",
                                "description": "Output directory for generated files (PDF, HTML, Markdown, diagrams)"
                            },
                            "title": {
                                "type": "string",
                                "description": "Document title (overrides frontmatter)"
                            },
                            "subtitle": {
                                "type": "string",
                                "description": "Document subtitle (overrides frontmatter)"
                            },
                            "author": {
                                "type": "string",
                                "description": "Document author (overrides frontmatter)"
                            },
                            "theme": {
                                "type": "string",
                                "description": "Mermaid diagram theme: dark, light, forest, neutral (default: light)",
                                "enum": ["dark", "light", "forest", "neutral"]
                            },
                            "logo": {
                                "type": "string",
                                "description": "Path to logo image for cover page (PNG, JPG, or SVG)"
                            },
                            "company_name": {
                                "type": "string",
                                "description": "Company name to display on the cover page"
                            },
                            "no_logo": {
                                "type": "boolean",
                                "description": "Set to true to disable the logo on the cover page"
                            },
                            "config": {
                                "type": "string",
                                "description": "Path to docs.json config file or directory containing it"
                            },
                            "doc": {
                                "type": "string",
                                "description": "Compile a specific document by key name from docs.json config"
                            },
                            "all": {
                                "type": "boolean",
                                "description": "Set to true to compile all documents defined in docs.json config"
                            },
                            "format": {
                                "type": "string",
                                "description": "Output format: pdf (default, generates all formats), html (HTML only, no PDF), markdown (processed markdown only)",
                                "enum": ["pdf", "html", "markdown"]
                            },
                            "no_toc": {
                                "type": "boolean",
                                "description": "Disable table of contents generation"
                            }
                        })),
                        required: None,
                    },
                },
                handler: ToolHandler::MxDocsCompile,
            },

            ToolDefinition {
                tool: Tool {
                    name: "mx_docs_list".to_string(),
                    description: r#"List available documents from a docs.json configuration.

Shows all documents defined in a docs.json config file, including their key names,
titles, descriptions, and whether the source files exist.

Use this to discover what documents are available before compiling with mx_docs_compile."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "config": {
                                "type": "string",
                                "description": "Path to docs.json config file or directory containing it. If not specified, searches common locations (docs/docs.json, ./docs.json)"
                            }
                        })),
                        required: None,
                    },
                },
                handler: ToolHandler::MxDocsList,
            },

            // ─────────────────────────────────────────────────────────────────
            // Unyform Integration
            // ─────────────────────────────────────────────────────────────────

            ToolDefinition {
                tool: Tool {
                    name: "unyform_login".to_string(),
                    description: r#"Authenticate with Unyform.ai for organizational blueprints.

Login methods:
- API key (for CI/automation): Provide api_key parameter
- Browser OAuth: Provide browser=true to get OAuth URL (user must complete flow manually)

After login, credentials are stored in ~/.mech-crate/config/unyform/"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "api_key": {
                                "type": "string",
                                "description": "API key for authentication (for CI/automation)"
                            },
                            "url": {
                                "type": "string",
                                "description": "Custom Unyform instance URL (defaults to https://api.unyform.ai)"
                            }
                        })),
                        required: None,
                    },
                },
                handler: ToolHandler::UnyformLogin,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_logout".to_string(),
                    description: "Clear Unyform credentials and session.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::UnyformLogout,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_whoami".to_string(),
                    description: r#"Show current Unyform authentication status.

Returns:
- User email and name
- Organizations the user belongs to
- Current API URL"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::UnyformWhoami,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_blueprints_list".to_string(),
                    description: r#"List organizational blueprints from Unyform.

Requires authentication. Returns blueprints from the user's default organization."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: None,
                        required: None,
                    },
                },
                handler: ToolHandler::UnyformRecipesList,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_blueprints_pull".to_string(),
                    description: r#"Pull an organizational blueprint from Unyform to local cache.

Downloads the blueprint JSON to ~/.mech-crate/recipes/<org>/<name>/<version>/
Use unyform_blueprints_apply to apply the cached blueprint to a project."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "name": {
                                "type": "string",
                                "description": "Blueprint name"
                            },
                            "version": {
                                "type": "string",
                                "description": "Specific version to pull (defaults to latest)"
                            }
                        })),
                        required: Some(vec!["name".to_string()]),
                    },
                },
                handler: ToolHandler::UnyformRecipesPull,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_blueprints_apply".to_string(),
                    description: r#"Apply an organizational blueprint to the current project.

This will:
1. Pull the blueprint if not cached
2. Create coding rules in .cursor/rules/
3. Compare dependencies and warn of drift
4. Suggest infrastructure configurations

Use --fix flag to auto-update dependencies."#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "name": {
                                "type": "string",
                                "description": "Blueprint name"
                            },
                            "version": {
                                "type": "string",
                                "description": "Specific version to apply (defaults to latest)"
                            },
                            "project_path": {
                                "type": "string",
                                "description": "Path to the project to apply blueprint to"
                            },
                            "fix": {
                                "type": "boolean",
                                "description": "Auto-fix dependency drift"
                            }
                        })),
                        required: Some(vec!["name".to_string(), "project_path".to_string()]),
                    },
                },
                handler: ToolHandler::UnyformRecipesApply,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_blueprints_versions".to_string(),
                    description: "List available versions for an organizational blueprint.".to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "name": {
                                "type": "string",
                                "description": "Blueprint name"
                            }
                        })),
                        required: Some(vec!["name".to_string()]),
                    },
                },
                handler: ToolHandler::UnyformRecipesVersions,
            },

            ToolDefinition {
                tool: Tool {
                    name: "unyform_blueprints_cache".to_string(),
                    description: r#"Manage locally cached organizational blueprints.

Actions:
- list (default): Show all cached blueprints
- clear: Remove all cached blueprints"#.to_string(),
                    input_schema: ToolInputSchema {
                        schema_type: "object".to_string(),
                        properties: Some(json!({
                            "action": {
                                "type": "string",
                                "description": "Action to perform: list, clear (default: list)"
                            }
                        })),
                        required: None,
                    },
                },
                handler: ToolHandler::UnyformRecipesCache,
            },
        ]
    }

    /// List all tools
    pub fn list_all(&self) -> Vec<Tool> {
        self.tools.iter().map(|t| t.tool.clone()).collect()
    }

    /// Execute a tool
    pub async fn execute(
        &self,
        name: &str,
        args: Value,
        mx: &MxExecutor,
        project_detector: &ProjectDetector,
        corpus: Option<&CorpusStore>,
    ) -> McpResult<ToolCallResult> {
        let name = current_tool_name(name);
        let tool_def = self
            .tools
            .iter()
            .find(|t| t.tool.name == name)
            .ok_or_else(|| McpError::ToolNotFound(name.to_string()))?;

        info!("Executing tool: {}", name);
        debug!("Arguments: {}", args);

        match &tool_def.handler {
            ToolHandler::MxNew => {
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'name' is required".to_string()))?;
                let _working_dir = args.get("working_directory").and_then(|v| v.as_str());
                let with_infra: Option<Vec<&str>> = args
                    .get("with_infra")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect());

                let output = mx
                    .new_project(
                        name,
                        None,
                        with_infra.as_deref(),
                        true, // no_prompt for MCP
                    )
                    .await?;

                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRecipesList => {
                let output = mx.list_recipes().await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRecipeInfo => {
                let recipe = blueprint_arg(&args).ok_or_else(|| {
                    McpError::InvalidArguments("'blueprint' is required".to_string())
                })?;
                let output = mx.recipe_info(recipe).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRouterInstall => {
                let output = mx.router("install").await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRouterUp => {
                let output = mx.router("up").await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRouterDown => {
                let output = mx.router("down").await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRouterStatus => {
                let output = mx.router("status").await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxRouterInspect => {
                let output = mx.router("inspect").await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxInfraSetup => {
                let provider = args.get("provider").and_then(|v| v.as_str());
                let output = mx.infra("setup", provider).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxInfraList => {
                let output = mx.infra("list", None).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxInfraLink => {
                let provider = args
                    .get("provider")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'provider' is required".to_string())
                    })?;
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let output = mx
                    .execute(&["infra", "link", provider], Some(project_path.as_ref()))
                    .await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxDoctor => {
                let project_path = args.get("project_path").and_then(|v| v.as_str());
                let output = mx.doctor(project_path.map(|s| s.as_ref())).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxHelp => {
                let output = mx.help().await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxAddService => {
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'name' is required".to_string()))?;
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let recipe = blueprint_arg(&args);
                let domain = args.get("domain").and_then(|v| v.as_str());

                let output = mx
                    .add_service(name, recipe, domain, project_path.as_ref())
                    .await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxUpgrade => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let diff = args.get("diff").and_then(|v| v.as_bool()).unwrap_or(false);
                let yes = args.get("yes").and_then(|v| v.as_bool()).unwrap_or(true);

                let output = mx.upgrade(project_path.as_ref(), diff, yes).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxBuild => {
                let service = args
                    .get("service")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'service' is required".to_string())
                    })?;
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let prod = args.get("prod").and_then(|v| v.as_bool()).unwrap_or(false);
                let tag = args.get("tag").and_then(|v| v.as_str());
                let push = args.get("push").and_then(|v| v.as_bool()).unwrap_or(false);

                let output = mx
                    .build(service, prod, tag, push, project_path.as_ref())
                    .await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeDev => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let service = args.get("service").and_then(|v| v.as_str());

                let output = MakeExecutor::dev(service, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeUp => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let service = args.get("service").and_then(|v| v.as_str());

                let output = MakeExecutor::up(service, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeDown => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let service = args.get("service").and_then(|v| v.as_str());

                let output = MakeExecutor::down(service, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeLogs => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let service = args.get("service").and_then(|v| v.as_str());

                let output = MakeExecutor::logs(service, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeRestart => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let service = args
                    .get("service")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'service' is required".to_string())
                    })?;

                let output = MakeExecutor::restart(service, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeShell => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let service = args
                    .get("service")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'service' is required".to_string())
                    })?;

                let output = MakeExecutor::shell(service, None, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakePs => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;

                let output = MakeExecutor::ps(project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeHelp => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;

                let output = MakeExecutor::help(project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MakeKey => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let bytes = args.get("bytes").and_then(|v| v.as_u64()).unwrap_or(32) as u32;
                let format = args.get("format").and_then(|v| v.as_str()).unwrap_or("hex");

                let output = MakeExecutor::make_key(bytes, format, project_path.as_ref()).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::ProjectAnalyze => {
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;

                let project = project_detector.analyze(project_path.as_ref()).await?;
                let result = format!(
                    "Project: {}\nRoot: {:?}\n\nServices ({}):\n{}\n\nInfrastructure: {}\nProviders: {}\n\nCompose Files:\n{}\n\nMake Targets:\n{}",
                    project.name,
                    project.root,
                    project.services.len(),
                    project.services.iter().map(|s| format!(
                        "  - {} (dockerfile: {}, compose: {}, dev: {})",
                        s.name, s.has_dockerfile, s.has_compose, s.has_dev_compose
                    )).collect::<Vec<_>>().join("\n"),
                    if project.has_infra { "yes" } else { "no" },
                    project.infra_providers.join(", "),
                    project.compose_files.iter().map(|f| format!("  - {}", f)).collect::<Vec<_>>().join("\n"),
                    project.make_targets.iter().map(|t| format!("  - {}", t)).collect::<Vec<_>>().join("\n"),
                );
                Ok(ToolCallResult::text(result))
            }

            ToolHandler::ProjectList => {
                let search_path = args
                    .get("search_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'search_path' is required".to_string())
                    })?;

                let projects = project_detector
                    .find_all_projects(search_path.as_ref())
                    .await?;
                let result = if projects.is_empty() {
                    "No MechCrate projects found.".to_string()
                } else {
                    format!(
                        "Found {} project(s):\n{}",
                        projects.len(),
                        projects
                            .iter()
                            .map(|p| format!("  - {:?}", p))
                            .collect::<Vec<_>>()
                            .join("\n")
                    )
                };
                Ok(ToolCallResult::text(result))
            }

            ToolHandler::ProjectDetect => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'path' is required".to_string()))?;

                match ProjectDetector::find_project_root(path.as_ref()) {
                    Some(root) => Ok(ToolCallResult::text(format!("Project root: {:?}", root))),
                    None => Ok(ToolCallResult::text(
                        "No MechCrate project found at or above this path.".to_string(),
                    )),
                }
            }

            ToolHandler::ServiceInfo => {
                let service = args
                    .get("service")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'service' is required".to_string())
                    })?;
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;

                let svc = project_detector
                    .get_service(project_path.as_ref(), service)
                    .await?;
                let result = format!(
                    "Service: {}\nDockerfile: {}\nCompose: {}\nDev Compose: {}\nApp Directory: {:?}",
                    svc.name,
                    svc.has_dockerfile,
                    svc.has_compose,
                    svc.has_dev_compose,
                    svc.app_dir
                );
                Ok(ToolCallResult::text(result))
            }

            ToolHandler::RagContext => {
                // Required arguments are validated BEFORE the corpus
                // availability check: a malformed call is a client bug and must
                // surface as InvalidArguments whether or not the corpus is
                // reachable. Reporting "offline" for a call that was never valid
                // hides the real fault (fail fast at the boundary).
                let working_on =
                    args.get("working_on")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| {
                            McpError::InvalidArguments("'working_on' is required".to_string())
                        })?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let language = args.get("language").and_then(|v| v.as_str());
                let category = args.get("category").and_then(|v| v.as_str());
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as i64;
                match corpus
                    .search(&TechQuery {
                        text: working_on,
                        category,
                        language,
                        limit,
                        tool: "rag_context",
                    })
                    .await
                {
                    Ok((hits, mode)) => Ok(ToolCallResult::text(format_hits(
                        &format!("# Techniques for: {}", working_on),
                        &hits,
                        mode,
                    ))),
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus search failed: {e}"))),
                }
            }

            ToolHandler::RagSearch => {
                // Validate before the offline short-circuit (see RagContext).
                let query = args
                    .get("query")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'query' is required".to_string()))?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as i64;
                match corpus
                    .search(&TechQuery {
                        text: query,
                        category: None,
                        language: None,
                        limit,
                        tool: "rag_search",
                    })
                    .await
                {
                    Ok((hits, mode)) => Ok(ToolCallResult::text(format_hits(
                        &format!("# Results for: {}", query),
                        &hits,
                        mode,
                    ))),
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus search failed: {e}"))),
                }
            }

            ToolHandler::RagSearchCategory => {
                // Validate before the offline short-circuit (see RagContext).
                let query = args
                    .get("query")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'query' is required".to_string()))?;
                let category = args
                    .get("category")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'category' is required".to_string())
                    })?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(5) as i64;
                match corpus
                    .search(&TechQuery {
                        text: query,
                        category: Some(category),
                        language: None,
                        limit,
                        tool: "rag_search_category",
                    })
                    .await
                {
                    Ok((hits, mode)) => Ok(ToolCallResult::text(format_hits(
                        &format!("# [{}] results for: {}", category, query),
                        &hits,
                        mode,
                    ))),
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus search failed: {e}"))),
                }
            }

            ToolHandler::RagFindImplementation => {
                // Validate before the offline short-circuit (see RagContext).
                let pattern = args
                    .get("pattern")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'pattern' is required".to_string())
                    })?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let language = args.get("language").and_then(|v| v.as_str());
                let query = format!("code implementation example {}", pattern);
                match corpus
                    .search(&TechQuery {
                        text: &query,
                        category: None,
                        language,
                        limit: 8,
                        tool: "rag_find_implementation",
                    })
                    .await
                {
                    Ok((hits, mode)) => {
                        let code_hits: Vec<TechHit> = hits
                            .iter()
                            .filter(|h| h.content.contains("```"))
                            .cloned()
                            .collect();
                        let chosen = if code_hits.is_empty() {
                            hits
                        } else {
                            code_hits
                        };
                        let chosen: Vec<TechHit> = chosen.into_iter().take(5).collect();
                        Ok(ToolCallResult::text(format_hits(
                            &format!("# Implementations: {}", pattern),
                            &chosen,
                            mode,
                        )))
                    }
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus search failed: {e}"))),
                }
            }

            ToolHandler::RagGetGuidance => {
                // Validate before the offline short-circuit (see RagContext).
                let problem = args
                    .get("problem")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'problem' is required".to_string())
                    })?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let constraints: Vec<String> = args
                    .get("constraints")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let query = if constraints.is_empty() {
                    format!("architecture design pattern best practice {}", problem)
                } else {
                    format!(
                        "architecture design pattern {} constraints: {}",
                        problem,
                        constraints.join(", ")
                    )
                };
                let mut header = format!("# Guidance for: {}", problem);
                if !constraints.is_empty() {
                    header.push_str(&format!("\n**Constraints:** {}", constraints.join(", ")));
                }
                match corpus
                    .search(&TechQuery {
                        text: &query,
                        category: None,
                        language: None,
                        limit: 7,
                        tool: "rag_get_guidance",
                    })
                    .await
                {
                    Ok((hits, mode)) => Ok(ToolCallResult::text(format_hits(&header, &hits, mode))),
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus search failed: {e}"))),
                }
            }

            ToolHandler::RagCompareApproaches => {
                // Validate before the offline short-circuit (see RagContext).
                let approaches: Vec<String> = args
                    .get("approaches")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'approaches' is required".to_string())
                    })?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let criteria: Vec<String> = args
                    .get("criteria")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut result = format!("# Comparison: {}\n", approaches.join(" vs "));
                if !criteria.is_empty() {
                    result.push_str(&format!("**Focus:** {}\n", criteria.join(", ")));
                }
                for approach in &approaches {
                    let query = if criteria.is_empty() {
                        format!("{} technique tradeoffs usage", approach)
                    } else {
                        format!("{} {}", approach, criteria.join(" "))
                    };
                    match corpus
                        .search(&TechQuery {
                            text: &query,
                            category: None,
                            language: None,
                            limit: 3,
                            tool: "rag_compare_approaches",
                        })
                        .await
                    {
                        Ok((hits, mode)) => {
                            result.push_str(&format_hits(
                                &format!("\n## {}", approach),
                                &hits,
                                mode,
                            ));
                        }
                        Err(e) => {
                            result.push_str(&format!("\n## {}\n\nSearch error: {e}\n", approach))
                        }
                    }
                }
                Ok(ToolCallResult::text(result))
            }

            ToolHandler::RagFindRelated => {
                // Validate before the offline short-circuit (see RagContext).
                let topic = args
                    .get("topic")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'topic' is required".to_string()))?;
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                let max_results = args
                    .get("max_results")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(5) as usize;
                let query = topic.replace(".md", "").replace(['-', '_'], " ");
                match corpus
                    .search(&TechQuery {
                        text: &query,
                        category: None,
                        language: None,
                        limit: (max_results + 5) as i64,
                        tool: "rag_find_related",
                    })
                    .await
                {
                    Ok((hits, mode)) => {
                        let filtered: Vec<TechHit> = hits
                            .into_iter()
                            .filter(|h| !h.path.contains(topic) && !h.title.contains(topic))
                            .take(max_results)
                            .collect();
                        Ok(ToolCallResult::text(format_hits(
                            &format!("# Related to: {}", topic),
                            &filtered,
                            mode,
                        )))
                    }
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus search failed: {e}"))),
                }
            }

            ToolHandler::RagHealth => {
                let Some(corpus) = corpus else {
                    return Ok(ToolCallResult::text(CORPUS_OFFLINE.to_string()));
                };
                match corpus.status().await {
                    Ok(st) => Ok(ToolCallResult::text(
                        serde_json::to_string_pretty(&st).unwrap_or_default(),
                    )),
                    Err(e) => Ok(ToolCallResult::text(format!("Corpus status failed: {e}"))),
                }
            }

            // ─────────────────────────────────────────────────────────────────
            // Document Compilation Handlers
            // ─────────────────────────────────────────────────────────────────
            ToolHandler::MxDocsCompile => {
                let mut cmd_args: Vec<String> = vec!["docs".to_string()];

                // Determine mode: input file/dir, --doc, or --all
                if let Some(doc) = args.get("doc").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--doc={}", doc));
                } else if args.get("all").and_then(|v| v.as_bool()).unwrap_or(false) {
                    cmd_args.push("--all".to_string());
                } else if let Some(input) = args.get("input").and_then(|v| v.as_str()) {
                    cmd_args.push(input.to_string());
                } else {
                    return Err(McpError::InvalidArguments(
                        "One of 'input', 'doc', or 'all' is required. Provide a markdown file/directory path, a doc name from config, or set all=true.".to_string()
                    ));
                }

                // Config path
                if let Some(config) = args.get("config").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--config={}", config));
                }

                // Output directory
                if let Some(output) = args.get("output").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--output={}", output));
                }

                // Metadata overrides
                if let Some(title) = args.get("title").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--title={}", title));
                }
                if let Some(subtitle) = args.get("subtitle").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--subtitle={}", subtitle));
                }
                if let Some(author) = args.get("author").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--author={}", author));
                }
                if let Some(theme) = args.get("theme").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--theme={}", theme));
                }

                // Branding
                if let Some(logo) = args.get("logo").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--logo={}", logo));
                }
                if let Some(company_name) = args.get("company_name").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--company-name={}", company_name));
                }
                if args
                    .get("no_logo")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    cmd_args.push("--no-logo".to_string());
                }

                // Format
                match args.get("format").and_then(|v| v.as_str()) {
                    Some("html") => cmd_args.push("--html-only".to_string()),
                    Some("markdown") => cmd_args.push("--markdown-only".to_string()),
                    _ => {} // pdf is default (generates all)
                }

                // Table of contents
                if args
                    .get("no_toc")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    cmd_args.push("--no-toc".to_string());
                }

                let arg_refs: Vec<&str> = cmd_args.iter().map(|s| s.as_str()).collect();
                let output = mx.execute(&arg_refs, None).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            ToolHandler::MxDocsList => {
                let mut cmd_args: Vec<String> = vec!["docs".to_string(), "--list".to_string()];

                if let Some(config) = args.get("config").and_then(|v| v.as_str()) {
                    cmd_args.push(format!("--config={}", config));
                }

                let arg_refs: Vec<&str> = cmd_args.iter().map(|s| s.as_str()).collect();
                let output = mx.execute(&arg_refs, None).await?;
                Ok(ToolCallResult::text(output.format()))
            }

            // ─────────────────────────────────────────────────────────────────
            // Unyform Integration Handlers
            // ─────────────────────────────────────────────────────────────────
            ToolHandler::UnyformLogin => {
                let unyform = UnyformClient::new();
                let api_key = args.get("api_key").and_then(|v| v.as_str());
                let url = args.get("url").and_then(|v| v.as_str());

                match api_key {
                    Some(key) => match unyform.login_with_api_key(key, url).await {
                        Ok(resp) => {
                            let org_name = resp
                                .user
                                .organizations
                                .first()
                                .map(|o| o.name.as_str())
                                .unwrap_or("N/A");
                            Ok(ToolCallResult::text(format!(
                                "Logged in as {} ({})\nOrganization: {}",
                                resp.user.name, resp.user.email, org_name
                            )))
                        }
                        Err(e) => Ok(ToolCallResult::text(format!("Login failed: {}", e))),
                    },
                    None => Ok(ToolCallResult::text(
                        "API key required. Use: unyform_login with api_key parameter\n\n\
                             For browser OAuth, run `mx login --browser` from terminal.",
                    )),
                }
            }

            ToolHandler::UnyformLogout => {
                let unyform = UnyformClient::new();
                match unyform.logout().await {
                    Ok(_) => Ok(ToolCallResult::text("Logged out successfully")),
                    Err(e) => Ok(ToolCallResult::text(format!("Logout failed: {}", e))),
                }
            }

            ToolHandler::UnyformWhoami => {
                let unyform = UnyformClient::new();
                if !unyform.is_logged_in() {
                    return Ok(ToolCallResult::text(
                        "Not logged in. Use unyform_login to authenticate.",
                    ));
                }

                match unyform.whoami().await {
                    Ok(user) => {
                        let orgs = user
                            .organizations
                            .iter()
                            .map(|o| format!("  {} ({})", o.slug, o.role))
                            .collect::<Vec<_>>()
                            .join("\n");
                        Ok(ToolCallResult::text(format!(
                            "Unyform Account\n\
                             ────────────────────────────────────\n\
                             Email: {}\n\
                             Name: {}\n\n\
                             Organizations:\n{}",
                            user.email, user.name, orgs
                        )))
                    }
                    Err(e) => Ok(ToolCallResult::text(format!(
                        "Failed to get user info: {}",
                        e
                    ))),
                }
            }

            ToolHandler::UnyformRecipesList => {
                let unyform = UnyformClient::new();
                if !unyform.is_logged_in() {
                    return Ok(ToolCallResult::text(
                        "Not logged in. Use unyform_login to authenticate.",
                    ));
                }

                match unyform.list_recipes().await {
                    Ok(resp) => {
                        if resp.recipes.is_empty() {
                            Ok(ToolCallResult::text(
                                "No blueprints found.\n\n\
                                 Blueprints are generated from your connected repositories.\n\
                                 Connect a repo and run analysis from the Unyform dashboard.",
                            ))
                        } else {
                            let recipes = resp
                                .recipes
                                .iter()
                                .map(|r| {
                                    format!(
                                        "  {} @ v{} - {}",
                                        r.name,
                                        r.version,
                                        r.description.as_deref().unwrap_or("No description")
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join("\n");
                            Ok(ToolCallResult::text(format!(
                                "Organization Blueprints\n\
                                 ────────────────────────────────────\n{}",
                                recipes
                            )))
                        }
                    }
                    Err(e) => Ok(ToolCallResult::text(format!(
                        "Failed to list blueprints: {}",
                        e
                    ))),
                }
            }

            ToolHandler::UnyformRecipesPull => {
                let unyform = UnyformClient::new();
                if !unyform.is_logged_in() {
                    return Ok(ToolCallResult::text(
                        "Not logged in. Use unyform_login to authenticate.",
                    ));
                }

                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'name' is required".to_string()))?;
                let version = args.get("version").and_then(|v| v.as_str());

                match unyform.get_recipe(name, version).await {
                    Ok(recipe) => {
                        let org = unyform
                            .get_default_org()
                            .unwrap_or_else(|_| "unknown".to_string());
                        match unyform.cache_recipe(&org, &recipe) {
                            Ok(path) => Ok(ToolCallResult::text(format!(
                                "Blueprint cached: {:?}\n\n\
                                 Run unyform_blueprints_apply to apply to a project.",
                                path
                            ))),
                            Err(e) => Ok(ToolCallResult::text(format!(
                                "Failed to cache blueprint: {}",
                                e
                            ))),
                        }
                    }
                    Err(e) => Ok(ToolCallResult::text(format!(
                        "Failed to pull blueprint: {}",
                        e
                    ))),
                }
            }

            ToolHandler::UnyformRecipesApply => {
                let unyform = UnyformClient::new();
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'name' is required".to_string()))?;
                let project_path = args
                    .get("project_path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| {
                        McpError::InvalidArguments("'project_path' is required".to_string())
                    })?;
                let version = args.get("version").and_then(|v| v.as_str());
                let _fix = args.get("fix").and_then(|v| v.as_bool()).unwrap_or(false);

                // Pull recipe if not cached
                let recipe = match unyform.get_recipe(name, version).await {
                    Ok(r) => r,
                    Err(e) => {
                        return Ok(ToolCallResult::text(format!(
                            "Failed to get blueprint: {}\n\n\
                             Make sure you're logged in: unyform_login",
                            e
                        )));
                    }
                };

                // Apply patterns
                let rules_dir = std::path::PathBuf::from(project_path)
                    .join(".cursor")
                    .join("rules");
                if let Err(e) = std::fs::create_dir_all(&rules_dir) {
                    return Ok(ToolCallResult::text(format!(
                        "Failed to create rules directory: {}",
                        e
                    )));
                }

                let org_slug = name.split('-').next().unwrap_or(name);
                let rules_file = rules_dir.join(format!("{}-patterns.md", org_slug));

                let mut rules_content = format!("# {} Coding Patterns\n\n", recipe.name);
                rules_content.push_str("Generated from organizational blueprint.\n\n");

                for pattern in &recipe.patterns {
                    if let Some(obj) = pattern.as_object() {
                        if let (Some(name), Some(desc)) = (obj.get("name"), obj.get("description"))
                        {
                            rules_content
                                .push_str(&format!("## {}\n\n", name.as_str().unwrap_or("")));
                            rules_content.push_str(&format!("{}\n\n", desc.as_str().unwrap_or("")));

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

                if let Err(e) = std::fs::write(&rules_file, &rules_content) {
                    return Ok(ToolCallResult::text(format!(
                        "Failed to write rules file: {}",
                        e
                    )));
                }

                let result = format!(
                    "Applying blueprint: {} v{}\n\
                     ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n\n\
                     ✓ Created {:?} ({} coding rules)\n\n\
                     Dependencies: Check your Cargo.toml/package.json against blueprint\n\
                     Infrastructure: Review blueprint infrastructure config\n\n\
                     Blueprint applied!",
                    recipe.name,
                    recipe.version,
                    rules_file,
                    recipe.patterns.len()
                );

                Ok(ToolCallResult::text(result))
            }

            ToolHandler::UnyformRecipesVersions => {
                let unyform = UnyformClient::new();
                if !unyform.is_logged_in() {
                    return Ok(ToolCallResult::text(
                        "Not logged in. Use unyform_login to authenticate.",
                    ));
                }

                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| McpError::InvalidArguments("'name' is required".to_string()))?;

                match unyform.get_recipe_versions(name).await {
                    Ok(resp) => {
                        let versions = resp
                            .versions
                            .iter()
                            .map(|v| {
                                format!(
                                    "  v{}{} - {}",
                                    v.version,
                                    if v.is_latest { " (latest)" } else { "" },
                                    v.generated_at
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        Ok(ToolCallResult::text(format!(
                            "Versions for {}\n\
                             ────────────────────────────────────\n{}",
                            name, versions
                        )))
                    }
                    Err(e) => Ok(ToolCallResult::text(format!(
                        "Failed to get versions: {}",
                        e
                    ))),
                }
            }

            ToolHandler::UnyformRecipesCache => {
                let unyform = UnyformClient::new();
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("list");

                match action {
                    "clear" => match unyform.clear_cache() {
                        Ok(_) => Ok(ToolCallResult::text("Blueprint cache cleared")),
                        Err(e) => Ok(ToolCallResult::text(format!(
                            "Failed to clear cache: {}",
                            e
                        ))),
                    },
                    _ => match unyform.list_cached_recipes() {
                        Ok(recipes) => {
                            if recipes.is_empty() {
                                Ok(ToolCallResult::text(
                                    "No cached blueprints.\n\n\
                                         Pull blueprints with unyform_blueprints_pull",
                                ))
                            } else {
                                let list = recipes
                                    .iter()
                                    .map(|(org, name, versions)| {
                                        format!("  {}/{}: {}", org, name, versions.join(", "))
                                    })
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                Ok(ToolCallResult::text(format!(
                                    "Cached Blueprints\n\
                                         ────────────────────────────────────\n{}",
                                    list
                                )))
                            }
                        }
                        Err(e) => Ok(ToolCallResult::text(format!("Failed to list cache: {}", e))),
                    },
                }
            }
        }
    }
}

/// The current name of a tool. Blueprints were called recipes until mx
/// 0.1.13; a client that still calls a tool by its old name gets the same
/// tool. Only the current names are listed.
fn current_tool_name(name: &str) -> &str {
    match name {
        "mx_recipes_list" => "mx_blueprints_list",
        "mx_recipe_info" => "mx_blueprint_info",
        "unyform_recipes_list" => "unyform_blueprints_list",
        "unyform_recipes_pull" => "unyform_blueprints_pull",
        "unyform_recipes_apply" => "unyform_blueprints_apply",
        "unyform_recipes_versions" => "unyform_blueprints_versions",
        "unyform_recipes_cache" => "unyform_blueprints_cache",
        other => other,
    }
}

/// The `blueprint` argument, or `recipe`, its name before the rename.
fn blueprint_arg(args: &Value) -> Option<&str> {
    args.get("blueprint")
        .or_else(|| args.get("recipe"))
        .and_then(|v| v.as_str())
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::protocol::ToolResultContent;
    use mx_lib::test_support::StubBin;
    use std::path::PathBuf;

    fn reg() -> ToolRegistry {
        ToolRegistry::new()
    }

    /// An executor pointed at a root that cannot exist, so a handler that
    /// (wrongly) reached the spawn path would fail loudly rather than run
    /// anything real.
    fn mx_exec() -> MxExecutor {
        MxExecutor::new(PathBuf::from("/nonexistent-root"))
    }

    fn detector() -> ProjectDetector {
        ProjectDetector::new()
    }

    /// Put recording no-op `mx`/`make`/`docker` stubs first on `PATH`.
    ///
    /// Defence in depth: `MxExecutor` resolves an absolute binary path, but a
    /// `MakeExecutor` path would resolve through `PATH`. Any accidental spawn
    /// lands in the stub's log instead of the developer's real toolchain.
    ///
    /// Mutating `PATH` here is safe because nextest runs every test in its own
    /// process — there is no other test in this process to race with, and the
    /// override dies with the process. (Under a plain `cargo test` thread pool
    /// these would need serializing; the suite is nextest-only per the plan's
    /// Global Constraints.)
    fn stub_path() -> StubBin {
        let sb = StubBin::new();
        sb.stub("mx", 0, "")
            .stub("make", 0, "")
            .stub("docker", 0, "");
        std::env::set_var("PATH", sb.path_env());
        sb
    }

    /// The acceptance criterion: no real subprocess ran.
    fn assert_nothing_spawned(sb: &StubBin) {
        for bin in ["mx", "make", "docker"] {
            let calls = sb.invocations(bin);
            assert!(calls.is_empty(), "{bin} was invoked: {calls:?}");
        }
    }

    fn result_text(res: &ToolCallResult) -> String {
        res.content
            .iter()
            .map(|c| match c {
                ToolResultContent::Text { text } => text.clone(),
                other => format!("{other:?}"),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Run a rag tool with a `None` corpus and return its user-facing text.
    async fn offline_text(tool: &str, args: Value) -> String {
        let sb = stub_path();
        let res = reg()
            .execute(tool, args, &mx_exec(), &detector(), None)
            .await
            .unwrap_or_else(|e| panic!("{tool} should degrade gracefully offline, got {e:?}"));
        assert_nothing_spawned(&sb);
        result_text(&res)
    }

    fn assert_offline_hint(tool: &str, text: &str) {
        assert!(
            text.contains("offline"),
            "{tool} offline text missing \"offline\": {text}"
        );
        assert!(
            text.contains("rag.toml"),
            "{tool} offline text missing the rag.toml hint: {text}"
        );
    }

    // ── Registry shape ──────────────────────────────────────────────────────

    #[test]
    fn registry_lists_all_rag_tools() {
        let names: Vec<String> = reg().list_all().into_iter().map(|t| t.name).collect();
        for n in [
            "rag_context",
            "rag_search",
            "rag_search_category",
            "rag_find_implementation",
            "rag_get_guidance",
            "rag_compare_approaches",
            "rag_find_related",
            "rag_health",
        ] {
            assert!(names.contains(&n.to_string()), "missing {n}");
        }
        assert!(names.len() >= 40, "tool surface shrank: {}", names.len());
    }

    #[test]
    fn registry_has_no_duplicate_names() {
        let names: Vec<String> = reg().list_all().into_iter().map(|t| t.name).collect();
        let mut sorted = names.clone();
        sorted.sort();
        let mut deduped = sorted.clone();
        deduped.dedup();
        assert_eq!(
            sorted.len(),
            deduped.len(),
            "duplicate tool names registered: {:?}",
            sorted
                .iter()
                .enumerate()
                .filter(|(i, n)| *i > 0 && sorted[i - 1] == **n)
                .map(|(_, n)| n.clone())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn every_tool_declares_an_object_schema() {
        for tool in reg().list_all() {
            assert_eq!(
                tool.input_schema.schema_type, "object",
                "{} declares schema_type {:?}, MCP requires \"object\"",
                tool.name, tool.input_schema.schema_type
            );
            assert!(
                !tool.description.trim().is_empty(),
                "{} has an empty description",
                tool.name
            );
        }
    }

    // ── Dispatch ────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn unknown_tool_is_tool_not_found() {
        let sb = stub_path();
        let err = reg()
            .execute("nope", json!({}), &mx_exec(), &detector(), None)
            .await
            .unwrap_err();
        assert!(
            matches!(err, McpError::ToolNotFound(_)),
            "expected ToolNotFound, got {err:?}"
        );
        assert_nothing_spawned(&sb);
    }

    // ── Argument validation happens before any side effect ──────────────────

    /// Assert `tool` rejects `args` as `InvalidArguments` without spawning.
    async fn assert_invalid_arguments(tool: &str, args: Value) {
        let sb = stub_path();
        let err = reg()
            .execute(tool, args, &mx_exec(), &detector(), None)
            .await
            .unwrap_err();
        assert!(
            matches!(err, McpError::InvalidArguments(_)),
            "{tool}: expected InvalidArguments, got {err:?}"
        );
        assert_nothing_spawned(&sb);
    }

    #[tokio::test]
    async fn mx_new_without_name_is_invalid_arguments() {
        assert_invalid_arguments("mx_new", json!({})).await;
    }

    #[tokio::test]
    async fn mx_blueprint_info_without_a_blueprint_is_invalid_arguments() {
        assert_invalid_arguments("mx_blueprint_info", json!({})).await;
    }

    /// Blueprints were recipes until 0.1.13. The old tool names still reach
    /// the same tools, but only the new ones are listed.
    #[tokio::test]
    async fn the_old_recipe_tool_names_still_work_and_are_not_listed() {
        // Reaching the handler is the point: with no argument it is the
        // handler that objects, not the lookup.
        assert_invalid_arguments("mx_recipe_info", json!({})).await;
        let listed: Vec<String> = reg().list_all().into_iter().map(|t| t.name).collect();
        assert!(
            listed.iter().any(|n| n == "mx_blueprint_info"),
            "{listed:?}"
        );
        assert!(!listed.iter().any(|n| n.contains("recipe")), "{listed:?}");
        for old in [
            "mx_recipes_list",
            "unyform_recipes_list",
            "unyform_recipes_pull",
            "unyform_recipes_apply",
            "unyform_recipes_versions",
            "unyform_recipes_cache",
        ] {
            let current = current_tool_name(old);
            assert!(listed.iter().any(|n| n == current), "{old} -> {current}");
        }
    }

    #[test]
    fn the_blueprint_argument_also_answers_to_recipe() {
        assert_eq!(blueprint_arg(&json!({"blueprint": "zola"})), Some("zola"));
        assert_eq!(blueprint_arg(&json!({"recipe": "zola"})), Some("zola"));
        assert_eq!(blueprint_arg(&json!({})), None);
    }

    #[tokio::test]
    async fn mx_build_without_service_is_invalid_arguments() {
        assert_invalid_arguments("mx_build", json!({"project_path": "/tmp"})).await;
    }

    #[tokio::test]
    async fn rag_context_without_working_on_is_invalid_arguments() {
        assert_invalid_arguments("rag_context", json!({})).await;
    }

    #[tokio::test]
    async fn rag_search_category_without_category_is_invalid_arguments() {
        assert_invalid_arguments("rag_search_category", json!({"query": "x"})).await;
    }

    // ── Offline corpus paths (corpus: None) ─────────────────────────────────

    #[tokio::test]
    async fn rag_context_offline_message() {
        assert_offline_hint(
            "rag_context",
            &offline_text("rag_context", json!({"working_on": "x"})).await,
        );
    }

    #[tokio::test]
    async fn rag_search_offline_message() {
        assert_offline_hint(
            "rag_search",
            &offline_text("rag_search", json!({"query": "x"})).await,
        );
    }

    #[tokio::test]
    async fn rag_search_category_offline_message() {
        assert_offline_hint(
            "rag_search_category",
            &offline_text(
                "rag_search_category",
                json!({"query": "x", "category": "patterns"}),
            )
            .await,
        );
    }

    #[tokio::test]
    async fn rag_find_implementation_offline_message() {
        assert_offline_hint(
            "rag_find_implementation",
            &offline_text("rag_find_implementation", json!({"pattern": "retry"})).await,
        );
    }

    #[tokio::test]
    async fn rag_get_guidance_offline_message() {
        assert_offline_hint(
            "rag_get_guidance",
            &offline_text("rag_get_guidance", json!({"problem": "x"})).await,
        );
    }

    #[tokio::test]
    async fn rag_compare_approaches_offline_message() {
        assert_offline_hint(
            "rag_compare_approaches",
            &offline_text("rag_compare_approaches", json!({"approaches": ["a", "b"]})).await,
        );
    }

    #[tokio::test]
    async fn rag_find_related_offline_message() {
        assert_offline_hint(
            "rag_find_related",
            &offline_text("rag_find_related", json!({"topic": "x"})).await,
        );
    }

    #[tokio::test]
    async fn rag_health_offline_message() {
        assert_offline_hint("rag_health", &offline_text("rag_health", json!({})).await);
    }
}

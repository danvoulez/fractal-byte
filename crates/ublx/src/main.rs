use clap::{Parser, Subcommand};
use colored::Colorize;
use std::process;

mod admin;
mod commands;
mod config;

/// Standardized exit codes for CLI.
/// 0 = OK, 2 = input error, 3 = conflict (409), 4 = auth (401/403), 5 = rate limit (429), 1 = other.
#[allow(dead_code)]
const EXIT_OK: i32 = 0;
const EXIT_OTHER: i32 = 1;
const EXIT_INPUT: i32 = 2;
const EXIT_CONFLICT: i32 = 3;
const EXIT_AUTH: i32 = 4;
const EXIT_RATE: i32 = 5;

#[derive(Parser)]
#[command(name = "ublx", version, about = "UBL public CLI — execute, inspect, verify")]
struct Cli {
    /// Gate server URL (default: http://localhost:3000)
    #[arg(long, env = "UBL_GATE_URL", default_value = "http://localhost:3000")]
    gate: String,

    /// Bearer token for authentication
    #[arg(long, env = "UBL_TOKEN")]
    token: Option<String>,

    /// Path to app registry config file
    #[arg(long, env = "UBL_CONFIG", default_value = "config/apps.yaml")]
    config: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Execute a pipeline from a manifest JSON file
    Execute {
        /// Path to manifest JSON file
        manifest: String,
        /// Path to vars JSON file (or - for stdin)
        #[arg(default_value = "-")]
        vars: String,
        /// Run in ghost mode (no persistence)
        #[arg(long)]
        ghost: bool,
    },
    /// Ingest raw JSON payload into the ledger
    Ingest {
        /// Path to payload JSON file (or - for stdin)
        #[arg(default_value = "-")]
        file: String,
        /// Also certify the ingested content
        #[arg(long)]
        certify: bool,
    },
    /// Get a receipt by CID
    Receipt {
        /// Receipt CID
        cid: String,
    },
    /// List all receipts in the registry
    Receipts,
    /// Get the audit report
    Audit,
    /// Get a transition receipt by CID
    Transition {
        /// Transition CID or rho_cid
        cid: String,
    },
    /// Resolve a DID or CID
    Resolve {
        /// DID or CID to resolve
        id: String,
    },
    /// Verify a receipt JSON file (check body_cid integrity)
    Verify {
        /// Path to receipt JSON file
        file: String,
    },
    /// Check gate server health
    Health,
    /// Compute BLAKE3 CID of a file
    Cid {
        /// Path to file
        file: String,
    },
    /// Manage apps
    App {
        #[command(subcommand)]
        action: AppAction,
    },
    /// Manage tenants
    Tenant {
        #[command(subcommand)]
        action: TenantAction,
    },
    /// Manage clients (bearer tokens)
    Client {
        #[command(subcommand)]
        action: ClientAction,
    },
}

#[derive(Subcommand)]
enum AppAction {
    /// Create a new app
    Create {
        /// App ID (slug)
        id: String,
        /// Human-readable name
        #[arg(long)]
        name: Option<String>,
        /// CORS allowed origins
        #[arg(long)]
        cors: Vec<String>,
        /// Rate limit: requests per minute
        #[arg(long)]
        rpm: Option<u32>,
        /// Rate limit: burst size
        #[arg(long)]
        burst: Option<u32>,
    },
    /// List all apps
    List,
    /// Show details for an app
    Show {
        /// App ID
        id: String,
    },
}

#[derive(Subcommand)]
enum TenantAction {
    /// Create a new tenant in an app
    Create {
        /// App ID
        #[arg(long)]
        app: String,
        /// Tenant ID (slug)
        id: String,
        /// Human-readable name
        #[arg(long)]
        name: Option<String>,
        /// CORS allowed origins (tenant-level override)
        #[arg(long)]
        cors: Vec<String>,
        /// Rate limit: requests per minute
        #[arg(long)]
        rpm: Option<u32>,
        /// Rate limit: burst size
        #[arg(long)]
        burst: Option<u32>,
    },
    /// List tenants in an app
    List {
        /// App ID
        #[arg(long)]
        app: String,
    },
}

#[derive(Subcommand)]
enum ClientAction {
    /// Create a new client (bearer token) in a tenant
    Create {
        /// App ID
        #[arg(long)]
        app: String,
        /// Tenant ID
        #[arg(long)]
        tenant: String,
        /// Client ID
        id: String,
        /// Bearer token (auto-generated if omitted)
        #[arg(long)]
        token: Option<String>,
        /// Allowed key IDs (empty = unrestricted)
        #[arg(long)]
        kid: Vec<String>,
        /// Note / description
        #[arg(long)]
        note: Option<String>,
    },
    /// List clients in a tenant
    List {
        /// App ID
        #[arg(long)]
        app: String,
        /// Tenant ID
        #[arg(long)]
        tenant: String,
    },
}

/// Map error strings to exit codes based on HTTP status patterns.
fn exit_code_for(err: &str) -> i32 {
    if err.contains("HTTP 401") || err.contains("HTTP 403") {
        EXIT_AUTH
    } else if err.contains("HTTP 409") {
        EXIT_CONFLICT
    } else if err.contains("HTTP 429") {
        EXIT_RATE
    } else if err.contains("read ") || err.contains("parse ") || err.contains("missing ") {
        EXIT_INPUT
    } else {
        EXIT_OTHER
    }
}

fn main() {
    let cli = Cli::parse();

    let result = match cli.command {
        // ── Admin commands (local config, no server needed) ──
        Commands::App { action } => {
            let p = std::path::Path::new(&cli.config);
            match action {
                AppAction::Create { id, name, cors, rpm, burst } => {
                    admin::app_create(p, &id, name.as_deref(), &cors, rpm, burst)
                }
                AppAction::List => admin::app_list(p),
                AppAction::Show { id } => admin::app_show(p, &id),
            }
        }
        Commands::Tenant { action } => {
            let p = std::path::Path::new(&cli.config);
            match action {
                TenantAction::Create { app, id, name, cors, rpm, burst } => {
                    admin::tenant_create(p, &app, &id, name.as_deref(), &cors, rpm, burst)
                }
                TenantAction::List { app } => admin::tenant_list(p, &app),
            }
        }
        Commands::Client { action } => {
            let p = std::path::Path::new(&cli.config);
            match action {
                ClientAction::Create { app, tenant, id, token, kid, note } => {
                    admin::client_create(p, &app, &tenant, &id, token.as_deref(), &kid, note.as_deref())
                }
                ClientAction::List { app, tenant } => admin::client_list(p, &app, &tenant),
            }
        }
        // ── Server commands (need gate URL + optional token) ──
        cmd => {
            let client = commands::Client::new(&cli.gate, cli.token.as_deref());
            match cmd {
                Commands::Execute { manifest, vars, ghost } => {
                    commands::execute(&client, &manifest, &vars, ghost)
                }
                Commands::Ingest { file, certify } => commands::ingest(&client, &file, certify),
                Commands::Receipt { cid } => commands::receipt(&client, &cid),
                Commands::Receipts => commands::receipts(&client),
                Commands::Audit => commands::audit(&client),
                Commands::Transition { cid } => commands::transition(&client, &cid),
                Commands::Resolve { id } => commands::resolve(&client, &id),
                Commands::Verify { file } => commands::verify(&file),
                Commands::Health => commands::health(&client),
                Commands::Cid { file } => commands::cid(&file),
                _ => unreachable!(),
            }
        }
    };

    if let Err(e) = result {
        eprintln!("{} {}", "error:".red().bold(), e);
        process::exit(exit_code_for(&e));
    }
}

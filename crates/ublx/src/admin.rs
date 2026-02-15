//! CLI admin commands: app/tenant/client registration.

use crate::config::{
    AppConfig, AppRegistry, ClientConfig, RateLimitConfig, TenantConfig,
};
use colored::Colorize;
use std::path::Path;

// ── app create ─────────────────────────────────────────────────

pub fn app_create(
    config_path: &Path,
    app_id: &str,
    name: Option<&str>,
    cors_origins: &[String],
    rpm: Option<u32>,
    burst: Option<u32>,
) -> Result<(), String> {
    let mut reg = AppRegistry::load(config_path)?;

    if reg.find_app(app_id).is_some() {
        return Err(format!("app '{app_id}' already exists"));
    }

    let rl = if rpm.is_some() || burst.is_some() {
        Some(RateLimitConfig {
            rpm: rpm.unwrap_or(100),
            burst: burst.unwrap_or(50),
        })
    } else {
        None
    };

    reg.apps.push(AppConfig {
        id: app_id.to_string(),
        name: name.unwrap_or(app_id).to_string(),
        cors_origins: cors_origins.to_vec(),
        rate_limit: rl,
        tenants: vec![],
    });

    reg.save(config_path)?;
    println!("{} app {} created", "✓".green().bold(), app_id.cyan());
    Ok(())
}

// ── app list ───────────────────────────────────────────────────

pub fn app_list(config_path: &Path) -> Result<(), String> {
    let reg = AppRegistry::load(config_path)?;

    if reg.apps.is_empty() {
        println!("{}", "No apps registered.".dimmed());
        return Ok(());
    }

    println!("{} ({} apps)\n", "App Registry".bold(), reg.apps.len());

    for app in &reg.apps {
        let tenant_count = app.tenants.len();
        let client_count: usize = app.tenants.iter().map(|t| t.clients.len()).sum();
        println!(
            "  {} {} ({} tenants, {} clients)",
            "●".cyan(),
            app.id.bold(),
            tenant_count,
            client_count
        );
        if !app.name.is_empty() && app.name != app.id {
            println!("    {}: {}", "name".dimmed(), app.name.dimmed());
        }
        if !app.cors_origins.is_empty() {
            println!("    {}: {}", "cors".dimmed(), app.cors_origins.join(", ").dimmed());
        }
        if let Some(ref rl) = app.rate_limit {
            println!("    {}: {} rpm, {} burst", "rate".dimmed(), rl.rpm, rl.burst);
        }
        for tenant in &app.tenants {
            println!(
                "    {} {} ({} clients)",
                "├─".dimmed(),
                tenant.id.yellow(),
                tenant.clients.len()
            );
            for client in &tenant.clients {
                let kids = if client.allowed_kids.is_empty() {
                    "all".to_string()
                } else {
                    client.allowed_kids.join(", ")
                };
                println!(
                    "    {}   {} (kids: {})",
                    "│".dimmed(),
                    client.id.dimmed(),
                    kids.dimmed()
                );
            }
        }
        println!();
    }

    Ok(())
}

// ── app show ───────────────────────────────────────────────────

pub fn app_show(config_path: &Path, app_id: &str) -> Result<(), String> {
    let reg = AppRegistry::load(config_path)?;
    let app = reg.find_app(app_id)
        .ok_or_else(|| format!("app '{app_id}' not found"))?;

    println!("{} {}", "App:".bold(), app.id.cyan().bold());
    if !app.name.is_empty() && app.name != app.id {
        println!("  {}: {}", "name".dimmed(), app.name);
    }
    if !app.cors_origins.is_empty() {
        println!("  {}: {}", "cors".dimmed(), app.cors_origins.join(", "));
    }
    if let Some(ref rl) = app.rate_limit {
        println!("  {}: {} rpm, {} burst", "rate_limit".dimmed(), rl.rpm, rl.burst);
    }
    println!("  {}: {}", "tenants".dimmed(), app.tenants.len());
    for tenant in &app.tenants {
        println!("    {} {} ({} clients)", "●".yellow(), tenant.id.bold(), tenant.clients.len());
        for client in &tenant.clients {
            println!("      {} {}", "·".dimmed(), client.id.dimmed());
        }
    }

    Ok(())
}

// ── tenant create ──────────────────────────────────────────────

pub fn tenant_create(
    config_path: &Path,
    app_id: &str,
    tenant_id: &str,
    name: Option<&str>,
    cors_origins: &[String],
    rpm: Option<u32>,
    burst: Option<u32>,
) -> Result<(), String> {
    let mut reg = AppRegistry::load(config_path)?;

    let app = reg.find_app_mut(app_id)
        .ok_or_else(|| format!("app '{app_id}' not found — create it first with `ublx app create {app_id}`"))?;

    if app.find_tenant(tenant_id).is_some() {
        return Err(format!("tenant '{tenant_id}' already exists in app '{app_id}'"));
    }

    let rl = if rpm.is_some() || burst.is_some() {
        Some(RateLimitConfig {
            rpm: rpm.unwrap_or(100),
            burst: burst.unwrap_or(50),
        })
    } else {
        None
    };

    app.tenants.push(TenantConfig {
        id: tenant_id.to_string(),
        name: name.unwrap_or(tenant_id).to_string(),
        cors_origins: cors_origins.to_vec(),
        rate_limit: rl,
        clients: vec![],
    });

    reg.save(config_path)?;
    println!(
        "{} tenant {} created in app {}",
        "✓".green().bold(),
        tenant_id.yellow(),
        app_id.cyan()
    );
    Ok(())
}

// ── tenant list ────────────────────────────────────────────────

pub fn tenant_list(config_path: &Path, app_id: &str) -> Result<(), String> {
    let reg = AppRegistry::load(config_path)?;
    let app = reg.find_app(app_id)
        .ok_or_else(|| format!("app '{app_id}' not found"))?;

    if app.tenants.is_empty() {
        println!("{}", format!("No tenants in app '{app_id}'.").dimmed());
        return Ok(());
    }

    println!("{} {} tenants in {}\n", "Tenants:".bold(), app.tenants.len(), app_id.cyan());
    for tenant in &app.tenants {
        println!("  {} {} ({} clients)", "●".yellow(), tenant.id.bold(), tenant.clients.len());
        if !tenant.name.is_empty() && tenant.name != tenant.id {
            println!("    {}: {}", "name".dimmed(), tenant.name.dimmed());
        }
    }

    Ok(())
}

// ── client create ──────────────────────────────────────────────

pub fn client_create(
    config_path: &Path,
    app_id: &str,
    tenant_id: &str,
    client_id: &str,
    token: Option<&str>,
    allowed_kids: &[String],
    note: Option<&str>,
) -> Result<(), String> {
    let mut reg = AppRegistry::load(config_path)?;

    let app = reg.find_app_mut(app_id)
        .ok_or_else(|| format!("app '{app_id}' not found"))?;

    let tenant = app.find_tenant_mut(tenant_id)
        .ok_or_else(|| format!("tenant '{tenant_id}' not found in app '{app_id}'"))?;

    if tenant.find_client(client_id).is_some() {
        return Err(format!("client '{client_id}' already exists in {app_id}/{tenant_id}"));
    }

    let bearer = token
        .map(|t| t.to_string())
        .unwrap_or_else(crate::config::generate_token);

    tenant.clients.push(ClientConfig {
        id: client_id.to_string(),
        token: bearer.clone(),
        allowed_kids: allowed_kids.to_vec(),
        note: note.unwrap_or("").to_string(),
    });

    reg.save(config_path)?;
    println!(
        "{} client {} created in {}/{}",
        "✓".green().bold(),
        client_id.bold(),
        app_id.cyan(),
        tenant_id.yellow()
    );
    println!("  {}: {}", "token".dimmed(), bearer.green());
    if !allowed_kids.is_empty() {
        println!("  {}: {}", "kids".dimmed(), allowed_kids.join(", ").dimmed());
    } else {
        println!("  {}: {}", "kids".dimmed(), "all (unrestricted)".dimmed());
    }
    println!();
    println!(
        "  {} {}",
        "Usage:".bold(),
        format!("ublx --token {bearer} --gate http://localhost:3000 health").dimmed()
    );
    println!(
        "  {} {}",
        "Route:".bold(),
        format!("/a/{app_id}/t/{tenant_id}/v1/execute").dimmed()
    );

    Ok(())
}

// ── client list ────────────────────────────────────────────────

pub fn client_list(config_path: &Path, app_id: &str, tenant_id: &str) -> Result<(), String> {
    let reg = AppRegistry::load(config_path)?;
    let app = reg.find_app(app_id)
        .ok_or_else(|| format!("app '{app_id}' not found"))?;
    let tenant = app.find_tenant(tenant_id)
        .ok_or_else(|| format!("tenant '{tenant_id}' not found in app '{app_id}'"))?;

    if tenant.clients.is_empty() {
        println!("{}", format!("No clients in {app_id}/{tenant_id}.").dimmed());
        return Ok(());
    }

    println!(
        "{} {} clients in {}/{}\n",
        "Clients:".bold(),
        tenant.clients.len(),
        app_id.cyan(),
        tenant_id.yellow()
    );
    for client in &tenant.clients {
        let kids = if client.allowed_kids.is_empty() {
            "all".to_string()
        } else {
            client.allowed_kids.join(", ")
        };
        println!("  {} {} (kids: {})", "●".dimmed(), client.id.bold(), kids.dimmed());
        println!("    {}: {}…", "token".dimmed(), &client.token[..client.token.len().min(16)]);
        if !client.note.is_empty() {
            println!("    {}: {}", "note".dimmed(), client.note.dimmed());
        }
    }

    Ok(())
}

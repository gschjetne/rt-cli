//! `rt webhook`.

use std::io::Read;

use anyhow::{Context, bail};
use clap::{ArgGroup, Args, Subcommand};
use rt_api::{CreateWebhook, Webhook, WebhookAuth, WebhookDelivery, WebhookDeliveryState};

use crate::connect::connect;
use crate::output;

#[derive(Subcommand)]
pub enum WebhookCommand {
    /// Register a webhook. The instance POSTs a small JSON event there when a review is
    /// opened with decisions for the human or a revision adds or changes some, and when the
    /// human answers or accepts it, or it is closed.
    Add(AddArgs),
    /// List your webhooks and what came of the latest delivery to each. Never their secrets.
    List,
    /// Delete a webhook.
    Delete { id: String },
    /// Send a webhook a `webhook.test` event. Exits with 1 if the receiver did not take it.
    Test { id: String },
}

#[derive(Args)]
#[command(group(ArgGroup::new("auth").required(true).multiple(true)))]
pub struct AddArgs {
    /// Where to POST events: an https:// address on the public internet.
    url: String,
    /// A file with the secret to send as `Authorization: Bearer <secret>`, or `-` for
    /// standard input. Not the secret itself, which other programs could see.
    #[arg(long, value_name = "FILE", group = "auth")]
    bearer_file: Option<String>,
    /// A file with the secret to sign requests with (Standard Webhooks, `whsec_…`), or `-`
    /// for standard input.
    #[arg(long, value_name = "FILE", group = "auth")]
    signing_secret_file: Option<String>,
    /// Only this project's reviews; all of yours unless given.
    #[arg(long)]
    project: Option<String>,
    /// What it is for, in a few words.
    #[arg(long)]
    label: Option<String>,
}

/// The secret in a file, without the line's end that editors and `echo` leave.
fn read_secret(file: Option<&str>) -> anyhow::Result<Option<String>> {
    let Some(file) = file else { return Ok(None) };
    let text = if file == "-" {
        let mut text = String::new();
        std::io::stdin()
            .read_to_string(&mut text)
            .context("reading the secret from standard input")?;
        text
    } else {
        std::fs::read_to_string(file).with_context(|| format!("reading the secret in {file}"))?
    };
    let secret = text.trim();
    if secret.is_empty() {
        match file {
            "-" => bail!("the secret on standard input is empty"),
            _ => bail!("the secret in {file} is empty"),
        }
    }
    Ok(Some(secret.to_owned()))
}

fn delivery_line(d: &WebhookDelivery) -> String {
    let why = d
        .error
        .as_ref()
        .map(|e| format!(": {e}"))
        .unwrap_or_default();
    let state = match d.state {
        WebhookDeliveryState::Delivered => "delivered",
        WebhookDeliveryState::Failed => "FAILED",
    };
    let tries = match d.attempts {
        1 => String::new(),
        n => format!("{n} tries, "),
    };
    format!(
        "{} {state}{why} ({tries}{})",
        d.event_type,
        output::ago(d.at)
    )
}

fn print(hook: &Webhook) {
    let auth: Vec<&str> = hook
        .auth
        .iter()
        .map(|a| match a {
            WebhookAuth::Bearer => "bearer",
            WebhookAuth::Signature => "signed",
        })
        .collect();
    println!(
        "{}  {}  ({}, {}){}{}",
        hook.id,
        hook.destination,
        auth.join(" and "),
        hook.project.as_deref().unwrap_or("all projects"),
        hook.label
            .as_ref()
            .map(|l| format!("  {l}"))
            .unwrap_or_default(),
        if hook.enabled {
            ""
        } else {
            "  OFF: the receiver said it is gone"
        }
    );
    match &hook.last_delivery {
        Some(d) => println!("    {}", delivery_line(d)),
        None => println!("    nothing sent yet"),
    }
}

pub fn run(cmd: WebhookCommand, json: bool) -> anyhow::Result<()> {
    match cmd {
        WebhookCommand::Add(args) => {
            if args.bearer_file.as_deref() == Some("-")
                && args.signing_secret_file.as_deref() == Some("-")
            {
                bail!("only one secret can come from standard input");
            }
            let req = CreateWebhook {
                url: args.url,
                bearer: read_secret(args.bearer_file.as_deref())?,
                signing_secret: read_secret(args.signing_secret_file.as_deref())?,
                project: args.project,
                label: args.label,
            };
            let hook = connect()?.create_webhook(&req)?;
            if json {
                return output::json(&hook);
            }
            println!("Added webhook {} to {}.", hook.id, hook.destination);
            println!("Try it: rt webhook test {}", hook.id);
        }
        WebhookCommand::List => {
            let hooks = connect()?.webhooks()?;
            if json {
                return output::json(&hooks);
            }
            if hooks.is_empty() {
                println!("No webhooks. `rt webhook add` registers one.");
            }
            hooks.iter().for_each(print);
        }
        WebhookCommand::Delete { id } => {
            connect()?.delete_webhook(&id)?;
            if json {
                return output::json(&serde_json::json!({ "deleted": id }));
            }
            println!("Deleted webhook {id}.");
        }
        WebhookCommand::Test { id } => {
            let delivery = connect()?.test_webhook(&id)?;
            if json {
                output::json(&delivery)?;
            } else {
                println!("{}", delivery_line(&delivery));
            }
            if delivery.state != WebhookDeliveryState::Delivered {
                return Err(crate::Exit(1).into());
            }
        }
    }
    Ok(())
}

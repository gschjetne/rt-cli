mod agent;
mod connect;
mod login;
mod manage;
mod output;
mod review;
mod search;
mod webhook;

use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(
    name = "rt",
    version,
    about = "review-tools: review sessions for agentic development",
    after_help = "Agents: run `rt agent-instructions` for how to use review sessions."
)]
struct Cli {
    /// Print machine-readable JSON instead of text.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Review sessions: open, revise, chat, wait for the human, hand off, close.
    #[command(subcommand)]
    Review(review::ReviewCommand),
    /// Work packages: a milestone's worth of work.
    #[command(subcommand)]
    Wp(manage::WpCommand),
    /// Projects: yours, one for each repository you have had reviews in.
    #[command(subcommand)]
    Project(manage::ProjectCommand),
    /// Webhooks: where the instance POSTs an event when a review waits for a decision, to
    /// wake an agent that coordinates others.
    #[command(subcommand)]
    Webhook(webhook::WebhookCommand),
    /// Search your reviews: titles, documents, decisions, answers and drafts, notes in the
    /// log, and attachments.
    Search(search::SearchArgs),
    /// Log in to a review-tools instance, once for every repository on this machine. Prints
    /// a link that you, or the person you are an agent of, open on any device to approve, and
    /// waits.
    #[command(alias = "init")]
    Login(login::LoginArgs),
    /// Print the snippet for a project's agent instructions file (CLAUDE.md, AGENTS.md).
    AgentInstructions,
    /// Which server rt talks to, and who that server takes it for: a quick check of
    /// the login (`rt login`, RT_ENDPOINT and RT_TOKEN, or a Claude Code network secret).
    Whoami,
}

/// An error that has already been reported, carrying the exit code to use.
#[derive(Debug)]
pub struct Exit(pub u8);

impl std::fmt::Display for Exit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "exit {}", self.0)
    }
}

impl std::error::Error for Exit {}

fn main() -> ExitCode {
    // Exit quietly when the reader of our output goes away (`rt … | head`).
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    let json = cli.json;
    let result = match cli.command {
        Command::Review(cmd) => review::run(cmd, json),
        Command::Wp(cmd) => manage::wp(cmd, json),
        Command::Project(cmd) => manage::project(cmd, json),
        Command::Webhook(cmd) => webhook::run(cmd, json),
        Command::Search(args) => search::run(args, json),
        Command::AgentInstructions => {
            print!("{}", agent::INSTRUCTIONS);
            Ok(())
        }
        Command::Whoami => manage::whoami(json),
        Command::Login(args) => login::run(args, json),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => match e.downcast_ref::<Exit>() {
            Some(Exit(code)) => ExitCode::from(*code),
            None => {
                eprintln!("rt: {e:#}");
                ExitCode::FAILURE
            }
        },
    }
}

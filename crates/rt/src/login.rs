//! `rt login`: log in to a review-tools instance, once for every repository on this machine
//! (review-tools Decision 50). rt prints a link, and opens it where there is a browser to;
//! the person approves on any device, a phone included, and rt, which has been asking
//! meanwhile, gets an agent token for their account. So it works the same on a laptop, over
//! SSH and in a cloud agent's container.
//!
//! The link carries the S256 challenge of a verifier only this machine knows (RFC 7636), so
//! the link alone gets nobody a token. The verifier is kept while the login is pending: an
//! agent whose command was cut off runs `rt login` again and goes on with the same link.

use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rt_api::{AgentToken, LoginPoll, LoginStatus};
use rt_client::state::PendingLogin;
use rt_client::{Client, ClientError, segment};
use sha2::{Digest, Sha256};

/// The instance `rt login` goes to, unless `RT_ENDPOINT` or an earlier login names another.
pub const DEFAULT_INSTANCE: &str = "https://rt.schjetne.dev";

#[derive(clap::Args)]
pub struct LoginArgs {
    /// Only print the link, without opening a browser.
    #[arg(long)]
    no_browser: bool,
    /// How long to wait for the approval, such as 9m. Run rt login again to go on waiting
    /// on the same link.
    #[arg(long, default_value = "15m", value_parser = crate::output::parse_duration)]
    timeout: Duration,
}

fn new_verifier() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("the operating system provides random bytes");
    URL_SAFE_NO_PAD.encode(buf)
}

fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn machine_name() -> String {
    std::env::var("HOSTNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .or_else(|| {
            std::process::Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
        })
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "this machine".to_owned())
}

/// Open a URL in the person's browser: `RT_BROWSER` if set, else what the platform has
/// (on WSL, the Windows browser). Whether something was started.
fn open_browser(url: &str) -> bool {
    let run = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
    };
    if let Ok(browser) = std::env::var("RT_BROWSER")
        && !browser.is_empty()
    {
        return run(&browser, &[url]);
    }
    if cfg!(target_os = "macos") {
        return run("open", &[url]);
    }
    let wsl = std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .is_ok_and(|r| r.to_lowercase().contains("microsoft"));
    if wsl {
        if run("wslview", &[url]) {
            return true;
        }
        let quoted = format!("Start-Process '{}'", url.replace('\'', "''"));
        return run("powershell.exe", &["-NoProfile", "-Command", &quoted]);
    }
    run("xdg-open", &[url])
}

fn login_url(endpoint: &str, challenge: &str, client: &str) -> String {
    format!(
        "{endpoint}/login?challenge={challenge}&client={}",
        segment(client)
    )
}

/// Ask until the person has decided, or `patience` runs out.
fn wait(
    client: &Client,
    verifier: &str,
    patience: Duration,
) -> anyhow::Result<(String, AgentToken)> {
    let deadline = Instant::now() + patience;
    let poll = LoginPoll {
        verifier: verifier.to_owned(),
    };
    loop {
        let pause = match client.login_poll(&poll) {
            Ok(LoginStatus::Approved { token, record }) => return Ok((token, *record)),
            Ok(LoginStatus::Denied) => {
                PendingLogin::forget();
                bail!("refused in the browser, or approved too long ago; run rt login again")
            }
            Ok(LoginStatus::Pending { poll_after_secs }) => poll_after_secs.clamp(1, 60),
            Err(ClientError::Api { status: 404, .. }) => {
                bail!("{} does not know rt login yet: update it", client.base())
            }
            // The network, or the instance, may be back in a moment.
            Err(ClientError::Unreachable { .. }) => 5,
            Err(ClientError::Api {
                status: 429 | 500..,
                ..
            }) => 5,
            Err(e) => return Err(e.into()),
        };
        let pause = Duration::from_secs(pause);
        if Instant::now() + pause > deadline {
            bail!(
                "nobody has approved the login yet: run rt login again to go on waiting on the same link"
            );
        }
        std::thread::sleep(pause);
    }
}

pub fn run(args: LoginArgs, json: bool) -> anyhow::Result<()> {
    let endpoint = std::env::var("RT_ENDPOINT")
        .ok()
        .filter(|e| !e.trim().is_empty())
        .or(rt_client::saved_endpoint()?)
        .unwrap_or_else(|| DEFAULT_INSTANCE.to_owned())
        .trim()
        .trim_end_matches('/')
        .to_owned();
    if !rt_client::may_carry_token(&endpoint) {
        bail!(
            "{endpoint} is plain HTTP: the token rt login gets would cross the network readable by anyone on the way; use the https:// address"
        );
    }
    let client = Client::new(&endpoint, None);
    let health = client
        .health()
        .with_context(|| format!("{endpoint} does not answer as a review-tools instance"))?;
    if health.service != "review-tools" {
        bail!("{endpoint} is not a review-tools instance");
    }
    if !health.sign_in {
        bail!("{endpoint} has no sign-in to log in with");
    }

    let verifier = match PendingLogin::load(&endpoint) {
        Some(pending) => pending.verifier,
        None => {
            let verifier = new_verifier();
            if let Err(e) = PendingLogin::save(&endpoint, &verifier) {
                eprintln!("warning: could not remember this login while it is pending: {e}");
            }
            verifier
        }
    };
    let challenge = challenge(&verifier);
    let url = login_url(&endpoint, &challenge, &machine_name());
    let opened = !args.no_browser && open_browser(&url);
    eprintln!(
        "To log in to {endpoint}, {}open this link on any device and approve:\n\n  {url}\n\n\
         The page shows this code: {}\n\nWaiting for the approval…",
        if opened {
            "use the browser that should open now, or "
        } else {
            ""
        },
        rt_api::login_code(&challenge)
    );

    let (token, record) = wait(&client, &verifier, args.timeout)?;
    let config = rt_client::save_login(&endpoint, &token)?;
    PendingLogin::forget();
    if json {
        return crate::output::json(&serde_json::json!({
            "endpoint": endpoint,
            "token": record,
            "config": config,
        }));
    }
    println!(
        "Logged in to {endpoint} as {}{}, for every repository on this machine.",
        record.creator.login,
        record.expires_at.map_or(String::new(), |t| format!(
            " until {}",
            t.strftime("%Y-%m-%d")
        )),
    );
    println!("Saved in {}.", config.display());
    if std::env::var("RT_TOKEN").is_ok_and(|t| !t.is_empty()) {
        eprintln!("warning: RT_TOKEN is set, and rt uses it rather than this login");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_carries_the_challenge_and_not_the_verifier() {
        // As the server's own test has it.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gXk-dXmMr";
        let challenge = challenge(verifier);
        assert_eq!(challenge, "nhunP0m31yB-ZVumewHZDFnxtujVFf98ynaBGchze0Q");
        let url = login_url("https://rt.example.com", &challenge, "my laptop&x=1");
        assert_eq!(
            url,
            format!(
                "https://rt.example.com/login?challenge={challenge}&client=my%20laptop%26x%3D1"
            )
        );
        assert_eq!(new_verifier().len(), 43);
        assert_ne!(new_verifier(), new_verifier());
    }
}

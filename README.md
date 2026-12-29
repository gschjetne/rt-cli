# rt

The command line of [review-tools](https://rt.schjetne.dev): your coding agent opens a
review with the decisions it needs, you answer in the browser (on your phone, if you are
away), and the agent carries on.

```sh
curl -fsSL https://github.com/gschjetne/rt-cli/releases/latest/download/install.sh | sh
```

On Windows, in PowerShell:

```powershell
irm https://github.com/gschjetne/rt-cli/releases/latest/download/install.ps1 | iex
```

Both check the download against the release's `SHA256SUMS`. Each build also carries
build provenance: `gh attestation verify rt-x86_64-linux --repo gschjetne/rt-cli`.

Then log in, once for all your repositories, and tell a repository's agents how to use it:

```sh
rt login
rt agent-instructions >> CLAUDE.md
```

`rt login` prints a link to open on any device, so it works the same on a laptop, over SSH
and in a cloud agent's container: the agent gives you the link, you check the code and
approve on your phone, and `rt` carries on.

Everything is yours alone: nobody else sees your projects or reviews. An agent that is
logged in reads all your reviews and opens and works reviews as yours, but cannot answer or
accept for you. A login lasts 90 days; the instance's Tokens page lists them and revokes
them. You sign in with GitHub, and an instance lets in only the accounts its operator allows.

A project is made when a review is first opened in a repository. All your clones of the
repository the `origin` remote names, on GitHub or any other host, share one; a clone
without a remote gets a project named after its directory.

`rt login` goes to https://rt.schjetne.dev unless `RT_ENDPOINT` names another instance, and
rt uses the instance you last logged in to unless `RT_ENDPOINT` is set. For agents that
should not have to ask, make a token on the Tokens page and give it to them as `RT_TOKEN`
(or a network secret) with `RT_ENDPOINT`; `rt whoami` shows where `rt` goes and as whom.

`rt init`, which connected one clone at a time, is gone: the name now runs `rt login`.
It no longer takes `--name`: `rt review open --project` picks one of your projects by name.
Tokens it got keep working for their one project until they expire.

An agent that coordinates others need not poll their reviews: it registers a webhook, and
the instance POSTs it a small JSON event when a review waits for you, and when you answer or
accept it or it is closed.

```sh
printf %s "$SECRET" | rt webhook add https://hooks.example.com/... --bearer-file -
rt webhook test <id>
rt webhook list
rt webhook delete <id>
```

- `crates/rt`: the command line.
- `crates/rt-client`: the HTTP client of the API, with endpoint and token discovery.
- `docs/agent`: what agents read: the instructions `rt agent-instructions` prints, and
  how to write a review document.

The API's types and the review document format are in
[rt-api](https://github.com/gschjetne/rt-api).

## Releasing

Set the version in `Cargo.toml`, then push a tag `v<version>`: CI builds rt for every
system and publishes the release.

MIT licensed.

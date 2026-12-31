//! The person's git identity: their name, address and signing key as git is set up, and the
//! keys git is told to believe.

use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

use crate::{Found, Search, ssh};

/// What git's own settings say about signing.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub name: String,
    pub email: String,
    /// `user.signingkey`: a key, a file holding one, or a certificate's name.
    pub key: String,
    /// `gpg.format`: `openpgp` (when unset), `ssh` or `x509`.
    pub format: String,
    /// The file of keys git believes.
    pub allowed: String,
}

/// One of git's settings for this person. Only their own settings are read, never those of
/// whatever folder the program was started in.
fn setting(name: &str) -> String {
    let mut git = Command::new("git");
    git.args(["config", "--global", "--includes", "--get", name]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window.
        git.creation_flags(0x0800_0000);
    }
    let said = git.output().ok().filter(|o| o.status.success());
    said.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn expanded(path: &str) -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

impl Settings {
    pub fn read() -> Self {
        Self {
            name: setting("user.name"),
            email: setting("user.email"),
            key: setting("user.signingkey"),
            format: setting("gpg.format").to_lowercase(),
            allowed: setting("gpg.ssh.allowedSignersFile"),
        }
    }

    /// The public key git signs with, and the private key's file if it names one.
    fn ssh_key(&self) -> Option<(Vec<u8>, Option<PathBuf>)> {
        let value = self.key.strip_prefix("key::").unwrap_or(&self.key);
        if let Some(blob) = ssh::from_text(value) {
            return Some((blob, None));
        }
        let path = expanded(value);
        let public = match path.extension() {
            Some(e) if e == "pub" => path.clone(),
            _ => PathBuf::from(format!("{}.pub", path.display())),
        };
        let blob = ssh::from_text(&std::fs::read_to_string(&public).ok()?)?;
        let private = match path.extension() {
            Some(e) if e == "pub" => path.with_extension(""),
            _ => path,
        };
        Some((blob, private.is_file().then_some(private)))
    }
}

/// An SSH key under the git name: signed with by the agent if it holds it, else from its file.
fn offer(git: &Settings, blob: Vec<u8>, held: bool, file: Option<PathBuf>) -> Option<Found> {
    let (kind, _) = ssh::public(&blob)?;
    let whose = (git.name.clone(), git.email.clone());
    let place = if held {
        "from the SSH agent"
    } else {
        "from its file"
    };
    let detail = format!(
        "{} · {} key {} · {place}",
        git.email,
        kind.words(),
        ssh::fingerprint(&blob)
    );
    let file = file.filter(|_| !held);
    if !held && file.is_none() {
        return None;
    }
    Some(Found {
        source: "Git identity",
        name: git.name.clone(),
        detail,
        secret: (!held).then_some("Key passphrase"),
        open: Box::new(move |secret: &str| {
            let sign = match &file {
                Some(file) => {
                    let text = std::fs::read_to_string(file)
                        .map_err(|_| "the key file cannot be read".to_string())?;
                    ssh::key_file_signer(&text, secret)?
                }
                None => ssh::agent_signer(blob.clone(), kind),
            };
            ssh::identity(&blob, &whose.0, &whose.1, Arc::clone(&sign))
        }),
    })
}

/// Adds the git identity's SSH keys to what has been found.
pub fn search(git: &Settings, search: &mut Search) {
    if git.name.is_empty() {
        search
            .notes
            .push("Git has no user.name set, so it gives no identity.".into());
        return;
    }
    let held = ssh::held().unwrap_or_default();
    let holds = |blob: &[u8]| held.iter().any(|(b, _)| b == blob);
    if git.format == "ssh" && !git.key.is_empty() {
        let offered = git.ssh_key().and_then(|(blob, file)| {
            let in_agent = holds(&blob);
            offer(git, blob, in_agent, file)
        });
        match offered {
            Some(found) => search.found.push(found),
            None => search.notes.push(
                "Git's signing key was not found in the SSH agent or as a key file. Add it \
                 with ssh-add."
                    .into(),
            ),
        }
        return;
    }
    if git.format == "x509" {
        search.notes.push(
            "Git signs with a certificate: choose the same one from the system or the card.".into(),
        );
        return;
    }
    if !git.key.is_empty() {
        search.notes.push(
            "Git signs with a GPG key, which cannot sign a PDF. SSH keys in the agent are \
             offered instead."
                .into(),
        );
    }
    let offered = held
        .iter()
        .filter_map(|(blob, _)| offer(git, blob.clone(), true, None));
    search.found.extend(offered);
}

/// A key git is told to believe, and whom it is said to belong to.
#[derive(Debug, Clone)]
pub struct Allowed {
    pub who: String,
    /// The public key as a certificate holds it.
    pub key: Vec<u8>,
}

/// The lines of an allowed signers file: names, then perhaps options, then the key.
fn parse(text: &str) -> Vec<Allowed> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            // A key that may sign certificates for others is not one person's key.
            if words.iter().any(|w| w.contains("cert-authority")) {
                return None;
            }
            let at = words
                .iter()
                .position(|w| w.starts_with("ssh-") || w.starts_with("ecdsa-"))?;
            let key = format!("{} {}", words[at], words.get(at + 1)?);
            let (_, key) = ssh::public(&ssh::from_text(&key)?)?;
            Some(Allowed {
                who: words.first()?.to_string(),
                key,
            })
        })
        .collect()
}

/// The keys listed in git's allowed signers file.
pub fn allowed() -> Vec<Allowed> {
    let path = setting("gpg.ssh.allowedSignersFile");
    if path.is_empty() {
        return Vec::new();
    }
    std::fs::read_to_string(expanded(&path)).map_or_else(|_| Vec::new(), |t| parse(&t))
}

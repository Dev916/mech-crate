//! Which repository a Claude Code session runs in, for `mx cc-plugin session`.
//!
//! The answer is the `origin` remote of the session's directory, reduced to
//! `github.com/<owner>/<name>`. That string is all that leaves the machine: a remote that
//! cannot be reduced to it is not sent in part, and no reason given here holds
//! the URL, because a URL may hold a token.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

/// Claude Code waits for the hook, so git gets one second.
const GIT_TIMEOUT: Duration = Duration::from_secs(1);

/// Largest value the gateway looks at, in bytes.
const MAX_REPOSITORY_BYTES: usize = 500;

/// The repository of a session.
#[derive(Debug, PartialEq)]
pub(crate) enum Origin {
    /// `github.com/<owner>/<name>`, in the form the gateway accepts.
    Repository(String),
    /// No repository can be named, and why.
    Unidentified(&'static str),
}

/// Ask git for the `origin` of `cwd`, or of the process directory when the
/// hook payload has no `cwd`. A `cwd` that does not exist is not replaced by
/// another directory.
pub(crate) async fn origin_of(cwd: Option<&Path>) -> Origin {
    let mut git = tokio::process::Command::new("git");
    // `get-url` rather than `config`: it resolves `insteadOf` short forms.
    git.args(["remote", "get-url", "origin"])
        // Set when mx is started by a git hook; they override the directory.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Some(dir) = cwd {
        // Checked here because a failed spawn does not say which was missing,
        // git or the directory.
        if !dir.is_dir() {
            return Origin::Unidentified("the directory does not exist");
        }
        git.current_dir(dir);
    }
    // Not `output()`: tokio's version would pipe stderr again.
    let Ok(child) = git.spawn() else {
        return Origin::Unidentified("git could not be started");
    };
    let output = match tokio::time::timeout(GIT_TIMEOUT, child.wait_with_output()).await {
        Err(_) => return Origin::Unidentified("git did not answer within 1 second"),
        Ok(Err(_)) => return Origin::Unidentified("git could not be read"),
        Ok(Ok(output)) => output,
    };
    // The same exit code covers "not a repository", an unsafe owner and a
    // broken repository, so they cannot be told apart.
    if !output.status.success() {
        return Origin::Unidentified("git reported none");
    }
    match std::str::from_utf8(&output.stdout)
        .map_err(|_| NOT_HOSTED)
        .and_then(parse_origin)
    {
        Ok(repository) => Origin::Repository(repository),
        Err(reason) => Origin::Unidentified(reason),
    }
}

/// The only host whose repositories the gateway links to blueprints.
const GITHUB_HOST: &str = "github.com";

const NOT_HOSTED: &str = "origin is not a hosted repository URL";
const NOT_GITHUB: &str = "origin is not on github.com";
const NOT_OWNER_AND_NAME: &str = "origin does not name a GitHub repository as owner/name";

/// Reduce a remote URL to `github.com/<owner>/<name>`, or say why it cannot be.
/// Nothing is guessed, and the reason never holds a part of the URL.
///
/// Remotes on other hosts are refused: the gateway cannot match them, and their
/// path is often a directory on a server, with a user name in it.
fn parse_origin(url: &str) -> Result<String, &'static str> {
    let url = url.strip_suffix('\n').unwrap_or(url);
    let url = url.strip_suffix('\r').unwrap_or(url);

    let (host, path) = split_url(url).ok_or(NOT_HOSTED)?;
    if ![GITHUB_HOST, "ssh.github.com", "www.github.com"]
        .iter()
        .any(|known| host.eq_ignore_ascii_case(known))
    {
        return Err(NOT_GITHUB);
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let repository = format!("{GITHUB_HOST}/{path}");
    if is_owner_and_name(path) && repository.len() <= MAX_REPOSITORY_BYTES {
        Ok(repository)
    } else {
        Err(NOT_OWNER_AND_NAME)
    }
}

/// Host and path of a URL, without scheme, user, password and port. `None` for
/// a local path and for a scheme that is not one of a hosted repository.
fn split_url(url: &str) -> Option<(&str, &str)> {
    let Some((scheme, rest)) = url.split_once("://") else {
        // `[user@]host:path`, with the colon before any slash.
        let (authority, path) = url.split_once(':')?;
        let host = without_user(authority);
        // `x/y:z`, `C:/x/repo` and `file:/x/repo` are local paths.
        let local = authority.contains('/') || host.len() < 2 || host.eq_ignore_ascii_case("file");
        return (!local).then_some((host, path));
    };
    if !["https", "http", "ssh", "git"]
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known))
    {
        return None;
    }
    let (authority, path) = rest.split_once('/')?;
    let host = without_user(authority);
    let host = match host.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => host,
    };
    Some((host, path))
}

/// Everything after the last `@`: a user name or token may hold one itself.
fn without_user(authority: &str) -> &str {
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
}

/// Exactly two segments, of the characters GitHub allows in names. Stricter
/// than the gateway, which also takes `~`, `+` and more segments.
fn is_owner_and_name(path: &str) -> bool {
    let segments: Vec<&str> = path.split('/').collect();
    segments.len() == 2
        && segments.iter().all(|segment| {
            !matches!(*segment, "" | "." | "..")
                && segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(url: &str) -> Option<String> {
        parse_origin(url).ok()
    }

    #[test]
    fn the_reason_says_what_is_wrong_without_the_url() {
        for (url, reason) in [
            ("/home/alice/r", NOT_HOSTED),
            ("file:///home/alice/r", NOT_HOSTED),
            ("git@host.example:/home/alice/r.git", NOT_GITHUB),
            ("https://gitlab.com/o/r", NOT_GITHUB),
            ("https://github.com/o/r/x", NOT_OWNER_AND_NAME),
            ("git@github.com:r", NOT_OWNER_AND_NAME),
        ] {
            assert_eq!(parse_origin(url), Err(reason), "{url}");
        }
    }

    #[test]
    fn every_form_of_a_hosted_url_gives_host_and_path() {
        for (url, repository) in [
            ("https://github.com/o/r", "github.com/o/r"),
            ("https://github.com/o/r\n", "github.com/o/r"),
            ("https://github.com/o/r\r\n", "github.com/o/r"),
            ("https://github.com/o/r.git", "github.com/o/r"),
            ("https://github.com/o/r/", "github.com/o/r"),
            ("https://github.com/o/r.git/", "github.com/o/r"),
            ("https://user:token@github.com/o/r", "github.com/o/r"),
            ("https://token@github.com/o/r.git", "github.com/o/r"),
            (
                "https://me@example.com:p@ss@github.com/o/r",
                "github.com/o/r",
            ),
            ("http://github.com:8080/o/r", "github.com/o/r"),
            ("git://github.com/o/r.git", "github.com/o/r"),
            ("HTTPS://GitHub.com/o/r", "github.com/o/r"),
            ("https://www.github.com/o/r", "github.com/o/r"),
            ("ssh://git@github.com/o/r.git", "github.com/o/r"),
            ("ssh://git@github.com:22/o/r.git", "github.com/o/r"),
            ("ssh://git@ssh.github.com:443/o/r.git", "github.com/o/r"),
            ("git@github.com:o/r.git", "github.com/o/r"),
            ("git@GITHUB.com:o/r.git", "github.com/o/r"),
            ("git@github.com:/o/r.git", "github.com/o/r"),
            ("github.com:o/r", "github.com/o/r"),
            // The letter case of the path, and only one `.git`, are the user's.
            (
                "git@github.com:Dev916/Mech-Crate",
                "github.com/Dev916/Mech-Crate",
            ),
            ("https://github.com/o/r.git.git", "github.com/o/r.git"),
            ("https://github.com/o-1/._-", "github.com/o-1/._-"),
        ] {
            assert_eq!(parsed(url).as_deref(), Some(repository), "{url:?}");
        }
    }

    #[test]
    fn nothing_is_guessed_from_any_other_value() {
        for url in [
            "",
            "\n",
            "origin",
            // Local paths, also those that look like `owner/repo`.
            "/Users/x/repo",
            "../x/repo",
            "./x/repo",
            "x/repo",
            "~/x/repo",
            "x/y:z/repo",
            "file:///x/repo",
            "file://host/x/repo",
            "file:/Users/x/repo",
            "FILE:/Users/x/repo",
            "C:\\x\\repo",
            "C:/x/repo",
            "\\\\server\\x\\repo",
            // Other transports.
            "ext::sh -c x/repo",
            "ext::https://github.com/o/r",
            "gcrypt::git@github.com:o/r",
            "ftp://github.com/o/r",
            "://github.com/o/r",
            // Not a host and at least two segments.
            "https://github.com",
            "https://github.com/",
            "https://github.com/o",
            "https://github.com/o/.git",
            "https://github.com//r",
            "https:///o/r",
            "https://github.com/o//r",
            "https://github.com/o/../r",
            "https://github.com/./r",
            "git@github.com:r.git",
            "git@:o/r",
            "ssh://git@github.com:o/r",
            "https://github.com:/o/r",
            "https://[::1]/o/r",
            "git@[::1]:o/r",
            "git@git_hub.com:o/r",
            // Exactly owner and name on GitHub, which has neither `~` nor `+`.
            "https://github.com/a/b/c",
            "ssh://git@github.com/home/alice/r",
            "git@github.com:~alice/r",
            "https://github.com/o/r+x",
            // Other hosts: their path may be a directory with a user name.
            "https://gitlab.com/a/b/c.git",
            "git@gitlab.com:o/r.git",
            "git@github-work:o/r.git",
            "https://github.com.example.org/o/r",
            "https://github.com./o/r",
            "git@host.example:/home/alice/r.git",
            "host.example:~alice/r.git",
            "alice@host.example:/Users/alice/code/r",
            "ssh://host.example/home/alice/r",
            // Anything that may carry more than a name.
            "https://github.com/o/r?token=x",
            "https://github.com/o/r#x",
            "https://github.com/o/r%20x",
            "https://github.com/o/r x",
            " https://github.com/o/r",
            "https://github.com/o/r\n\n",
            "https://github.com/o/репо",
            // A slash or colon in a password moves the host: refused, not sent.
            "https://user:12/34@github.com/o/r",
            "https://user:se/cret@github.com/o/r",
            "user:secret@github.com:o/r",
            "user:se/cret@github.com:o/r",
        ] {
            assert_eq!(parsed(url), None, "{url:?}");
        }
    }

    #[test]
    fn the_size_limit_is_that_of_the_gateway() {
        let of_len = |len: usize| {
            let name = "r".repeat(len - "github.com/o/".len());
            parsed(&format!("git@github.com:o/{name}.git"))
        };
        assert_eq!(of_len(500).map(|r| r.len()), Some(500));
        assert_eq!(of_len(501), None);
    }
}

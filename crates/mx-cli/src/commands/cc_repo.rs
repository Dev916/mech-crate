//! Which repository a Claude Code session runs in, for `mx cc-plugin session`.
//!
//! The answer is the `origin` remote of the session's directory, reduced to
//! `<host>/<path>`. That string is all that leaves the machine: a remote that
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
    /// `<host>/<path>`, in the form the gateway accepts.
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
    std::str::from_utf8(&output.stdout)
        .ok()
        .and_then(parse_origin)
        .map_or(
            Origin::Unidentified("origin is not a hosted repository URL"),
            Origin::Repository,
        )
}

/// Reduce a remote URL to `<host>/<path>`, without scheme, user, password and
/// port. `None` for everything that is not the address of a hosted repository;
/// nothing is guessed from such a value.
fn parse_origin(url: &str) -> Option<String> {
    let url = url.strip_suffix('\n').unwrap_or(url);
    let url = url.strip_suffix('\r').unwrap_or(url);

    let (host, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            if !["https", "http", "ssh", "git"]
                .iter()
                .any(|known| scheme.eq_ignore_ascii_case(known))
            {
                return None;
            }
            let (authority, path) = rest.split_once('/')?;
            let host = without_user(authority);
            let host = match host.rsplit_once(':') {
                Some((host, port))
                    if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    host
                }
                _ => host,
            };
            (host, path)
        }
        // `[user@]host:path`, with the colon before any slash.
        None => {
            let (authority, path) = url.split_once(':')?;
            let host = without_user(authority);
            // `x/y:z`, `C:/x/repo` and `file:/x/repo` are local paths.
            if authority.contains('/') || host.len() < 2 || host.eq_ignore_ascii_case("file") {
                return None;
            }
            (host, path)
        }
    };

    let host = host.to_ascii_lowercase();
    let host = match host.as_str() {
        "ssh.github.com" | "www.github.com" => "github.com",
        other => other,
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);

    let repository = format!("{host}/{path}");
    is_accepted(&repository).then_some(repository)
}

/// Everything after the last `@`: a user name or token may hold one itself.
fn without_user(authority: &str) -> &str {
    authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
}

/// The grammar of `repository` in the gateway's `/v1/cc/session`, which
/// refuses everything else: a host without port, and two or more segments.
fn is_accepted(repository: &str) -> bool {
    let only = |part: &str, extra: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    let Some((host, path)) = repository.split_once('/') else {
        return false;
    };
    repository.len() <= MAX_REPOSITORY_BYTES
        && only(host, ".-")
        && path.contains('/')
        && path
            .split('/')
            .all(|segment| only(segment, "._-~+") && segment != "." && segment != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ("https://github.com/o/._-~+", "github.com/o/._-~+"),
            // Other hosts keep their name and every segment.
            ("https://gitlab.com/a/b/c.git", "gitlab.com/a/b/c"),
            ("git@gitlab.com:o/r.git", "gitlab.com/o/r"),
            ("git@github-work:o/r.git", "github-work/o/r"),
            (
                "https://github.com.example.org/o/r",
                "github.com.example.org/o/r",
            ),
        ] {
            assert_eq!(parse_origin(url).as_deref(), Some(repository), "{url:?}");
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
            assert_eq!(parse_origin(url), None, "{url:?}");
        }
    }

    #[test]
    fn the_size_limit_is_that_of_the_gateway() {
        let of_len = |len: usize| {
            let name = "r".repeat(len - "github.com/o/".len());
            parse_origin(&format!("git@github.com:o/{name}.git"))
        };
        assert_eq!(of_len(500).map(|r| r.len()), Some(500));
        assert_eq!(of_len(501), None);
    }
}

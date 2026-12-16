//! `mx cc-plugin session` end to end: the real binary, real git repositories in
//! a tempdir, and wiremock standing in for the gateway.
//!
//! What matters here is what leaves the machine (the request) and what reaches
//! Claude Code (stdout), so the assertions are on exact bytes of both. Every
//! run has a cleared environment, a temporary `HOME` and its own config file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as StdCommand, Output, Stdio};
use std::time::{Duration, Instant};

use assert_cmd::Command;
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use mx_lib::test_support::StubBin;

const NONE: &str = r#"{"repository":"none"}"#;
const O_R: &str = r#"{"repository":"github.com/o/r"}"#;
const BLOCK: &str = "<system-reminder>\nrules: \u{2014} \u{43f}\u{440}\n</system-reminder>\n";

struct Sandbox {
    root: tempfile::TempDir,
}

impl Sandbox {
    fn new() -> Self {
        let root = tempfile::tempdir().expect("tempdir");
        fs::create_dir(root.path().join("home")).unwrap();
        fs::create_dir(root.path().join("mx")).unwrap();
        fs::write(
            root.path().join("mx/cc-plugin.json"),
            r#"{"api_key":"uny_gw_made_up","base_url":"http://127.0.0.1:1"}"#,
        )
        .unwrap();
        Self { root }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.root.path().join(rel)
    }

    fn dir(&self, rel: &str) -> PathBuf {
        let dir = self.path(rel);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(&self, dir: &Path, args: &[&str]) {
        let out = StdCommand::new("git")
            .args(args)
            .current_dir(dir)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.path("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.com")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.com")
            .stdin(Stdio::null())
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A repository at `rel`, with `origin` set when one is given.
    fn repo(&self, rel: &str, origin: Option<&str>) -> PathBuf {
        let dir = self.dir(rel);
        self.git(&dir, &["init", "-q"]);
        if let Some(url) = origin {
            self.git(&dir, &["remote", "add", "origin", url]);
        }
        dir
    }

    /// `mx cc-plugin session` against `base_url`, run from a directory that is
    /// not a repository, so only the payload's `cwd` can identify one.
    fn mx(&self, base_url: &str) -> Command {
        let mut cmd = Command::cargo_bin("mx").expect("mx binary built");
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.path("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("MX_NO_UPDATE_CHECK", "1")
            .env("TERM", "dumb")
            .current_dir(self.path("home"))
            .args(["cc-plugin", "session", "--config"])
            .arg(self.path("mx/cc-plugin.json"))
            .args(["--base-url", base_url]);
        cmd
    }

    fn run_in(&self, server: &MockServer, cwd: &Path) -> Output {
        ok(self.mx(&server.uri()).write_stdin(payload(cwd)))
    }
}

/// The hook's payload, as Claude Code writes it.
fn payload(cwd: &Path) -> String {
    json!({"session_id": "s-1", "hook_event_name": "SessionStart", "cwd": cwd}).to_string()
}

/// Every run of the hook must exit 0.
fn ok(cmd: &mut Command) -> Output {
    let out = cmd.output().expect("run mx");
    assert!(out.status.success(), "exit {:?}: {}", out.status, err(&out));
    out
}

fn err(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn empty_answer(outcome: &str, attached: u64, omitted: [u64; 4]) -> Value {
    json!({
        "blueprints": [],
        "estimated_tokens_total": 0,
        "system_reminder_block": "",
        "selection": {
            "repository": outcome,
            "attached": attached,
            "omitted": {
                "other_repository": omitted[0],
                "no_repository_link": omitted[1],
                "no_content": omitted[2],
                "no_room": omitted[3],
            }
        }
    })
}

async fn gateway(answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/cc/session"))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
}

/// A gateway that sends the block of one blueprint and, like the one before
/// this change, no `selection`.
async fn old_gateway() -> MockServer {
    gateway(ResponseTemplate::new(200).set_body_json(json!({
        "blueprints": [{"id": "b-1", "name": "x", "text": "y", "estimated_tokens": 7}],
        "estimated_tokens_total": 7,
        "system_reminder_block": BLOCK,
    })))
    .await
}

/// Bodies received so far, oldest first.
async fn bodies(server: &MockServer) -> Vec<String> {
    let requests = server.received_requests().await.expect("recording is on");
    requests
        .into_iter()
        .map(|r| String::from_utf8(r.body).unwrap())
        .collect()
}

async fn last_body(server: &MockServer) -> String {
    bodies(server).await.pop().expect("a request was sent")
}

#[tokio::test(flavor = "multi_thread")]
async fn the_repository_of_the_session_directory_is_sent() {
    let sb = Sandbox::new();
    let server = old_gateway().await;

    let root = sb.repo("work/main", Some("git@github.com:o/r.git"));
    sb.git(&root, &["commit", "-q", "--allow-empty", "-m", "c"]);
    sb.git(&root, &["worktree", "add", "-q", "../linked"]);
    let sub = sb.dir("work/main/a/b");
    for dir in [&root, &sub, &sb.path("work/linked")] {
        sb.run_in(&server, dir);
        assert_eq!(last_body(&server).await, O_R, "{}", dir.display());
    }

    // A submodule is its own repository.
    let library = sb.repo("library", None);
    sb.git(&library, &["commit", "-q", "--allow-empty", "-m", "c"]);
    sb.git(
        &root,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            library.to_str().unwrap(),
            "vendored",
        ],
    );
    let vendored = root.join("vendored");
    sb.git(
        &vendored,
        &["remote", "set-url", "origin", "https://github.com/o/lib"],
    );
    sb.run_in(&server, &vendored);
    assert_eq!(
        last_body(&server).await,
        r#"{"repository":"github.com/o/lib"}"#
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn inherited_git_variables_do_not_choose_the_repository() {
    let sb = Sandbox::new();
    let server = old_gateway().await;
    let here = sb.repo("here", Some("https://github.com/o/r"));
    let other = sb.repo("other", Some("https://github.com/x/other"));
    let plain = sb.dir("plain");

    for (dir, body) in [(&here, O_R), (&plain, NONE)] {
        ok(sb
            .mx(&server.uri())
            .env("GIT_DIR", other.join(".git"))
            .env("GIT_WORK_TREE", &other)
            .env("GIT_COMMON_DIR", other.join(".git"))
            .write_stdin(payload(dir)));
        assert_eq!(last_body(&server).await, body, "{}", dir.display());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_cwd_the_process_directory_is_used() {
    let sb = Sandbox::new();
    let server = old_gateway().await;
    let here = sb.repo("here", Some("https://github.com/o/r"));

    for stdin in ["", "not json", "{}", r#"{"session_id":"s-1"}"#, "[]"] {
        ok(sb.mx(&server.uri()).current_dir(&here).write_stdin(stdin));
        assert_eq!(last_body(&server).await, O_R, "{stdin:?}");
    }
    // A `cwd` that is there but cannot be used never falls back to it.
    let missing = payload(&sb.path("missing"));
    for stdin in [
        missing.as_str(),
        r#"{"cwd":""}"#,
        r#"{"cwd":5}"#,
        r#"{"cwd":null}"#,
    ] {
        ok(sb.mx(&server.uri()).current_dir(&here).write_stdin(stdin));
        assert_eq!(last_body(&server).await, NONE, "{stdin:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn each_form_of_origin_gives_its_exact_body() {
    let sb = Sandbox::new();
    let server = old_gateway().await;
    let repo = sb.repo("repo", Some("placeholder"));

    let hosted = [
        ("https://github.com/o/r", "github.com/o/r"),
        ("https://github.com/o/r.git", "github.com/o/r"),
        ("https://github.com/o/r/", "github.com/o/r"),
        (
            "https://made-up:secret@github.com/o/r.git",
            "github.com/o/r",
        ),
        ("https://GitHub.COM/o/r", "github.com/o/r"),
        ("ssh://git@github.com/o/r.git", "github.com/o/r"),
        ("ssh://git@ssh.github.com:443/o/r.git", "github.com/o/r"),
        ("git@github.com:o/r.git", "github.com/o/r"),
    ];
    for (url, repository) in hosted {
        sb.git(&repo, &["remote", "set-url", "origin", url]);
        sb.run_in(&server, &repo);
        assert_eq!(
            last_body(&server).await,
            format!(r#"{{"repository":"{repository}"}}"#),
            "{url}"
        );
    }

    let unusable = [
        "/Users/x/repo",
        "../x/repo",
        "x/repo",
        "file:///x/repo",
        "file:/Users/x/repo",
        "C:\\x\\repo",
        "C:/x/repo",
        "ext::sh -c x/repo",
        "https://github.com/o/r?token=secret",
        "https://github.com/o",
        "https://github.com/o/r/x",
        "https://[::1]/o/r",
        "https://gitlab.com/a/b/c.git",
        "git@gitlab.com:o/r.git",
    ];
    for url in unusable {
        sb.git(&repo, &["remote", "set-url", "origin", url]);
        sb.run_in(&server, &repo);
        assert_eq!(last_body(&server).await, NONE, "{url}");
    }

    // git resolves its own short forms first.
    sb.git(&repo, &["remote", "set-url", "origin", "gh:o/r"]);
    sb.git(
        &repo,
        &["config", "url.https://github.com/.insteadOf", "gh:"],
    );
    sb.run_in(&server, &repo);
    assert_eq!(last_body(&server).await, O_R);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_directory_without_a_usable_origin_is_sent_as_none() {
    let sb = Sandbox::new();
    let server = gateway(ResponseTemplate::new(200).set_body_json(empty_answer(
        "not_identified",
        4,
        [0; 4],
    )))
    .await;

    let upstream = sb.repo("upstream", None);
    sb.git(
        &upstream,
        &["remote", "add", "upstream", "https://github.com/o/r"],
    );
    let pushurl = sb.repo("pushurl", None);
    sb.git(
        &pushurl,
        &["config", "remote.origin.pushurl", "https://github.com/o/r"],
    );
    let broken = sb.dir("broken");
    fs::write(broken.join(".git"), "gitdir: /nonexistent\n").unwrap();

    for dir in [
        sb.dir("plain"),
        sb.repo("no-remote", None),
        upstream,
        pushurl,
        broken,
        sb.path("missing"),
    ] {
        let out = sb.run_in(&server, &dir);
        assert_eq!(last_body(&server).await, NONE, "{}", dir.display());
        assert!(out.stdout.is_empty(), "{}", dir.display());
        let stderr = err(&out);
        assert_eq!(stderr.lines().count(), 1, "{stderr}");
        assert!(
            stderr.starts_with(
                "mx cc-plugin session: no Unyform context: this directory has no usable `origin` remote ("
            ),
            "{stderr}"
        );
    }
    assert!(!sb.path("mx/sessions").exists(), "nothing to audit");
}

/// The path on such a host is often a directory of a user's home.
#[tokio::test(flavor = "multi_thread")]
async fn a_remote_on_another_host_is_neither_sent_nor_printed() {
    let sb = Sandbox::new();
    let server = gateway(ResponseTemplate::new(200).set_body_json(empty_answer(
        "not_identified",
        4,
        [0; 4],
    )))
    .await;
    let repo = sb.repo("repo", Some("placeholder"));
    for url in [
        "git@canary.example:/home/alice/r.git",
        "canary.example:~alice/r.git",
        "alice@canary.example:/Users/alice/code/r",
        "ssh://git@canary.example/home/alice/r.git",
        "ssh://canary.example/~alice/r",
        "https://canary.example/alice/r",
    ] {
        sb.git(&repo, &["remote", "set-url", "origin", url]);
        let out = sb.run_in(&server, &repo);
        assert_eq!(last_body(&server).await, NONE, "{url}");
        assert!(out.stdout.is_empty());
        assert_eq!(
            err(&out),
            "mx cc-plugin session: no Unyform context: this directory has no usable `origin` remote (origin is not on github.com)\n",
            "{url}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_block_is_explained_in_one_stderr_line() {
    let sb = Sandbox::new();
    let repo = sb.repo("repo", Some("https://made-up:canary-token@github.com/o/r"));

    for (answer, reason) in [
        (
            empty_answer("unmatched", 4, [3, 1, 0, 0]),
            "none of the 4 attached blueprints is linked to this repository (3 belong to other repositories, 1 has no known repository)",
        ),
        (
            empty_answer("unmatched", 0, [0; 4]),
            "no blueprints are attached",
        ),
        (
            empty_answer("unusable", 4, [0; 4]),
            "the gateway did not accept the repository name",
        ),
        (
            empty_answer("matched", 4, [3, 0, 1, 0]),
            "the linked blueprint has no usable content",
        ),
    ] {
        let server = gateway(ResponseTemplate::new(200).set_body_json(answer)).await;
        let out = sb.run_in(&server, &repo);
        assert!(out.stdout.is_empty());
        assert_eq!(
            err(&out),
            format!("mx cc-plugin session: no Unyform context for github.com/o/r: {reason}\n")
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gateway_without_selection_works_as_before() {
    let sb = Sandbox::new();
    let server = old_gateway().await;
    let out = sb.run_in(&server, &sb.dir("plain"));

    assert_eq!(out.stdout, BLOCK.as_bytes());
    assert_eq!(err(&out), "");
    let state: Value =
        serde_json::from_str(&fs::read_to_string(sb.path("mx/sessions/s-1.json")).unwrap())
            .unwrap();
    assert_eq!(state["blueprint_ids"], json!(["b-1"]));
    assert_eq!(state["blueprint_tokens"], 7);
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_but_the_repository_leaves_the_machine() {
    let sb = Sandbox::new();
    let server = old_gateway().await;
    for origin in [
        "https://canary-user:canary-token@github.com/o/r.git",
        "https://canary-user:canary-token@github.com/o/r.git?canary-query=1",
        "/canary-path/o/r",
    ] {
        let repo = sb.dir("canary-cwd");
        let _ = fs::remove_dir_all(repo.join(".git"));
        sb.repo("canary-cwd", Some(origin));
        sb.git(&repo, &["checkout", "-q", "-b", "canary-branch"]);
        sb.git(
            &repo,
            &["commit", "-q", "--allow-empty", "-m", "canary-commit"],
        );
        let stdin = json!({
            "session_id": "canary-session",
            "transcript_path": "/canary-transcript",
            "cwd": repo,
            "prompt": "canary-prompt",
            "source": "canary-source",
        });
        let out = ok(sb
            .mx(&server.uri())
            .env("RUST_LOG", "trace")
            .env("USER", "canary-login")
            .write_stdin(stdin.to_string()));
        assert!(!String::from_utf8_lossy(&out.stdout).contains("canary"));
        let stderr = err(&out);
        for secret in ["canary-user", "canary-token", "canary-query"] {
            assert!(!stderr.contains(secret), "{secret} is on stderr");
        }
    }

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    for (request, body) in requests.iter().zip([O_R, NONE, NONE]) {
        assert_eq!(request.body, body.as_bytes());
        assert_eq!(request.url.path(), "/v1/cc/session");
        assert_eq!(request.url.query(), None);
        let whole = format!("{} {:?}", request.url, request.headers);
        assert!(!whole.contains("canary"), "{whole}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn stdout_is_the_block_whatever_the_log_level() {
    let sb = Sandbox::new();
    let repo = sb.repo("repo", Some("https://github.com/o/r"));
    let server = old_gateway().await;
    let empty = gateway(ResponseTemplate::new(200).set_body_json(empty_answer(
        "unmatched",
        1,
        [1, 0, 0, 0],
    )))
    .await;

    for level in ["debug", "trace"] {
        for (server, stdout) in [(&server, BLOCK), (&empty, "")] {
            let out = ok(sb
                .mx(&server.uri())
                .env("RUST_LOG", level)
                .write_stdin(payload(&repo)));
            assert_eq!(String::from_utf8_lossy(&out.stdout), stdout, "{level}");
            assert!(err(&out).contains("DEBUG"), "the log goes to stderr");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn gateway_errors_leave_stdout_empty() {
    let sb = Sandbox::new();
    let repo = sb.repo("repo", Some("https://github.com/o/r"));
    for answer in [
        ResponseTemplate::new(401).set_body_string("no"),
        ResponseTemplate::new(500).set_body_string("no"),
        ResponseTemplate::new(200).set_body_string("not json"),
        ResponseTemplate::new(200).set_body_string("[]"),
    ] {
        let server = gateway(answer).await;
        let out = sb.run_in(&server, &repo);
        assert!(out.stdout.is_empty());
        assert!(err(&out).contains("skipping blueprint injection"));
        assert_eq!(last_body(&server).await, O_R);
    }
    // Nothing listens there.
    let out = ok(sb.mx("http://127.0.0.1:1").write_stdin(payload(&repo)));
    assert!(out.stdout.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_git_still_sends_the_request() {
    let sb = Sandbox::new();
    let server = gateway(ResponseTemplate::new(200).set_body_json(empty_answer(
        "not_identified",
        1,
        [0; 4],
    )))
    .await;
    let repo = sb.repo("repo", Some("https://github.com/o/r"));
    let out = ok(sb
        .mx(&server.uri())
        .env("PATH", sb.dir("empty-bin"))
        .write_stdin(payload(&repo)));
    assert_eq!(last_body(&server).await, NONE);
    assert!(out.stdout.is_empty());
    assert!(
        err(&out).contains("(git could not be started)"),
        "{}",
        err(&out)
    );
}

/// A `git` that never answers in time.
#[cfg(unix)]
fn hanging_git() -> StubBin {
    use std::os::unix::fs::PermissionsExt;
    let stub = StubBin::new();
    let git = stub.dir().join("git");
    fs::write(&git, "#!/bin/sh\nexec sleep 30\n").unwrap();
    fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
    stub
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_hanging_git_and_a_hanging_gateway_do_not_hang_the_hook() {
    let sb = Sandbox::new();
    let server = gateway(ResponseTemplate::new(200).set_body_json(empty_answer(
        "not_identified",
        1,
        [0; 4],
    )))
    .await;
    let repo = sb.repo("repo", Some("https://github.com/o/r"));
    let stub = hanging_git();
    // The system's first look at a new binary is not part of the hook's time.
    ok(Command::cargo_bin("mx").unwrap().arg("--version"));

    let out = ok(sb
        .mx(&server.uri())
        .env("PATH", stub.path_env())
        .write_stdin(payload(&repo)));
    assert_eq!(last_body(&server).await, NONE);
    assert!(
        err(&out).contains("(git did not answer within 1 second)"),
        "{}",
        err(&out)
    );

    // Connections are taken by the system's backlog and never answered.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_url = format!("http://{}", silent.local_addr().unwrap());
    for path_env in [
        std::env::var("PATH").unwrap(), // only the gateway hangs
        stub.path_env(),                // both do
    ] {
        let started = Instant::now();
        let out = ok(sb
            .mx(&silent_url)
            .env("PATH", path_env)
            .write_stdin(payload(&repo)));
        let elapsed = started.elapsed();
        // At most 1 s for git and 3 s for the gateway; the rest is room for a
        // loaded CI runner.
        assert!(elapsed < Duration::from_secs(8), "{elapsed:?}");
        assert!(out.stdout.is_empty());
    }
}

/// Otherwise every session start would leave one more process behind.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_hanging_git_does_not_outlive_the_hook() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new();
    let server = old_gateway().await;
    let stub = StubBin::new();
    let git = stub.dir().join("git");
    let pid_file = sb.path("git.pid");
    // `exec` keeps the process id, so the recorded one is that of `sleep`.
    fs::write(
        &git,
        format!(
            "#!/bin/sh\necho $$ > '{}'\nexec sleep 20\n",
            pid_file.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();

    ok(sb
        .mx(&server.uri())
        .env("PATH", stub.path_env())
        .write_stdin(payload(&sb.dir("plain"))));
    assert_eq!(last_body(&server).await, NONE);

    let pid = fs::read_to_string(&pid_file).expect("the stub ran");
    let is_running = || {
        StdCommand::new("kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .expect("run kill")
            .success()
    };
    let deadline = Instant::now() + Duration::from_secs(3);
    while is_running() {
        assert!(Instant::now() < deadline, "git {pid} is still running");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn git_is_not_run_without_a_config() {
    let sb = Sandbox::new();
    fs::remove_file(sb.path("mx/cc-plugin.json")).unwrap();
    let stub = StubBin::new();
    stub.stub("git", 0, "https://github.com/o/r");
    let out = ok(sb
        .mx("http://127.0.0.1:1")
        .env("PATH", stub.path_env())
        .write_stdin("{}"));
    assert!(out.stdout.is_empty());
    assert!(err(&out).contains("no auth config"));
    assert!(stub.invocations("git").is_empty());
}

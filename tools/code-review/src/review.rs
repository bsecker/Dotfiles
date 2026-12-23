// AI generated file, delete comment if you can vouch for the code
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    os::unix::{ffi::OsStringExt, fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Added,
    Modified,
    Removed,
    Renamed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiffStyle {
    #[default]
    Foreground,
    SyntaxBackground,
}

#[derive(Debug)]
pub struct File {
    pub path: PathBuf,
    pub origin: Option<PathBuf>,
    pub status: Status,
    untracked: bool,
    shadow: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub url: String,
    pub state: String,
    pub is_draft: bool,
    pub author: Option<Author>,
    pub base_ref_name: String,
    pub base_ref_oid: String,
    pub head_ref_name: String,
    #[serde(default)]
    pub head_ref_oid: String,
}

#[derive(Clone, Deserialize)]
pub struct Author {
    pub login: String,
}

#[derive(Debug)]
pub(crate) struct NoAssociatedPr;

impl std::fmt::Display for NoAssociatedPr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No associated PR")
    }
}

impl std::error::Error for NoAssociatedPr {}

pub struct Review {
    root: PathBuf,
    from: String,
    to: Option<String>,
    stack_member: bool,
    shadow_index: Option<tempfile::TempDir>,
    pub scope: String,
    pub files: Vec<File>,
    pub pr: Result<PullRequest>,
    pub diff_error: Option<String>,
}

#[derive(Deserialize)]
pub struct StackMember {
    pub number: u64,
    head: StackHead,
}

#[derive(Deserialize)]
struct StackHead {
    #[serde(rename = "ref")]
    branch: String,
}

impl StackMember {
    pub fn branch(&self) -> &str {
        &self.head.branch
    }
}

#[derive(Deserialize)]
pub struct Stack {
    #[serde(skip)]
    repository_url: String,
    #[serde(rename = "pull_requests")]
    pub members: Vec<StackMember>,
}

impl Stack {
    pub(crate) fn row_for_url(&self, url: &str) -> Option<usize> {
        let (repository, number) = url.rsplit_once("/pull/")?;
        if !self.repository_url.eq_ignore_ascii_case(repository) {
            return None;
        }
        let number = number.parse::<u64>().ok()?;
        self.members
            .iter()
            .position(|member| member.number == number)
            .map(|index| index + 1)
    }
}

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .arg("--literal-pathspecs")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "")
        .env("GCM_INTERACTIVE", "never")
        .env("SSH_ASKPASS_REQUIRE", "never");
    // SAFETY: detach_git_terminal only uses raw terminal operations and reads errno.
    unsafe {
        cmd.pre_exec(detach_git_terminal);
    }
    cmd
}

fn detach_git_terminal() -> io::Result<()> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: The path is NUL-terminated, and TIOCNOTTY takes no third argument.
        unsafe {
            let tty = libc::open(
                c"/dev/tty".as_ptr(),
                libc::O_RDONLY | libc::O_NOCTTY | libc::O_CLOEXEC,
            );
            if tty >= 0 {
                // Detach the TTY without leaving the foreground signal group.
                let detached = libc::ioctl(tty, libc::TIOCNOTTY) == 0;
                libc::close(tty);
                if detached {
                    return Ok(());
                }
            } else if matches!(
                io::Error::last_os_error().raw_os_error(),
                Some(libc::ENXIO | libc::ENOENT | libc::ENODEV)
            ) {
                return Ok(());
            }
        }
    }
    // SAFETY: setsid is async-signal-safe and takes no arguments.
    if unsafe { libc::setsid() } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn offline_git(root: &Path) -> Command {
    let mut cmd = git(root);
    cmd.env("GIT_NO_LAZY_FETCH", "1");
    cmd
}

fn checked(output: Output, program: &str) -> Result<Vec<u8>> {
    if !output.status.success() {
        bail!(
            "{program}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output.stdout)
}

fn git_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    git_output(git(root), args)
}

fn git_output(mut cmd: Command, args: &[&str]) -> Result<Vec<u8>> {
    checked(cmd.args(args).output().context("Run git")?, "git")
}

fn git_string(root: &Path, args: &[&str]) -> Result<String> {
    git_text(git(root), args)
}

fn git_text(cmd: Command, args: &[&str]) -> Result<String> {
    Ok(String::from_utf8(git_output(cmd, args)?)?
        .trim_end()
        .to_owned())
}

fn commit(root: &Path, rev: &str) -> Result<String> {
    resolve_commit(git(root), rev)
}

fn resolve_commit(cmd: Command, rev: &str) -> Result<String> {
    git_text(
        cmd,
        &[
            "rev-parse",
            "--verify",
            "--end-of-options",
            &format!("{rev}^{{commit}}"),
        ],
    )
}

fn gh(root: &Path) -> Command {
    let mut cmd = Command::new("gh");
    cmd.current_dir(root).env("GH_PROMPT_DISABLED", "1");
    cmd
}

fn local_pr(root: &Path) -> Result<PullRequest> {
    let head = git(root)
        .args(["symbolic-ref", "--quiet", "HEAD"])
        .output()
        .context("Check whether HEAD is on a branch")?;
    if head.status.code() == Some(1) {
        return Err(NoAssociatedPr.into());
    }
    checked(head, "git symbolic-ref HEAD")?;
    github_pr(gh(root), None)
}

fn github_pr(mut cmd: Command, url: Option<&str>) -> Result<PullRequest> {
    let output = cmd.args(["pr", "view"])
        .args(url)
        .args(["--json", "number,title,body,url,state,isDraft,author,baseRefName,baseRefOid,headRefName,headRefOid"])
        .output()
        .context("Run gh (install GitHub CLI to show PR details)")?;
    if url.is_none() && output.status.code() == Some(1) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let diagnostic = stderr.trim();
        if diagnostic == "no pull requests found"
            || diagnostic
                .strip_prefix("no pull requests found for branch \"")
                .is_some_and(|branch| branch.ends_with('"') && !branch.contains('\n'))
        {
            return Err(NoAssociatedPr.into());
        }
    }
    serde_json::from_slice(&checked(output, "gh")?).context("Read GitHub PR details")
}

fn github_stack(mut cmd: Command, url: &str, pr_number: u64) -> Result<Option<Stack>> {
    let (repository_url, number) = url.rsplit_once("/pull/").context("Invalid GitHub PR URL")?;
    let (host, repository) = repository_url
        .strip_prefix("https://")
        .and_then(|url| url.split_once('/'))
        .context("Invalid GitHub repository URL")?;
    if number.parse::<u64>().ok() != Some(pr_number) || repository.split('/').count() != 2 {
        bail!("Invalid GitHub PR URL");
    }
    let output = cmd
        .args([
            "api",
            "--hostname",
            host,
            "--method",
            "GET",
            "-H",
            "X-GitHub-Api-Version: 2026-03-10",
        ])
        .arg(format!("repos/{repository}/stacks"))
        .arg("-f")
        .arg(format!("pull_request={number}"))
        .output()
        .context("Run gh to find the GitHub stack")?;
    let mut stacks: Vec<Stack> = serde_json::from_slice(&checked(output, "gh api")?)
        .context("Read GitHub stack membership")?;
    match stacks.len() {
        0 => Ok(None),
        1 => {
            let mut stack = stacks.remove(0);
            if !stack
                .members
                .iter()
                .any(|member| member.number == pr_number)
            {
                bail!("GitHub stack does not contain PR #{pr_number}");
            }
            stack.repository_url = repository_url.to_owned();
            Ok(Some(stack))
        }
        _ => bail!("GitHub returned multiple stacks for PR #{pr_number}"),
    }
}

fn comparison_base(
    root: &Path,
    override_base: Option<&str>,
    pr: Option<&PullRequest>,
) -> Result<(String, String)> {
    if let Some(base) = override_base {
        return Ok((
            base.to_owned(),
            commit(root, base).with_context(|| format!("Cannot resolve --base {base}"))?,
        ));
    }
    if let Some(pr) = pr {
        for base in [
            pr.base_ref_oid.clone(),
            format!("refs/remotes/origin/{}", pr.base_ref_name),
            format!("refs/heads/{}", pr.base_ref_name),
        ] {
            if let Ok(oid) = commit(root, &base) {
                return Ok((pr.base_ref_name.clone(), oid));
            }
        }
        bail!(
            "PR base '{}' is not available locally; fetch it or pass --base",
            pr.base_ref_name
        );
    }
    let default = git_string(
        root,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
    )
    .ok();
    default
        .iter()
        .map(String::as_str)
        .chain(["origin/main", "origin/master", "main", "master"])
        .find_map(|base| commit(root, base).ok().map(|oid| (base.to_owned(), oid)))
        .ok_or_else(|| anyhow!("Cannot resolve a default branch; pass --base <ref>"))
}

fn path_from_bytes(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes.to_vec()))
}

fn nul_fields(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(|&byte| byte == 0)
        .filter(|field| !field.is_empty())
}

fn diff_args(cmd: &mut Command, from: &str, to: Option<&str>) {
    cmd.args(["diff", "--find-renames", "--ignore-submodules=none", from]);
    cmd.args(to);
}

fn removed_then_untracked(root: &Path, from: &str, path: &Path) -> Result<bool> {
    let tree = checked(
        git(root)
            .args(["ls-tree", "-z", from, "--"])
            .arg(path)
            .output()?,
        "git ls-tree",
    )?;
    let header = tree.split(|&byte| byte == b'\t').next().unwrap_or_default();
    let mut fields = header.split(|&byte| byte == b' ');
    let mode = fields.next().unwrap_or_default();
    let old_oid = fields.nth(1).unwrap_or_default();
    let metadata = root.join(path).symlink_metadata()?;
    if metadata.is_symlink() {
        return Ok(mode != b"120000"
            || blob(root, from, path)?
                != fs::read_link(root.join(path))?.into_os_string().into_vec());
    }
    if !metadata.is_file() {
        return Ok(true);
    }
    let new_oid = checked(
        git(root).arg("hash-object").arg("--").arg(path).output()?,
        "git hash-object",
    )?;
    let filemode = !matches!(
        git_string(root, &["config", "--bool", "core.filemode"]).as_deref(),
        Ok("false")
    );
    let executable = metadata.permissions().mode() & 0o100 != 0;
    Ok(new_oid.strip_suffix(b"\n").unwrap_or(&new_oid) != old_oid
        || !matches!(mode, b"100644" | b"100755")
        || (filemode && executable != (mode == b"100755")))
}

fn blob(root: &Path, from: &str, path: &Path) -> Result<Vec<u8>> {
    let mut object = OsString::from(format!("{from}:"));
    object.push(path);
    checked(
        git(root).args(["cat-file", "blob"]).arg(object).output()?,
        "git cat-file",
    )
}

fn tracked_files(
    mut cmd: Command,
    from: &str,
    to: Option<&str>,
    index: Option<&Path>,
) -> Result<BTreeMap<PathBuf, File>> {
    if let Some(index) = index {
        cmd.env("GIT_INDEX_FILE", index);
    }
    diff_args(&mut cmd, from, to);
    let names = checked(
        cmd.args(["--name-status", "--no-ext-diff", "-z", "--"])
            .output()?,
        "git diff",
    )?;
    let mut fields = nul_fields(&names);
    let mut result = BTreeMap::new();
    while let Some(kind) = fields.next() {
        let first = path_from_bytes(fields.next().context("Missing path in git diff")?);
        let status = match kind {
            b"A" => Status::Added,
            b"D" => Status::Removed,
            [b'R', ..] => Status::Renamed,
            _ => Status::Modified,
        };
        let (path, origin) = if status == Status::Renamed {
            (
                path_from_bytes(fields.next().context("Missing rename destination")?),
                Some(first),
            )
        } else {
            (first, None)
        };
        result.insert(
            path.clone(),
            File {
                path,
                origin,
                status,
                untracked: false,
                shadow: index.is_some(),
            },
        );
    }
    Ok(result)
}

fn shadow_index(root: &Path, untracked: &[u8]) -> Result<tempfile::TempDir> {
    let scratch = tempfile::tempdir()?;
    let raw = git_bytes(
        root,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    )?;
    let real = path_from_bytes(raw.strip_suffix(b"\n").unwrap_or(&raw));
    let index = scratch.path().join("index");
    fs::copy(real, &index).context("Copy Git index for rename detection")?;
    let paths = scratch.path().join("paths");
    fs::write(&paths, untracked)?;
    checked(
        git(root)
            .env("GIT_INDEX_FILE", &index)
            .args([
                "add",
                "--intent-to-add",
                "--pathspec-file-nul",
                "--pathspec-from-file",
            ])
            .arg(paths)
            .output()?,
        "Git intent-to-add in temporary index",
    )?;
    Ok(scratch)
}

fn files(
    root: &Path,
    from: &str,
    to: Option<&str>,
) -> Result<(Vec<File>, Option<tempfile::TempDir>)> {
    let mut result = tracked_files(git(root), from, to, None)?;
    if to.is_some() {
        return Ok((result.into_values().collect(), None));
    }
    let untracked = git_bytes(root, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in nul_fields(&untracked).map(path_from_bytes) {
        let status = match result.get(&path).map(|file| file.status) {
            Some(Status::Removed) if removed_then_untracked(root, from, &path)? => Status::Modified,
            Some(Status::Removed) => {
                result.remove(&path);
                continue;
            }
            Some(_) => continue,
            None => Status::Added,
        };
        result.insert(
            path.clone(),
            File {
                path,
                origin: None,
                status,
                untracked: true,
                shadow: false,
            },
        );
    }

    let candidates = result.values().any(|f| f.status == Status::Removed)
        && result
            .values()
            .any(|f| f.untracked && f.status == Status::Added);
    let mut shadow = None;
    if candidates
        && let Ok(index) = shadow_index(root, &untracked)
        && let Ok(pairs) = tracked_files(git(root), from, None, Some(&index.path().join("index")))
    {
        for (path, file) in pairs {
            if let Some(origin) = &file.origin
                && result
                    .get(origin)
                    .is_some_and(|f| f.status == Status::Removed)
                && result
                    .get(&path)
                    .is_some_and(|f| f.untracked && f.status == Status::Added)
            {
                result.remove(origin);
                result.insert(path, file);
            }
        }
        if result.values().any(|file| file.shadow) {
            shadow = Some(index);
        }
    }
    Ok((result.into_values().collect(), shadow))
}

fn settings(cmd: &mut Command, width: u16, style: DiffStyle) -> &mut Command {
    match style {
        DiffStyle::Foreground => cmd.env_remove("DFT_CHANGE_STYLE"),
        DiffStyle::SyntaxBackground => cmd
            .env("DFT_CHANGE_STYLE", "background")
            .env("DFT_SYNTAX_HIGHLIGHT", "on"),
    };
    cmd.env("DFT_COLOR", "always")
        .env("DFT_BACKGROUND", "dark")
        .env(
            "DFT_DISPLAY",
            if width >= 90 {
                "side-by-side"
            } else {
                "inline"
            },
        )
        .env("DFT_WIDTH", width.max(20).to_string())
        .env("DFT_SKIP_UNCHANGED", "false")
        .env("DFT_EXIT_CODE", "false")
}

impl Review {
    pub fn load(cwd: &Path, override_base: Option<&str>) -> Result<Self> {
        let raw =
            git_bytes(cwd, &["rev-parse", "--show-toplevel"]).context("Open a Git working tree")?;
        let root = path_from_bytes(raw.strip_suffix(b"\n").unwrap_or(&raw));
        let pr = local_pr(&root);
        Self::for_root(root, override_base, pr)
    }

    pub fn stack_lookup(&self) -> impl FnOnce() -> Result<Option<Stack>> + Send + use<> {
        let cmd = gh(&self.root);
        let pr = self
            .pr
            .as_ref()
            .map(|pr| (pr.url.clone(), pr.number))
            .map_err(|error| anyhow!("{error:#}"));
        move || {
            let (url, number) = pr?;
            github_stack(cmd, &url, number)
        }
    }

    pub(crate) fn local_refresh(
        &self,
        base: Option<String>,
    ) -> impl FnOnce() -> Result<Self> + Send + use<> {
        let root = self.root.clone();
        let had_pr = self.pr.is_ok();
        move || {
            let review = Self::load(&root, base.as_deref())?;
            if had_pr
                && let Err(error) = &review.pr
                && !error.is::<NoAssociatedPr>()
            {
                bail!("PR lookup failed: {error:#}");
            }
            Ok(review)
        }
    }

    pub(crate) fn stack_refresh(
        &self,
    ) -> impl FnOnce() -> Result<(Option<Stack>, Option<Self>)> + Send + use<> {
        self.stack_refresh_with(gh(&self.root), gh(&self.root))
    }

    fn stack_refresh_with(
        &self,
        api: Command,
        details: Command,
    ) -> impl FnOnce() -> Result<(Option<Stack>, Option<Self>)> + Send + use<> {
        let root = self.root.clone();
        let pr = self.pr.as_ref().ok().map(|pr| (pr.url.clone(), pr.number));
        move || {
            let (url, number) = pr.context("No selected GitHub PR")?;
            let stack = github_stack(api, &url, number)?;
            let review = if stack.is_some() {
                let refreshed = Self::exact_pr(details, &url, number)?;
                Some(Self::pull_request_review(&root, refreshed))
            } else {
                None
            };
            Ok((stack, review))
        }
    }

    pub fn stack_review(&self, stack: &Stack, number: u64) -> Result<Self> {
        self.stack_review_with(stack, number, gh(&self.root))
    }

    fn stack_review_with(&self, stack: &Stack, number: u64, cmd: Command) -> Result<Self> {
        let url = format!("{}/pull/{number}", stack.repository_url);
        Ok(self.for_pull_request(Self::exact_pr(cmd, &url, number)?))
    }

    fn exact_pr(cmd: Command, url: &str, number: u64) -> Result<PullRequest> {
        let pr = github_pr(cmd, Some(url))?;
        if pr.number != number || !pr.url.eq_ignore_ascii_case(url) {
            bail!("GitHub returned unexpected metadata for PR #{number}");
        }
        Ok(pr)
    }

    pub(crate) fn for_pull_request(&self, pr: PullRequest) -> Self {
        Self::pull_request_review(&self.root, pr)
    }

    fn pull_request_review(root: &Path, pr: PullRequest) -> Self {
        let scope = format!("PR #{} vs {}", pr.number, pr.base_ref_name);
        let comparison = (|| {
            let exact = |oid: &str, side: &str, branch: &str| -> Result<String> {
                if let Ok(actual) = resolve_commit(offline_git(root), oid)
                    && actual == oid
                {
                    return Ok(actual);
                }
                bail!(
                    "Missing PR {side} commit {oid} ({branch}). Fetch it from the PR's repository and press r to refresh."
                );
            };
            let head = exact(&pr.head_ref_oid, "head", &pr.head_ref_name)?;
            let base = exact(&pr.base_ref_oid, "base", &pr.base_ref_name)?;
            let from = git_text(offline_git(root), &["merge-base", &base, &head])
                .context("No local PR merge base. Fetch more history and press r to refresh.")?;
            let files = tracked_files(offline_git(root), &from, Some(&head), None)
                .context("Cannot list exact PR changes. If Git objects are missing, fetch them and press r to refresh.")?
                .into_values()
                .collect();
            Ok::<_, anyhow::Error>((from, head, files))
        })();
        let (from, head, files) = match comparison {
            Ok(diff) => diff,
            Err(error) => return Self::unavailable(root.to_path_buf(), scope, None, Ok(pr), error),
        };
        Self {
            root: root.to_path_buf(),
            from,
            to: Some(head),
            stack_member: true,
            shadow_index: None,
            scope,
            files,
            pr: Ok(pr),
            diff_error: None,
        }
    }

    fn unavailable(
        root: PathBuf,
        scope: String,
        to: Option<String>,
        pr: Result<PullRequest>,
        error: anyhow::Error,
    ) -> Self {
        Self {
            root,
            from: String::new(),
            to,
            stack_member: false,
            shadow_index: None,
            scope,
            files: Vec::new(),
            pr,
            diff_error: Some(format!("{error:#}")),
        }
    }

    fn for_root(
        root: PathBuf,
        override_base: Option<&str>,
        pr: Result<PullRequest>,
    ) -> Result<Self> {
        let dirty = !git_bytes(
            &root,
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=normal",
                "--ignore-submodules=none",
            ],
        )?
        .is_empty();
        let head = commit(&root, "HEAD");
        let (scope, from, to) = if dirty {
            let from =
                head.or_else(|_| git_string(&root, &["hash-object", "-t", "tree", "--stdin"]))?;
            ("Working tree vs HEAD".into(), from, None)
        } else {
            let head = head.context("No commits to review")?;
            let comparison =
                comparison_base(&root, override_base, pr.as_ref().ok()).and_then(|(name, base)| {
                    let from = git_string(&root, &["merge-base", &base, &head])
                        .with_context(|| format!("Find common ancestor of {name} and HEAD"))?;
                    Ok((format!("Branch vs {name}"), from))
                });
            match comparison {
                Ok((scope, from)) => (scope, from, Some(head)),
                Err(error) if override_base.is_none() && pr.is_ok() => {
                    return Ok(Self::unavailable(
                        root,
                        "Local review".into(),
                        Some(head),
                        pr,
                        error,
                    ));
                }
                Err(error) => return Err(error),
            }
        };
        let (files, shadow_index) = files(&root, &from, to.as_deref())?;
        Ok(Self {
            root,
            from,
            to,
            stack_member: false,
            shadow_index,
            scope,
            files,
            pr,
            diff_error: None,
        })
    }

    pub(crate) fn can_keep_diff_for(&self, replacement: &Self) -> bool {
        self.diff_error.is_none()
            && (self.stack_member || (self.to.is_some() && self.to == replacement.to))
    }

    pub(crate) fn editable_path(&self, file: &File) -> Result<PathBuf> {
        if self.stack_member {
            let head = resolve_commit(offline_git(&self.root), "HEAD")
                .context("Cannot check the current checkout")?;
            if self.to.as_deref() != Some(head.as_str()) {
                bail!(
                    "This Stack PR is not checked out. Check out its exact head commit to edit files."
                );
            }
        }
        let path = self.root.join(&file.path);
        match path.symlink_metadata() {
            Ok(metadata) if metadata.is_symlink() => {
                bail!("The selected file is a symbolic link; its target will not be opened.");
            }
            Ok(metadata) if metadata.is_file() => Ok(path),
            _ => bail!("The selected file does not exist in the working tree."),
        }
    }

    pub fn supports_change_style(&self) -> bool {
        Command::new("difft")
            .current_dir(&self.root)
            .arg("--help")
            .stdin(Stdio::null())
            .env_remove("DFT_CHANGE_STYLE")
            .output()
            .is_ok_and(|output| {
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout)
                        .lines()
                        .any(|line| line.split_whitespace().next() == Some("--change-style"))
            })
    }

    pub fn diff(&self, file: &File, width: u16, style: DiffStyle) -> Result<Vec<u8>> {
        if file.untracked {
            return self.untracked_diff(file, width, style);
        }
        let mut cmd = if self.stack_member {
            offline_git(&self.root)
        } else {
            git(&self.root)
        };
        if file.shadow
            && let Some(index) = &self.shadow_index
        {
            cmd.env("GIT_INDEX_FILE", index.path().join("index"));
        }
        diff_args(&mut cmd, &self.from, self.to.as_deref());
        let output = settings(&mut cmd, width, style)
            .env("GIT_EXTERNAL_DIFF", "difft")
            .env("GIT_EXTERNAL_DIFF_TRUST_EXIT_CODE", "false")
            .args(["--ext-diff", "--no-textconv", "--"])
            .args(&file.origin)
            .arg(&file.path)
            .output()?;
        let diff = checked(output, "git diff (requires difft on PATH)");
        if self.stack_member {
            diff.context("Cannot render exact PR diff. If Git objects are missing, fetch them and press r to refresh.")
        } else {
            diff
        }
    }

    fn untracked_diff(&self, file: &File, width: u16, style: DiffStyle) -> Result<Vec<u8>> {
        let scratch = tempfile::tempdir()?;
        let scratch_root = std::path::absolute(scratch.path())?;
        // Difftastic uses the common path suffix to look up Git attributes.
        let before = scratch_root.join("before").join(&file.path);
        let after = scratch_root.join("after").join(&file.path);
        for path in [&before, &after] {
            fs::create_dir_all(path.parent().context("File has no parent directory")?)?;
        }
        let old = if file.status == Status::Modified {
            blob(&self.root, &self.from, &file.path)?
        } else {
            Vec::new()
        };
        fs::write(&before, old)?;
        let local = self.root.join(&file.path);
        let metadata = local.symlink_metadata()?;
        let new = if metadata.is_symlink() {
            fs::read_link(local)?.into_os_string().into_vec()
        } else if metadata.is_file() {
            fs::read(local)?
        } else {
            return Ok(b"Untracked non-file entry".to_vec());
        };
        fs::write(&after, new)?;
        let output = settings(&mut Command::new("difft"), width, style)
            .current_dir(&self.root)
            .arg(before)
            .arg(after)
            .output()
            .context("Run difft (install Difftastic and put it on PATH)")?;
        checked(output, "difft")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::process::Stdio;
    #[cfg(target_os = "linux")]
    use std::{
        env,
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
    };
    use tempfile::TempDir;

    fn run(repo: &Path, args: &[&str]) {
        git_string(repo, args).unwrap();
    }

    pub(crate) fn write(repo: &Path, path: &str, content: &str) {
        let path = repo.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub(crate) fn fixture() -> TempDir {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path();
        run(repo, &["init", "-b", "main"]);
        run(repo, &["config", "user.name", "Code Review Tests"]);
        run(repo, &["config", "user.email", "review@example.invalid"]);
        for name in ["edit.rs", "delete.rs", "restore.rs", "replace.rs"] {
            write(repo, name, "fn old() {}\n");
        }
        write(repo, ".gitignore", "*.ignored\n");
        run(repo, &["add", "."]);
        run(repo, &["commit", "-m", "base"]);
        run(repo, &["switch", "-c", "topic"]);
        write(repo, "branch.rs", "fn branch() {}\n");
        run(repo, &["add", "."]);
        run(repo, &["commit", "-m", "branch change"]);
        temp
    }

    pub(crate) fn load(repo: &Path, base: Option<&str>, pr: Option<PullRequest>) -> Review {
        Review::for_root(
            repo.to_path_buf(),
            base,
            pr.ok_or_else(|| NoAssociatedPr.into()),
        )
        .unwrap()
    }

    pub(crate) fn failed_pr_lookup(code: &str, diagnostic: &str) -> Result<PullRequest> {
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            "printf '%s\\n' \"$2\" >&2; exit \"$1\"",
            "mock-gh",
            code,
            diagnostic,
        ]);
        github_pr(cmd, None)
    }

    #[test]
    fn relative_difft_path_works_for_probe_and_untracked_files() {
        const CHILD: &str = "CODE_REVIEW_TEST_RELATIVE_DIFFT";
        if std::env::var_os(CHILD).is_none() {
            let temp = fixture();
            let repo = temp.path();
            write(repo, "new.rs", "const NEW: &str = \"untracked\";\n");
            let bin = Path::new(".git/review-bin");
            let difft = bin.join("difft");
            write(
                repo,
                difft.to_str().unwrap(),
                "#!/bin/sh\nif [ \"$1\" = --help ]; then echo '  --change-style <STYLE>'; exit; fi\n\
                 [ \"$DFT_CHANGE_STYLE\" = background ] && [ \"$DFT_SYNTAX_HIGHLIGHT\" = on ] && cat \"$2\"\n",
            );
            fs::set_permissions(repo.join(difft), fs::Permissions::from_mode(0o700)).unwrap();
            let path = std::env::var_os("PATH").unwrap();
            let path = std::env::join_paths(
                std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&path)),
            )
            .unwrap();
            let output = Command::new(std::env::current_exe().unwrap())
                .current_dir(repo)
                .env(CHILD, "1")
                .env("PATH", path)
                .args([
                    "--exact",
                    "review::tests::relative_difft_path_works_for_probe_and_untracked_files",
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr),
            );
            return;
        }
        let review = load(&std::env::current_dir().unwrap(), None, None);
        assert!(review.supports_change_style());
        let file = &review.files[0];
        assert!(file.untracked);
        let output = review.diff(file, 80, DiffStyle::SyntaxBackground).unwrap();
        assert_eq!(output, b"const NEW: &str = \"untracked\";\n");
    }

    #[test]
    fn git_children_cannot_use_the_tui_terminal_or_openssh_askpass() {
        #[cfg(target_os = "linux")]
        {
            const IN_PTY: &str = "CODE_REVIEW_TEST_IN_PTY";
            if env::var_os(IN_PTY).is_none() {
                let output = with_controlling_pty(
                    Command::new(env::current_exe().unwrap())
                        .args([
                            "--exact",
                            "review::tests::git_children_cannot_use_the_tui_terminal_or_openssh_askpass",
                        ])
                        .env(IN_PTY, "1"),
                );
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(output.status.success(), "{stdout}");
                assert!(stdout.contains("1 passed"), "{stdout}");
                return;
            }
            assert!(fs::File::open("/dev/tty").is_ok());
        }

        let temp = fixture();
        let child = git(temp.path())
            .args([
                "-c",
                "alias.session-check=!if ( : </dev/tty ) 2>/dev/null; then exit 1; fi; printf '%s' \"$SSH_ASKPASS_REQUIRE\"; cat",
                "session-check",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let pid = child.id() as libc::pid_t;
        // SAFETY: The process-group queries do not dereference memory.
        let (group, expected_group) = unsafe {
            (
                libc::getpgid(pid),
                if cfg!(target_os = "linux") {
                    libc::getpgrp()
                } else {
                    pid
                },
            )
        };
        let output = child.wait_with_output().unwrap();
        assert_eq!(group, expected_group);
        assert!(output.status.success());
        assert_eq!(output.stdout, b"never");
    }

    #[cfg(target_os = "linux")]
    fn with_controlling_pty(cmd: &mut Command) -> Output {
        let master = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/ptmx")
            .unwrap();
        let fd = master.as_raw_fd();
        // SAFETY: master owns the PTY descriptor, and ioctl returns a new slave descriptor.
        let slave = unsafe {
            assert_eq!(libc::grantpt(fd), 0);
            assert_eq!(libc::unlockpt(fd), 0);
            let fd = libc::ioctl(fd, libc::TIOCGPTPEER, libc::O_RDWR | libc::O_CLOEXEC);
            assert!(fd >= 0, "{}", io::Error::last_os_error());
            OwnedFd::from_raw_fd(fd)
        };
        // SAFETY: The callback only runs raw terminal operations on the child's stdin.
        unsafe {
            cmd.stdin(Stdio::from(slave)).pre_exec(|| {
                if libc::setsid() == -1 || libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY, 0) == -1
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        cmd.output().unwrap()
    }

    #[test]
    fn git_uses_credential_helpers_without_running_askpass() {
        let temp = fixture();
        let repo = temp.path();
        let request = repo.join(".git/credential-query");
        fs::write(&request, "protocol=https\nhost=review.example.invalid\n\n").unwrap();
        let askpass = repo.join(".git/askpass");
        fs::write(&askpass, "#!/bin/sh\ntouch .git/asked\nexit 1\n").unwrap();
        fs::set_permissions(&askpass, fs::Permissions::from_mode(0o700)).unwrap();
        run(repo, &["config", "core.askPass", askpass.to_str().unwrap()]);
        let fill = |mut cmd: Command, helper| {
            cmd.args([
                "-c",
                "credential.helper=",
                "-c",
                helper,
                "credential",
                "fill",
            ])
            .stdin(fs::File::open(&request).unwrap())
            .output()
            .unwrap()
        };
        let missing = fill(
            git(repo),
            "credential.helper=!f() { touch .git/helper-used; }; f",
        );
        assert!(!missing.status.success());
        assert!(repo.join(".git/helper-used").exists());
        assert!(!repo.join(".git/asked").exists());
        assert!(String::from_utf8_lossy(&missing.stderr).contains("terminal prompts disabled"));

        let available = fill(
            git(repo),
            "credential.helper=!f() { printf 'username=test\\npassword=fixture\\n'; }; f",
        );
        assert!(available.status.success());

        let mut control = git(repo);
        control.env_remove("GIT_ASKPASS");
        fill(control, "credential.helper=");
        assert!(repo.join(".git/asked").exists());
    }

    fn names(review: &Review) -> Vec<(&str, Status)> {
        review
            .files
            .iter()
            .map(|f| (f.path.to_str().unwrap(), f.status))
            .collect()
    }

    fn blobless_fixture(rename: bool) -> (TempDir, PathBuf, String) {
        let source = fixture();
        let repo = source.path();
        run(repo, &["config", "uploadpack.allowFilter", "true"]);
        run(repo, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
        run(repo, &["switch", "-c", "review-base"]);
        let text = (1..=30)
            .map(|n| format!("fn row_{n}() {{ original_{n}(); }}\n"))
            .collect::<String>();
        write(repo, "old.rs", &text);
        run(repo, &["add", "old.rs"]);
        run(repo, &["commit", "-m", "base blob"]);
        let old_blob = git_string(repo, &["rev-parse", "HEAD:old.rs"]).unwrap();
        run(repo, &["switch", "-c", "review-topic"]);
        let path = if rename {
            run(repo, &["mv", "old.rs", "new.rs"]);
            "new.rs"
        } else {
            "old.rs"
        };
        write(repo, path, &text.replace("original_15", "replacement"));
        run(repo, &["add", path]);
        run(repo, &["commit", "-m", "edit blob"]);
        let clone = repo.join("filtered");
        run(
            repo,
            &[
                "clone",
                "-c",
                "protocol.file.allow=always",
                "--filter=blob:none",
                "--branch",
                "review-topic",
                &format!("file://{}", repo.display()),
                clone.to_str().unwrap(),
            ],
        );
        assert!(!has_local_object(&clone, &old_blob));
        (source, clone, old_blob)
    }

    fn has_local_object(repo: &Path, oid: &str) -> bool {
        git_output(offline_git(repo), &["cat-file", "-e", oid]).is_ok()
    }

    #[test]
    fn local_rename_detection_can_read_promised_blobs() {
        let (_source, repo, old_blob) = blobless_fixture(true);
        let review = load(&repo, Some("origin/review-base"), None);
        assert_eq!(names(&review), [("new.rs", Status::Renamed)]);
        assert_eq!(review.files[0].origin.as_deref(), Some(Path::new("old.rs")));
        assert!(has_local_object(&repo, &old_blob));
    }

    #[test]
    #[ignore = "requires external difft executable on PATH"]
    fn local_diff_can_fetch_promised_blobs_but_stack_diff_cannot() {
        let (_source, repo, old_blob) = blobless_fixture(false);
        let local = load(&repo, Some("origin/review-base"), None);
        assert_eq!(names(&local), [("old.rs", Status::Modified)]);
        let pr = PullRequest {
            number: 10,
            title: "Stack member".into(),
            body: "Available without the old blob".into(),
            url: "https://github.com/example/demo/pull/10".into(),
            state: "OPEN".into(),
            is_draft: false,
            author: None,
            base_ref_name: "review-base".into(),
            base_ref_oid: commit(&repo, "origin/review-base").unwrap(),
            head_ref_name: "review-topic".into(),
            head_ref_oid: commit(&repo, "HEAD").unwrap(),
        };
        let stack = local.for_pull_request(pr);
        let err = stack
            .diff(&stack.files[0], 75, DiffStyle::Foreground)
            .unwrap_err();
        assert!(
            err.to_string()
                .contains("If Git objects are missing, fetch them")
        );
        assert!(!has_local_object(&repo, &old_blob));
        let diff = String::from_utf8(
            local
                .diff(&local.files[0], 75, DiffStyle::Foreground)
                .unwrap(),
        )
        .unwrap();
        assert!(
            diff.contains("original_15") && diff.contains("replacement"),
            "{diff}"
        );
        assert!(has_local_object(&repo, &old_blob));
    }

    pub(crate) fn stack_fixture() -> (TempDir, Review, Stack, Vec<PullRequest>) {
        let temp = fixture();
        let repo = temp.path();
        let mut base = commit(repo, "HEAD").unwrap();
        let mut base_branch = "topic".to_owned();
        let mut prs = Vec::new();
        for (number, branch) in [(10, "lower"), (3, "middle"), (8, "upper")] {
            run(repo, &["switch", "-c", branch]);
            write(
                repo,
                &format!("{branch}.rs"),
                &format!("fn {branch}() {{}}\n"),
            );
            run(repo, &["add", "."]);
            run(repo, &["commit", "-m", branch]);
            let head = commit(repo, "HEAD").unwrap();
            prs.push(PullRequest {
                number,
                title: format!("{branch} title"),
                body: format!("{branch} description"),
                url: format!("https://github.com/example/demo/pull/{number}"),
                state: "OPEN".to_owned(),
                is_draft: false,
                author: None,
                base_ref_name: base_branch,
                base_ref_oid: base,
                head_ref_name: branch.to_owned(),
                head_ref_oid: head.clone(),
            });
            base = head;
            base_branch = branch.to_owned();
        }
        run(repo, &["switch", "middle"]);
        write(repo, "dirty.rs", "fn dirty() {}\n");
        let mut fake = Command::new("sh");
        fake.args(["-c", r#"
            [ "$*" = "api --hostname github.com --method GET -H X-GitHub-Api-Version: 2026-03-10 repos/example/demo/stacks -f pull_request=3" ] || exit 1
            printf '%s' '[{"pull_requests":[{"number":10,"head":{"ref":"lower"}},{"number":3,"head":{"ref":"middle"}},{"number":8,"head":{"ref":"upper"}}]}]'
        "#, "mock-gh"]);
        let stack = github_stack(fake, &prs[1].url, prs[1].number)
            .unwrap()
            .unwrap();
        let local = load(repo, None, None);
        (temp, local, stack, prs)
    }

    #[test]
    fn local_refresh_reads_detached_head_without_the_previous_branch_pr() {
        let (temp, _, _, prs) = stack_fixture();
        let root = temp.path();
        fs::remove_file(root.join("dirty.rs")).unwrap();
        let local = load(root, None, Some(prs[1].clone()));
        assert_eq!(names(&local), [("middle.rs", Status::Added)]);
        run(
            root,
            &[
                "remote",
                "add",
                "origin",
                "https://github.com/example/demo.git",
            ],
        );
        run(root, &["switch", "--detach", "lower"]);
        let refreshed = local.local_refresh(Some("topic".into()))().unwrap();
        assert_eq!(refreshed.scope, "Branch vs topic");
        assert_eq!(names(&refreshed), [("lower.rs", Status::Added)]);
        assert!(matches!(refreshed.pr, Err(error) if error.is::<NoAssociatedPr>()));

        write(root, "dirty.rs", "fn detached_edit() {}\n");
        let refreshed = local.local_refresh(Some("topic".into()))().unwrap();
        assert_eq!(refreshed.scope, "Working tree vs HEAD");
        assert_eq!(names(&refreshed), [("dirty.rs", Status::Added)]);
        assert!(matches!(refreshed.pr, Err(error) if error.is::<NoAssociatedPr>()));
    }

    #[test]
    fn stack_lookup_does_not_keep_the_temporary_index_alive() {
        let (temp, _, _, prs) = stack_fixture();
        fs::rename(temp.path().join("edit.rs"), temp.path().join("renamed.rs")).unwrap();
        let review = load(temp.path(), None, Some(prs[1].clone()));
        let index = review.shadow_index.as_ref().unwrap().path().join("index");
        let _lookup = review.stack_lookup();
        assert!(index.is_file());
        drop(review);
        assert!(!index.exists());
    }

    #[test]
    fn github_stack_distinguishes_absence_and_api_errors() {
        let (_, _, _, prs) = stack_fixture();
        let fake_gh = |response: &str, code: &str| {
            let mut cmd = Command::new("sh");
            cmd.args([
                "-c",
                "printf '%s' \"$1\"; printf '%s' \"$1\" >&2; exit \"$2\"",
                "mock-gh",
                response,
                code,
            ]);
            cmd
        };
        let lookup = |cmd| github_stack(cmd, &prs[1].url, prs[1].number);
        assert!(lookup(fake_gh("[]", "0")).unwrap().is_none());
        let error = lookup(fake_gh("Authenticate with gh", "1")).err().unwrap();
        assert!(error.to_string().contains("Authenticate with gh"));
        let malformed = lookup(fake_gh("[{}]", "0")).err().unwrap();
        assert_eq!(malformed.to_string(), "Read GitHub stack membership");
    }

    #[test]
    fn stack_member_review_uses_exact_layer_even_with_local_changes() {
        let (temp, local, stack, mut prs) = stack_fixture();
        let root = temp.path();
        let index = fs::read(root.join(".git/index")).unwrap();
        let head = commit(root, "HEAD").unwrap();
        assert_eq!(names(&local), [("dirty.rs", Status::Added)]);
        assert_eq!(
            stack
                .members
                .iter()
                .map(|member| member.number)
                .collect::<Vec<_>>(),
            [10, 3, 8]
        );
        let mut upper = prs.pop().unwrap();
        assert_eq!(
            names(&local.for_pull_request(prs.remove(0))),
            [("lower.rs", Status::Added)]
        );
        assert_eq!(
            names(&local.for_pull_request(prs.remove(0))),
            [("middle.rs", Status::Added)]
        );
        assert_eq!(
            names(&local.for_pull_request(upper.clone())),
            [("upper.rs", Status::Added)]
        );
        upper.base_ref_oid = "a".repeat(40);
        let unavailable = local.for_pull_request(upper);
        assert!(unavailable.files.is_empty());
        assert_eq!(unavailable.pr.unwrap().body, "upper description");
        let message = unavailable.diff_error.unwrap();
        assert!(message.contains("Missing PR base commit"));
        assert!(message.contains("Fetch it from the PR's repository"));
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert_eq!(commit(root, "HEAD").unwrap(), head);
    }

    #[test]
    fn editor_rejects_a_changed_symlink_to_an_existing_file() {
        let temp = fixture();
        let root = temp.path();
        let link = root.join("linked.rs");
        std::os::unix::fs::symlink("edit.rs", &link).unwrap();
        assert!(link.is_file());
        let review = load(root, None, None);
        let changed = review
            .files
            .iter()
            .find(|file| file.path == Path::new("linked.rs"))
            .unwrap();
        assert!(
            review
                .editable_path(changed)
                .unwrap_err()
                .to_string()
                .contains("symbolic link")
        );
    }

    #[test]
    fn editable_paths_use_the_worktree_and_recheck_the_exact_stack_head() {
        let (temp, local, _, prs) = stack_fixture();
        let root = temp.path();
        let middle = local.for_pull_request(prs[1].clone());
        let lower = local.for_pull_request(prs[0].clone());
        assert_eq!(
            local.editable_path(&local.files[0]).unwrap(),
            root.join("dirty.rs")
        );
        assert_eq!(
            middle.editable_path(&middle.files[0]).unwrap(),
            root.join("middle.rs")
        );
        assert!(root.join("lower.rs").is_file());
        assert!(
            lower
                .editable_path(&lower.files[0])
                .unwrap_err()
                .to_string()
                .contains("not checked out")
        );
        run(root, &["switch", "--detach", &prs[0].head_ref_oid]);
        assert_eq!(
            lower.editable_path(&lower.files[0]).unwrap(),
            root.join("lower.rs")
        );
        fs::remove_file(root.join("dirty.rs")).unwrap();
        assert!(
            local
                .editable_path(&local.files[0])
                .unwrap_err()
                .to_string()
                .contains("does not exist")
        );
    }

    #[test]
    fn refresh_queries_the_selected_pr_when_local_leaves_the_stack() {
        let (temp, _, _, prs) = stack_fixture();
        let root = temp.path();
        let local = load(root, None, Some(prs[1].clone()));
        let selected = local.for_pull_request(prs[0].clone());
        let pr = &prs[0];
        let payload = serde_json::json!({
            "number": pr.number, "title": "Refreshed lower PR", "body": pr.body, "url": pr.url,
            "state": pr.state, "isDraft": false, "author": null,
            "headRefName": pr.head_ref_name, "headRefOid": pr.head_ref_oid,
            "baseRefName": pr.base_ref_name, "baseRefOid": pr.base_ref_oid,
        })
        .to_string();
        let api = |mode: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", r#"
                mode=$1; shift
                case "$*" in
                    'api --hostname github.com --method GET -H X-GitHub-Api-Version: 2026-03-10 repos/example/demo/stacks -f pull_request=3')
                        printf '[]'; exit ;;
                    'api --hostname github.com --method GET -H X-GitHub-Api-Version: 2026-03-10 repos/example/demo/stacks -f pull_request=10') ;;
                    *) exit 2 ;;
                esac
                case "$mode" in
                    remaining) printf '%s' '[{"pull_requests":[{"number":8,"head":{"ref":"upper"}},{"number":10,"head":{"ref":"lower"}}]}]' ;;
                    absent) printf '[]' ;;
                    failure) printf 'HTTP 503: service unavailable' >&2; exit 1 ;;
                esac
            "#, "mock-gh-api", mode]);
            cmd
        };
        let details = || {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", r#"
                [ "$2 $3 $4 $5" = 'pr view https://github.com/example/demo/pull/10 --json' ] || exit 2
                case "$6" in *baseRefOid*headRefOid*) ;; *) exit 2 ;; esac
                printf '%s' "$1"
            "#, "mock-gh-pr", &payload]);
            cmd
        };
        let reload = |mode| selected.stack_refresh_with(api(mode), details())();
        let head = commit(root, "HEAD").unwrap();
        let index = fs::read(root.join(".git/index")).unwrap();
        let (stack, refreshed) = reload("remaining").unwrap();
        let stack = stack.expect("the selected PR is still in a stack");
        assert!(stack.row_for_url(&prs[1].url).is_none());
        assert_eq!(stack.row_for_url(&pr.url), Some(2));
        let refreshed = refreshed.unwrap();
        assert_eq!(names(&refreshed), [("lower.rs", Status::Added)]);
        assert_eq!(refreshed.pr.unwrap().title, "Refreshed lower PR");
        assert!(matches!(reload("absent").unwrap(), (None, None)));
        let error = reload("failure").err().unwrap();
        assert!(error.to_string().contains("HTTP 503: service unavailable"));
        assert_eq!(commit(root, "HEAD").unwrap(), head);
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
    }

    #[test]
    fn selected_member_queries_its_exact_pr_url_and_reads_metadata() {
        let (_temp, local, stack, prs) = stack_fixture();
        let pr = &prs[0];
        let payload = serde_json::json!({
            "number": pr.number, "title": pr.title, "body": pr.body, "url": pr.url,
            "state": pr.state, "isDraft": false, "author": null,
            "headRefName": pr.head_ref_name, "headRefOid": pr.head_ref_oid,
            "baseRefName": pr.base_ref_name, "baseRefOid": pr.base_ref_oid,
        })
        .to_string();
        let mut cmd = Command::new("sh");
        cmd.args([
            "-c",
            r#"
            [ "$2 $3 $4 $5" = "pr view https://github.com/example/demo/pull/10 --json" ] || exit 1
            case "$6" in *baseRefOid*headRefOid*) ;; *) exit 1 ;; esac
            printf '%s' "$1"
        "#,
            "mock-gh",
            &payload,
        ]);
        let review = local.stack_review_with(&stack, 10, cmd).unwrap();
        assert_eq!(names(&review), [("lower.rs", Status::Added)]);
        assert_eq!(review.pr.unwrap().title, "lower title");
    }

    #[test]
    fn dirty_review_only_shows_net_worktree_changes() {
        use Status::*;
        let temp = fixture();
        let repo = temp.path();
        write(repo, "edit.rs", "fn staged() {}\n");
        run(repo, &["add", "edit.rs"]);
        write(repo, "edit.rs", "fn unstaged() {}\n");
        run(repo, &["rm", "restore.rs", "replace.rs"]);
        write(repo, "restore.rs", "fn old() {}\n");
        write(repo, "replace.rs", "fn replacement() {}\n");
        fs::remove_file(repo.join("delete.rs")).unwrap();
        write(repo, "folder/a tab\t.rs", "fn new() {}\n");
        write(repo, "skip.ignored", "ignore me");

        let review = load(repo, Some("not-used-when-dirty"), None);
        assert_eq!(review.scope, "Working tree vs HEAD");
        assert_eq!(
            names(&review),
            vec![
                ("delete.rs", Removed),
                ("edit.rs", Modified),
                ("folder/a tab\t.rs", Added),
                ("replace.rs", Modified)
            ]
        );
    }

    #[test]
    fn staged_change_reverted_in_worktree_does_not_show_branch_changes() {
        let temp = fixture();
        let repo = temp.path();
        write(repo, "edit.rs", "fn staged() {}\n");
        run(repo, &["add", "edit.rs"]);
        write(repo, "edit.rs", "fn old() {}\n");
        assert!(load(repo, None, None).files.is_empty());
    }

    #[test]
    fn clean_review_uses_merge_base_and_honors_override() {
        let temp = fixture();
        let repo = temp.path();
        run(repo, &["switch", "main"]);
        write(repo, "upstream.rs", "fn upstream() {}\n");
        run(repo, &["add", "."]);
        run(repo, &["commit", "-m", "upstream change"]);
        run(repo, &["switch", "topic"]);
        assert_eq!(
            names(&load(repo, None, None)),
            vec![("branch.rs", Status::Added)]
        );
        assert!(load(repo, Some("HEAD"), None).files.is_empty());
    }

    #[test]
    fn associated_pr_base_takes_precedence_over_default_branch() {
        let temp = fixture();
        let repo = temp.path();
        run(repo, &["update-ref", "refs/remotes/origin/release", "HEAD"]);
        let pr = serde_json::from_str(r#"{
            "number": 74, "title": "Example", "body": "PR description", "url": "https://github.com/example/demo/pull/74",
            "state": "OPEN", "isDraft": true, "author": {"login": "reviewer"}, "baseRefName": "release", "baseRefOid": "not-fetched", "headRefName": "topic"
        }"#).unwrap();
        let review = load(repo, None, Some(pr));
        assert_eq!(review.scope, "Branch vs release");
        assert!(review.files.is_empty());
        assert_eq!(review.pr.unwrap().body, "PR description");
    }

    #[test]
    fn review_before_the_first_commit_uses_empty_tree() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path();
        run(repo, &["init", "-b", "main"]);
        write(repo, "staged.rs", "fn staged() {}\n");
        run(repo, &["add", "staged.rs"]);
        write(repo, "new.rs", "fn untracked() {}\n");
        assert_eq!(
            names(&load(repo, None, None)),
            vec![("new.rs", Status::Added), ("staged.rs", Status::Added)]
        );
    }

    #[test]
    fn identifies_plain_staged_and_committed_moves_without_changing_real_index() {
        check_renames(false);
    }

    #[test]
    #[ignore = "requires external difft executable on PATH"]
    fn difftastic_renders_rename_as_line_changes() {
        check_renames(true);
    }

    #[test]
    fn keeps_dissimilar_files_as_separate_additions_and_removals() {
        let temp = fixture();
        let repo = temp.path();
        fs::create_dir(repo.join("moved")).unwrap();
        fs::rename(repo.join("edit.rs"), repo.join("moved/edit.rs")).unwrap();
        fs::remove_file(repo.join("delete.rs")).unwrap();
        write(repo, "unrelated.rs", "fn entirely_unrelated() { new(); }\n");
        let review = load(repo, None, None);
        assert_eq!(
            names(&review),
            vec![
                ("delete.rs", Status::Removed),
                ("moved/edit.rs", Status::Renamed),
                ("unrelated.rs", Status::Added),
            ]
        );
        assert_eq!(
            review.files[1].origin.as_deref(),
            Some(Path::new("edit.rs"))
        );
    }

    fn check_renames(render: bool) {
        let temp = fixture();
        let repo = temp.path();
        let source = (1..=30)
            .map(|n| format!("fn line_{n}() {{ original_{n}(); }}\n"))
            .collect::<String>();
        write(repo, "old/origin.rs", &source);
        run(repo, &["add", "."]);
        run(repo, &["commit", "-m", "rename baseline"]);
        write(
            repo,
            ":new/target.rs",
            &source.replace("original_15", "replacement"),
        );
        fs::remove_file(repo.join("old/origin.rs")).unwrap();
        write(repo, "duplicate.ignored", &source);
        for stage in 0..3 {
            if stage == 1 {
                run(repo, &["add", "-A"]);
                write(
                    repo,
                    ":new/target.rs",
                    &source
                        .replace("original_15", "replacement")
                        .replace("original_16", "unstaged"),
                );
            } else if stage == 2 {
                run(repo, &["add", "-A"]);
                run(repo, &["commit", "-m", "move"]);
            }
            let index = repo.join(".git/index");
            let before = fs::read(&index).unwrap();
            let review = load(repo, Some("HEAD^"), None);
            assert_eq!(names(&review), vec![(":new/target.rs", Status::Renamed)]);
            let file = &review.files[0];
            assert_eq!(file.origin.as_deref(), Some(Path::new("old/origin.rs")));
            if render {
                let bytes = review.diff(file, 75, DiffStyle::Foreground).unwrap();
                let diff = String::from_utf8_lossy(&bytes);
                assert!(
                    diff.contains("replacement") && diff.contains("Renamed from"),
                    "{diff}"
                );
                assert!(!diff.contains("original_1();"), "{diff}");
                assert_eq!(diff.contains("unstaged"), stage > 0, "{diff}");
            }
            assert_eq!(fs::read(index).unwrap(), before);
        }
    }

    #[test]
    #[ignore = "requires external difft executable on PATH"]
    fn difftastic_renders_net_tracked_and_untracked_changes() {
        let temp = fixture();
        let repo = temp.path();
        write(repo, "edit.rs", "fn staged_only() {}\n");
        run(repo, &["add", "edit.rs"]);
        write(repo, "edit.rs", "fn final_version() {}\n");
        write(repo, ":new.rs", "fn untracked_content() {}\n");
        let review = load(repo, None, None);
        for (path, expected) in [
            ("edit.rs", "final_version"),
            (":new.rs", "untracked_content"),
        ] {
            let file = review
                .files
                .iter()
                .find(|f| f.path == Path::new(path))
                .unwrap();
            let bytes = review.diff(file, 100, DiffStyle::Foreground).unwrap();
            let diff = String::from_utf8_lossy(&bytes);
            assert!(diff.contains(expected), "{diff}");
            assert!(!diff.contains("staged_only"), "{diff}");
        }
    }

    #[test]
    #[ignore = "requires external difft executable on PATH"]
    fn difftastic_uses_the_full_untracked_path_for_git_attributes() {
        let temp = fixture();
        let repo = temp.path();
        write(repo, ".gitattributes", "/example.rs binary\n");
        write(repo, "nested/.gitattributes", "/generated.rs binary\n");
        write(repo, "nested/example.rs", "fn visible_content() {}\n");
        write(repo, "nested/generated.rs", "fn hidden_content() {}\n");
        let review = load(repo, None, None);
        let diff = |path| {
            let file = review
                .files
                .iter()
                .find(|file| file.path == Path::new(path))
                .unwrap();
            assert!(file.untracked);
            String::from_utf8(review.diff(file, 100, DiffStyle::Foreground).unwrap()).unwrap()
        };
        let text = diff("nested/example.rs");
        assert!(text.contains("visible_content"), "{text}");
        let binary = diff("nested/generated.rs");
        assert!(binary.contains("Binary file added"), "{binary}");
        assert!(!binary.contains("hidden_content"), "{binary}");
    }
}

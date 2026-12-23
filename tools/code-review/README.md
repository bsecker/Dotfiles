<!-- AI generated file, delete comment if you can vouch for the code -->
# Code Review

A Ratatui code-review TUI with LazyVim's default Tokyo Night Moon palette.
The **Files changed** tab shows only changed paths in a folder tree. Selecting
a file opens its Difftastic output. The **Description** tab shows the title,
author, state, branches, link, and description of the checked-out branch's
GitHub PR. Markdown and visible HTML in the description are rendered as
readable terminal text. This integration is read-only: no comments or approvals.

## Build and run

Have `git` and Difftastic (`difft`) on `PATH`; the tool does not bundle them.
For GitHub PR details, install `gh` and run `gh auth login`. Local diffs work
without `gh`. Use a true-color terminal for the theme.

From the workspace root:

```sh
nix-build sandbox/code-review
./result/bin/code-review
```

This derivation uses the `nixpkgs` on your Nix search path. To build it with
the workspace flake's pinned `nixpkgs`, use:

```sh
nix build --impure --expr 'let ws = builtins.getFlake (toString ./.); in import ./sandbox/code-review { pkgs = ws.inputs.nixpkgs.legacyPackages.${builtins.currentSystem}; }'
```

Or run directly with Rust/Cargo:

```sh
cargo run --locked --manifest-path sandbox/code-review/Cargo.toml -- --base origin/main
```

Run `code-review [--base REF]` from any directory in the Git worktree to
review. Reopen it after making further changes.

## What gets compared?

- **Dirty worktree:** compare the net result of staged, unstaged, and untracked
  changes against `HEAD` (or the empty tree before the first commit). Ignored
  untracked files and commits already on the branch are excluded. A staged edit
  reverted in the worktree does not show a diff.
- **Clean worktree:** compare the branch against its merge base with `--base`
  if supplied, otherwise the associated PR's target branch, otherwise the
  default branch. A PR target uses GitHub's base commit if it is available
  locally, then `origin/<target>` or the local target branch.
  The default uses `origin/HEAD`, with `origin/main`, `origin/master`, `main`,
  and `master` as fallbacks. This uses local refs without refreshing them.
  In a partial clone, Git can retrieve promised objects for local review
  using existing credentials without prompting. Authenticate, establish SSH
  host trust, or fetch the required objects outside the TUI if access fails.
  If the PR target is missing locally, fetch it yourself or pass `--base`.
- Git-detected renames show `old → new` in the diff header and Difftastic
  compares the two versions directly. Unstaged moves can be detected using a
  temporary index without updating your real index. Moves below Git's
  similarity threshold appear as a removal and an addition. Difftastic uses an inline diff
  in narrow panes and a side-by-side diff where there is space.

## GitHub stacks

The **Stack** tab starts loading the checked-out branch's native GitHub PR
stack the first time you open it. You can keep navigating or quit while it
loads. Members appear in bottom-to-top order. Use Up/Down, `j`/`k`, or a click to
select one entry. Selecting a PR changes the diff, changed-file tree, and
description to that PR alone. The **Local review** entry restores the last Local
view and is selected initially. Viewed checkboxes are tracked separately for
each entry until the app exits.

Stack PRs compare the exact GitHub head commit against its merge base with
that PR's base commit, not against the whole stack's base. Local edits and
`--base` only affect Local review. Switching does not check out branches,
update the index, or fetch. If a commit, blob, or the common history isn't
available locally, the PR description is still available; fetch the missing objects from
the PR repository and press `r`. Stack discovery requires `gh` access
to the PR's repository and native GitHub Stacks support; local review still
works without either.

## Keys

| Key | Action |
| --- | --- |
| `Ctrl-h` / `Ctrl-l` or `Ctrl-Left` / `Ctrl-Right` | Focus the sidebar / diff (Backspace also focuses the sidebar) |
| `Tab` / `Shift-Tab` | Cycle forward / backward through Files changed, Description, and Stack |
| `j` / `k` or Up / Down | Move through the file tree or stack, or scroll the focused pane |
| `h` / `l` or Left / Right | Collapse/go to parent or expand/enter a folder; in the diff, scroll horizontally |
| `Enter` | Toggle the selected folder, or focus the selected file's diff |
| Space | Toggle the highlighted file's viewed checkbox and muted styling in the file tree (session only) |
| `Ctrl-d` / `Ctrl-u` | Move a half page down / up |
| Page Down / Page Up | Move a full page down / up |
| `gg` or Home / `G` or End | Jump to top / bottom |
| `p` | Open the current review's PR on GitHub in your default browser (`xdg-open` on Linux, `open` on macOS) |
| `r` | Refresh the current review without restarting |
| `e` | Open the selected file in `$EDITOR` and return to the review when the editor exits |
| `s` | Toggle syntax foreground colors with muted red/green diff backgrounds |
| `/` | Type a case-sensitive literal search in the diff; Enter searches, Backspace edits, Esc cancels |
| `n` / `N` | Jump to the next / previous match across all changed files, including collapsed folders; wraps at the ends |
| `?` | Open keybinding help; use `j` / `k`, Up / Down, or Page Down / Up to scroll and `?` or Esc to close |
| `q`, `Esc`, or `Ctrl-c` | Quit |
| Left click | Switch tabs, select a file or stack entry, toggle a folder, or focus the clicked pane |
| Scroll wheel | Move through the file tree or scroll the pane under the pointer |

File icons: `+` added, `~` modified, `-` removed, `R` renamed. Search reveals
the matching file in the tree and highlights the current match in its diff.

The default uses Difftastic's red/green foregrounds for changes. Press `s` to
keep Difftastic's syntax foreground colors and mark changes with muted red/green
backgrounds instead. The setting lasts for the session, including across Stack
selections. It requires a true-color terminal and an external `difft` on `PATH`
that supports `--change-style`. Stock 0.69.0 lacks the option; the footer warns
and the view stays unchanged. This mode forces Difftastic syntax highlighting on;
languages without syntax highlighting still show the diff backgrounds.

`$EDITOR` can include quoted arguments, such as `nvim -f`. It is launched
directly, without a shell. The file must exist in the working tree. For a
Stack PR, the current checkout must be at that PR's exact head commit;
otherwise `e` shows a warning and does not open the editor or change the checkout.

Saving in the editor changes the working tree, not the commits being reviewed.
An already-dirty Local review rereads existing diffs when the editor exits.
Press `r` to rebuild the file list and recompute the comparison, including
switching from a clean branch diff to a working-tree diff after saving.
Stack diffs always compare PR commits; use Local review to see uncommitted edits.

Refresh runs in the background and leaves the current view usable while it
loads. For Local review, it rereads the checkout, comparison base, and PR
details. For a Stack PR, it reloads membership and that PR's exact comparison
without checking out or fetching anything. If the PR is no longer in the stack,
the app returns to Local review. If Git history is missing, refresh keeps the
previous diff only if its source is still valid. If you switched to a different
commit or stashed your edits, Local review shows the refreshed PR details and
explains which history is missing instead of showing the stale diff. Selected
files and viewed marks are retained by path where possible.

## Installing a compatible Difftastic

If your external `difft` doesn't support `--change-style`, build Difftastic
0.69.0 with the [source patch in this checkout](difftastic-0.69.0-change-style.patch).
This is optional; the TUI does not install or bundle Difftastic. With Cargo,
the upstream Rust toolchain (1.85.0), and a C compiler available, run from the
workspace root. The clone goes into a sibling directory so it does not make
the workspace dirty or switch Local review to working-tree diffs:

```sh
workspace=$(pwd -P)
patch_file="$workspace/sandbox/code-review/difftastic-0.69.0-change-style.patch"
difftastic_dir="$workspace/../difftastic-code-review"
git clone --depth 1 --branch 0.69.0 https://github.com/Wilfred/difftastic.git "$difftastic_dir" &&
(
  cd "$difftastic_dir" &&
    git apply "$patch_file" &&
    cargo install --locked --path . --root "$HOME/.local/difftastic-code-review"
)
```

After installation, put the patched binary ahead of any stock version and
check that the option is available:

```sh
export PATH="$HOME/.local/difftastic-code-review/bin:$PATH"
difft --help | grep -- --change-style
```

## Tests

```sh
cargo test --locked --manifest-path sandbox/code-review/Cargo.toml
# Also exercise the external Difftastic integration when difft is on PATH:
cargo test --locked --manifest-path sandbox/code-review/Cargo.toml -- --include-ignored
```

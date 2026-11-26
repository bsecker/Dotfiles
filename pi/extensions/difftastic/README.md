# Difftastic previews

Global Pi extension for proposed and completed `edit` and `write` diffs. Run `/reload`
after installing. Requires `difft` on PATH; no Git configuration is changed.

- Uses the built-in tools, schemas, prompt guidelines, and per-file mutation queue.
- Renders syntax-aware, colored inline diffs (16 lines collapsed; expand the tool
  output for the full diff). Pi wraps the output to the available terminal width.
- Keeps the original model-facing tool response and original edit patch/details.
- Stores the bounded rendered diff in result details so resumed sessions retain it.
- Uses private temporary snapshots and removes them after each comparison.
- Falls back to the built-in result renderer when Difftastic is unavailable,
  fails, exceeds five seconds/50 KB of output, or inputs exceed 1 MB combined.
- Before execution/approval, computes proposed changes with Pi's built-in tools
  using read-only operations: target writes and directory creation are disabled.
  The native preview stays visible until Difftastic finishes, and remains the
  fallback if preview generation fails. Denying the edit leaves the target intact.
- On completion, replaces the proposed preview with the actual applied diff.
  Existing historical tool results without a saved Difftastic preview use fallback
  rendering. Shell-command mutations and Git diff output are not intercepted.

Tests (no model/API calls):

```sh
node ~/.pi/agent/extensions/difftastic/test.mjs
```

The test launcher defaults to the local Nix Pi layout. For another installation,
set `PI_PACKAGE_ROOT` to the installed `pi-coding-agent` package directory.

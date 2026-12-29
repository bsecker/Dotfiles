// AI generated file, delete comment if you can vouch for the code
import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { promisify } from "node:util";
import { createRequire } from "node:module";

// Resolve dependencies from the installed Pi rather than installing a second copy.
const run = promisify(execFile);
const executable = await run("which", ["pi"]);
const { realpath } = await import("node:fs/promises");
const piExecutable = await realpath(executable.stdout.trim());
const root = process.env.PI_PACKAGE_ROOT ?? join(piExecutable, "../../lib/node_modules/pi-monorepo");
const require = createRequire(join(root, "package.json"));
const { createJiti } = require("jiti");
const jiti = createJiti(import.meta.url, { alias: {
  "@earendil-works/pi-coding-agent": join(root, "dist/index.js"),
  "@earendil-works/pi-tui": require.resolve("@earendil-works/pi-tui"),
} });
const extension = await jiti.import(new URL("./index.ts", import.meta.url).pathname, { default: true });
const tools = new Map();
const handlers = new Map();
let resolver;
let unavailable = false;
const snapshots = [];
extension({
  registerTool: (tool) => tools.set(tool.name, tool),
  on: (event, handler) => handlers.set(event, handler),
  registerToolRenderer: (renderer) => { resolver = renderer; },
  exec: async (command, args) => {
    if (unavailable) throw new Error("difft unavailable");
    const paths = args.slice(-2);
    snapshots.push(await Promise.all(paths.map((path) => readFile(path, "utf8"))));
    const result = await run(command, args);
    return { ...result, code: 0, killed: false, truncated: false };
  },
});
const directory = await mkdtemp(join(tmpdir(), "pi-difftastic-test-"));
const ctx = { cwd: directory };
const theme = { fg: (_color, text) => text, bg: (_color, text) => text, bold: (text) => text };
let counter = 0;
async function execute(name, args) {
  const id = String(++counter);
  const result = await tools.get(name).execute(id, args, undefined, undefined, ctx);
  const patch = handlers.get("tool_result")({ toolCallId: id, details: result.details, isError: false });
  return patch ? { ...result, ...patch } : result;
}
try {
  const created = await execute("write", { path: "example.py", content: "x = 1\n" });
  assert.ok(created.details.difftastic.includes("Python"));
  assert.deepEqual(snapshots.at(-1), ["", "x = 1\n"]);
  const edited = await execute("edit", { path: "example.py", edits: [{ oldText: "1", newText: "2" }] });
  assert.ok(edited.details.patch);
  assert.ok(edited.details.diff);
  assert.ok(edited.details.difftastic);
  assert.deepEqual(snapshots.at(-1), ["x = 1\n", "x = 2\n"]);
  assert.equal(await readFile(join(directory, "example.py"), "utf8"), "x = 2\n");
  assert.ok(!JSON.stringify(edited.content).includes("difftastic"));
  await assert.rejects(() => execute("edit", { path: "example.py", edits: [{ oldText: "missing", newText: "3" }] }));
  // Same-file parallel edits must snapshot the contents actually mutated, not preflight contents.
  await Promise.all([
    execute("edit", { path: "example.py", edits: [{ oldText: "2", newText: "3" }] }),
    execute("edit", { path: "example.py", edits: [{ oldText: "3", newText: "4" }] }),
  ]);
  assert.deepEqual(snapshots.slice(-2).sort((a, b) => a[0].localeCompare(b[0])), [["x = 2\n", "x = 3\n"], ["x = 3\n", "x = 4\n"]]);
  const nativePreview = { preview: true };
  const renderers = resolver("edit", () => ({
    renderShell: "self",
    renderCall: () => nativePreview,
    renderResult: () => ({ fallback: true }),
  }));
  let invalidations = 0;
  const renderContext = {
    state: {}, isError: false, outputPad: 1,
    invalidate: () => { invalidations++; },
    keyHint: () => "expand",
  };
  const args = { path: "example.py" };
  assert.equal(renderers.renderShell, "self");
  assert.equal(renderers.renderCall(args, theme, renderContext), nativePreview);
  renderers.renderResult(edited, { isPartial: true }, theme, renderContext);
  assert.equal(renderers.renderCall(args, theme, renderContext), nativePreview);
  // A denied edit never executes. Error results must not suppress its native preview either.
  renderers.renderResult({ content: [], details: undefined }, { isPartial: false }, theme, { ...renderContext, isError: true });
  assert.equal(renderers.renderCall(args, theme, renderContext), nativePreview);
  const component = renderers.renderResult(edited, { expanded: true, isPartial: false }, theme, renderContext);
  assert.equal(invalidations, 0);
  await Promise.resolve();
  assert.equal(invalidations, 1);
  assert.notEqual(renderers.renderCall(args, theme, renderContext), nativePreview);
  assert.ok(component.render(40).length > 0);
  const { visibleWidth } = require("@earendil-works/pi-tui");
  assert.ok(component.render(20).every((line) => visibleWidth(line) <= 20));
  unavailable = true;
  const fallback = await execute("edit", { path: "example.py", edits: [{ oldText: "4", newText: "5" }] });
  assert.equal(fallback.details.difftastic, undefined);
  assert.ok(fallback.details.patch);
  assert.equal(renderers.renderResult(fallback, { isPartial: false }, theme, renderContext).fallback, true);
  assert.equal(renderers.renderCall(args, theme, renderContext), nativePreview);
  const overwritten = await execute("write", { path: "example.py", content: "x = 6\n" });
  assert.equal(overwritten.details, undefined);
  assert.equal(await readFile(join(directory, "example.py"), "utf8"), "x = 6\n");
  // Pre-approval rendering computes a real Difftastic diff without executing the mutation.
  unavailable = false;
  async function proposal(name, args) {
    let invalidate;
    const finished = new Promise((resolve) => { invalidate = resolve; });
    const context = {
      state: {}, cwd: directory, argsComplete: true, executionStarted: true,
      outputPad: 1, expanded: true, invalidate, keyHint: () => "expand",
    };
    const renderer = resolver(name, () => ({ renderCall: () => nativePreview }));
    assert.equal(renderer.renderCall(args, theme, context), nativePreview);
    await finished;
    assert.ok(context.state.difftasticProposal.output?.includes("Python"));
    const rendered = renderer.renderCall(args, theme, context).render(60).join("\n");
    assert.ok(rendered.includes("Python"));
    return context;
  }
  await proposal("edit", { path: "example.py", edits: [{ oldText: "6", newText: "7" }] });
  assert.deepEqual(snapshots.at(-1), ["x = 6\n", "x = 7\n"]);
  assert.equal(await readFile(join(directory, "example.py"), "utf8"), "x = 6\n");
  await proposal("write", { path: "not-created/nested.py", content: "x = 7\n" });
  await assert.rejects(() => readFile(join(directory, "not-created/nested.py")), { code: "ENOENT" });
  const { access } = await import("node:fs/promises");
  await assert.rejects(() => access(join(directory, "not-created")), { code: "ENOENT" });
  assert.equal(resolver("read", () => undefined), undefined);

  // Pi composes both slots in one pass; invalidating inside renderResult can append it twice.
  const { initTheme } = await import(join(root, "dist/modes/interactive/theme/theme.js"));
  const { ToolExecutionComponent } = await import(join(root, "dist/modes/interactive/components/tool-execution.js"));
  initTheme("dark");
  for (const [name, args, result] of [
    ["edit", { path: "example.py", edits: [{ oldText: "6", newText: "7" }] }, edited],
    ["write", { path: "example.py", content: "x = 7\n" }, created],
  ]) {
    let requestRender;
    const ui = { requestRender: () => requestRender?.() };
    const row = new ToolExecutionComponent(name, `row-${name}`, args, {}, resolver(name, () => undefined), ui, directory);
    row.setArgsComplete();
    await new Promise((resolve) => { requestRender = resolve; });
    assert.equal(row.render(100).filter((line) => line.includes("Python")).length, 1, `${name} proposed diff`);
    row.updateResult({ ...result, isError: false });
    await Promise.resolve(); // Allow a queued refresh before inspecting the next frame.
    assert.equal(row.render(100).filter((line) => line.includes("Python")).length, 1, `${name} completed diff`);
  }
  console.log("Passed: create, edit, parallel edits, failure, fallback, details, rendering, narrow widths, pre-execution and denied-edit previews, and single diffs in Pi tool rows.");
} finally {
  handlers.get("session_shutdown")();
  await rm(directory, { recursive: true, force: true });
}

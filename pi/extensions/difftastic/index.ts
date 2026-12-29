// AI generated file, delete comment if you can vouch for the code
import { constants } from "node:fs";
import { access, mkdir, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import {
  createEditTool,
  createEditToolDefinition,
  createWriteTool,
  createWriteToolDefinition,
  type ExtensionAPI,
} from "@earendil-works/pi-coding-agent";
import { Box, Container, Text } from "@earendil-works/pi-tui";

const MAX_INPUT_BYTES = 1_000_000;

export default function difftastic(pi: ExtensionAPI): void {
  const previews = new Map<string, string>();

  async function preview(path: string, before: string | undefined, after: string, signal?: AbortSignal): Promise<string | undefined> {
    if (before === undefined || Buffer.byteLength(before) + Buffer.byteLength(after) > MAX_INPUT_BYTES) return;
    let directory: string | undefined;
    try {
      directory = await mkdtemp(join(tmpdir(), "pi-difftastic-"));
      // Keep the extension on both snapshots for syntax detection. mkdtemp is private (0700).
      const oldPath = join(directory, "before", basename(path));
      const newPath = join(directory, "after", basename(path));
      await mkdir(join(directory, "before"));
      await mkdir(join(directory, "after"));
      await Promise.all([writeFile(oldPath, before), writeFile(newPath, after)]);
      const result = await pi.exec("difft", [
        "--display", "inline", "--color", "always", "--width", "100",
        "--context", "3", "--", oldPath, newPath,
      ], { signal, timeout: 5_000, maxBuffer: 50_000 });
      if (!result.killed && !result.truncated && (result.code === 0 || result.code === 1)) {
        const output = result.stdout.replaceAll(oldPath, path).replaceAll(newPath, path).trimEnd();
        return output || undefined;
      }
    } catch {
      // Presentation must never turn a successful mutation into a failed tool call.
    } finally {
      if (directory) await rm(directory, { recursive: true, force: true }).catch(() => {});
    }
  }

  const edit = createEditToolDefinition(process.cwd());
  pi.registerTool({
    ...edit,
    async execute(id, args, signal, onUpdate, ctx) {
      let before: string | undefined;
      let after: string | undefined;
      let path = args.path;
      const tool = createEditToolDefinition(ctx.cwd, { operations: {
        access: (file) => access(file, constants.R_OK | constants.W_OK),
        readFile: async (file) => {
          const buffer = await readFile(file);
          if (buffer.length <= MAX_INPUT_BYTES) before = buffer.toString("utf8");
          return buffer;
        },
        writeFile: async (file, content) => {
          await writeFile(file, content, "utf8");
          path = file;
          after = content;
        },
      } });
      // Operations run inside the built-in per-file mutation queue, not in tool_call preflight.
      const result = await tool.execute(id, args, signal, onUpdate, ctx);
      if (after !== undefined) {
        const output = await preview(path, before, after, signal);
        if (output) previews.set(id, output);
      }
      return result;
    },
  });

  const write = createWriteToolDefinition(process.cwd());
  pi.registerTool({
    ...write,
    async execute(id, args, signal, onUpdate, ctx) {
      let before: string | undefined;
      let path = args.path;
      const tool = createWriteToolDefinition(ctx.cwd, { operations: {
        mkdir: async (directory) => { await mkdir(directory, { recursive: true }); },
        writeFile: async (file, content) => {
          try {
            const buffer = await readFile(file);
            if (buffer.length <= MAX_INPUT_BYTES) before = buffer.toString("utf8");
          } catch (error) {
            if ((error as NodeJS.ErrnoException).code === "ENOENT") before = "";
          }
          await writeFile(file, content, "utf8");
          path = file;
        },
      } });
      const result = await tool.execute(id, args, signal, onUpdate, ctx);
      const output = await preview(path, before, args.content, signal);
      if (output) previews.set(id, output);
      return result;
    },
  });

  pi.on("tool_result", (event) => {
    const output = previews.get(event.toolCallId);
    previews.delete(event.toolCallId);
    if (!output || event.isError) return;
    // Persist only the bounded rendered diff, preserving the built-in details and model content.
    const details = event.details && typeof event.details === "object" ? event.details : {};
    return { details: { ...details, difftastic: output } };
  });
  pi.on("session_shutdown", () => { previews.clear(); });

  async function proposedPreview(name: string, args: Record<string, unknown>, cwd: string): Promise<string | undefined> {
    if (typeof args.path !== "string") return;
    let before: string | undefined;
    let after: string | undefined;
    let path = args.path;
    try {
      if (name === "edit") {
        // Reuse Pi's matching, BOM and line-ending handling, but never write the target.
        const tool = createEditTool(cwd, { operations: {
          access: (file) => access(file, constants.R_OK),
          readFile: async (file) => {
            const buffer = await readFile(file);
            if (buffer.length <= MAX_INPUT_BYTES) before = buffer.toString("utf8");
            return buffer;
          },
          writeFile: async (file, content) => { path = file; after = content; },
        } });
        const input = tool.prepareArguments?.({ ...args }) ?? args;
        await tool.execute("difftastic-preview", input as Parameters<typeof tool.execute>[1]);
      } else if (typeof args.content === "string") {
        const tool = createWriteTool(cwd, { operations: {
          mkdir: async () => {},
          writeFile: async (file, content) => {
            path = file;
            after = content;
            try {
              const buffer = await readFile(file);
              if (buffer.length <= MAX_INPUT_BYTES) before = buffer.toString("utf8");
            } catch (error) {
              if ((error as NodeJS.ErrnoException).code === "ENOENT") before = "";
            }
          },
        } });
        await tool.execute("difftastic-preview", { path: args.path, content: args.content });
      }
      if (after !== undefined) return await preview(path, before, after);
    } catch {
      // Invalid or incomplete arguments retain the native preview/error display.
    }
  }

  pi.registerToolRenderer((name, next) => {
    const fallback = next();
    if (name !== "edit" && name !== "write") return fallback;
    return {
      renderShell: fallback?.renderShell,
      renderCall(args, theme, context) {
        const key = JSON.stringify([context.cwd, args]);
        if (context.argsComplete && !context.state.difftasticReady && context.state.difftasticProposal?.key !== key) {
          const proposal: { key: string; output?: string } = { key };
          context.state.difftasticProposal = proposal;
          void proposedPreview(name, args, context.cwd).then((output) => {
            if (context.state.difftasticProposal === proposal) {
              proposal.output = output;
              context.invalidate();
            }
          });
        }
        const proposed: unknown = context.state.difftasticProposal?.key === key
          ? context.state.difftasticProposal.output : undefined;
        // Keep the native preview until the read-only Difftastic calculation finishes.
        if (!context.state.difftasticReady && typeof proposed !== "string" && fallback?.renderCall) {
          return fallback.renderCall(args, theme, context);
        }
        const header = new Text(
          theme.fg("toolTitle", theme.bold(name)) + " " + theme.fg("accent", String(args.path ?? "")), 0, 0,
        );
        const body = fallback?.renderShell === "self"
          ? new Box(context.outputPad, 1, (text) => theme.bg(context.state.difftasticReady ? "toolSuccessBg" : "toolPendingBg", text))
          : new Container();
        body.addChild(header);
        if (!context.state.difftasticReady && typeof proposed === "string") {
          const lines = proposed.split("\n");
          const shown = context.expanded ? lines : lines.slice(0, 16);
          const hint = !context.expanded && lines.length > 16
            ? "\n" + theme.fg("dim", context.keyHint("app.tools.expand", "for full Difftastic diff")) : "";
          body.addChild(new Text(shown.join("\n") + hint, 0, 0));
        }
        return body;
      },
      renderResult(result, options, theme, context) {
        const output: unknown = result.details?.difftastic;
        const ready = !options.isPartial && !context.isError && typeof output === "string";
        if (Boolean(context.state.difftasticReady) !== ready) {
          context.state.difftasticReady = ready;
          // Pi is still composing this row. Invalidating synchronously rebuilds it
          // before the current pass appends its result, leaving two copies.
          queueMicrotask(() => context.invalidate());
        }
        if (ready && typeof output === "string") {
          const lines = output.split("\n");
          const shown = options.expanded ? lines : lines.slice(0, 16);
          const hint = !options.expanded && lines.length > 16
            ? "\n" + theme.fg("dim", context.keyHint("app.tools.expand", "for full Difftastic diff")) : "";
          return new Text(shown.join("\n") + hint, fallback?.renderShell === "self" ? context.outputPad : 0, 0);
        }
        return fallback?.renderResult?.(result, options, theme, context)
          ?? new Text(result.content.filter((item) => item.type === "text").map((item) => item.text).join("\n"), 0, 0);
      },
    };
  });
}

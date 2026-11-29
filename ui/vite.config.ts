import vue from "@vitejs/plugin-vue";
import type { Plugin } from "vite";
import { defineConfig } from "vitest/config";

/** `vite --mode stub`: the portal's GET routes answered from src/stub/data.ts, dev server only. */
async function stubApi(): Promise<Plugin> {
  const data = await import("./src/stub/data");
  const { memeSvgs } = await import("./src/stub/memes");
  const routes: [RegExp, (m: RegExpMatchArray) => unknown][] = [
    [/^\/api\/v1\/me$/, () => data.me],
    [/^\/api\/v1\/me\/identity$/, () => data.identity],
    [/^\/api\/v1\/me\/dashboard$/, () => data.home],
    [/^\/api\/v1\/daily$/, () => data.daily],
    [/^\/api\/v1\/me\/workspaces$/, () => data.workspaceList],
    [/^\/api\/v1\/me\/workspaces\/([^/]+)\/clone-check$/, (m) => data.cloneCheck(m[1] ?? "")],
    [/^\/api\/v1\/me\/workspaces\/([^/]+)$/, (m) => data.workspaceDetail(m[1] ?? "")],
    [/^\/api\/v1\/resources$/, () => data.bricks],
    [/^\/api\/v1\/resources\/[^/]+\/([^/]+)$/, (m) => data.brick(m[1] ?? "")],
    [/^\/api\/v1\/components$/, () => data.projects],
    [/^\/api\/v1\/components\/([^/]+)\/([^/]+)$/, (m) => data.project(m[1] ?? "", m[2] ?? "")],
    [/^\/api\/v1\/teams\/([^/]+)\/todo$/, (m) => data.teamTodo(m[1] ?? "")],
    [/^\/api\/v1\/self-service\/offers$/, () => data.offers],
  ];
  return {
    name: "weebo-stub-api",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const path = (req.url ?? "").split("?")[0] ?? "";
        if (path === "/stub/forgejo/authorize") {
          res.statusCode = 302;
          res.setHeader("location", data.forgejoBack((req.url ?? "").split("?")[1] ?? ""));
          res.end();
          return;
        }
        const svg = path.startsWith("/stub/") ? memeSvgs[path.slice("/stub/".length)] : undefined;
        if (svg !== undefined) {
          res.setHeader("content-type", "image/svg+xml");
          res.end(svg);
          return;
        }
        if (!path.startsWith("/api/") && !path.startsWith("/auth/")) {
          next();
          return;
        }
        const posts: Record<string, (body: unknown) => { status: number; body: unknown }> = {
          "/api/v1/self-service/render": data.render,
          "/api/v1/self-service/pull-requests": data.startPullRequest,
        };
        const post = req.method === "POST" ? posts[path] : undefined;
        if (post !== undefined) {
          let text = "";
          req.on("data", (chunk: Buffer) => {
            text += chunk.toString();
          });
          req.on("end", () => {
            let sent: unknown;
            try {
              sent = JSON.parse(text);
            } catch {
              sent = {};
            }
            const out = post(sent);
            res.setHeader("content-type", "application/json");
            res.statusCode = out.status;
            res.end(JSON.stringify(out.body));
          });
          return;
        }
        let body: unknown;
        for (const [re, answer] of routes) {
          const m = path.match(re);
          if (m !== null) {
            body = answer(m);
            break;
          }
        }
        res.setHeader("content-type", "application/json");
        res.statusCode = body === undefined ? 404 : 200;
        res.end(JSON.stringify(body ?? { error: "not found" }));
      });
    },
  };
}

export default defineConfig(async ({ mode }) => ({
  plugins: mode === "stub" ? [vue(), await stubApi()] : [vue()],
  test: { environment: "happy-dom" },
}));

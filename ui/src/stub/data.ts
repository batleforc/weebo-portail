// Stub answers for `task ui:stub` (vite --mode stub): the dashboard without
// a cluster. Loaded by vite.config.ts only, never bundled into the app.
// Typed against the generated client, so a contract change breaks vue-tsc here.
import { weeboBricks, weeboProjects } from "./weebo";
import type {
  BrickDetail,
  BrickPage,
  CloneCheck,
  Daily,
  HomeBlocks,
  Identity,
  Me,
  Project,
  ProjectCheck,
  ProjectPage,
  PullRequestStart,
  RenderError,
  Rendered,
  SelfServicePage,
  TeamTodo,
  Workspace,
  WorkspaceDetail,
  WorkspaceList,
} from "../client";

const CHE = "https://cde.dev.weebo.poc";
const NOW = new Date().toISOString();
const MOUNT =
  'Detected unrecoverable event FailedMount 25 times: MountVolume.MountDevice failed for volume "pvc-1" : rpc error: code = Internal desc = volume pvc-1 is not ready for workloads';

export const me: Me = { email: "max@weebo.internal", groups: ["weebo_user", "weebo_moderator"], expiresAt: new Date(Date.now() + 8 * 3600_000).toISOString(), dashboard: true, selfService: true, plugins: [] };

export const identity: Identity = {
  email: me.email,
  username: "batleforc",
  sub: "CgNtYXgSBXdlZWJv",
  groups: ["weebo_admin", "batleforc"],
  expiresAt: me.expiresAt,
  cluster: { username: "labsso:max@weebo.internal", groups: ["labsso:batleforc", "system:authenticated"] },
};

const ok = (name: string, reason: string): ProjectCheck => ({ name, value: "ok", reason, message: "" });

function ws(name: string, over: Partial<Workspace> = {}): Workspace {
  return {
    name,
    // RFC 0016: the dev image, and the mirror the hardening mounted.
    image: "registry.weebo.poc/weebo/weebodevimage",
    mirror: true,
    phase: "Running",
    state: "running",
    since: "2026-11-29T08:12:00Z",
    message: null,
    checks: [ok("workspace-failed", "NotFailed"), ok("workspace-dormant", "NotStopped"), ok("workspace-contract", "Current"), ok("workspace-volume", "Room")],
    diagnostics: [],
    open: { kind: "ide", url: `${CHE}/max/${name}/3100/` },
    volume: { pvc: `storage-${name}`, size: 10 * 1024 ** 3, percent: 41 },
    ...over,
  };
}

const workspaces: Workspace[] = [
  ws("weebodevimagekubedock", {
    phase: "Failed",
    state: "failed",
    message: MOUNT,
    checks: [{ name: "workspace-failed", value: "todo", reason: "Failed", message: "" }, ok("workspace-contract", "Current")],
    diagnostics: [{ name: "volume-mount-failed", source: "message", raw: MOUNT }],
    open: { kind: "start", url: `${CHE}/dashboard/#/ide/dev-ws-max/weebodevimagekubedock` },
  }),
  ws("weebo-portail", {
    checks: [ok("workspace-failed", "NotFailed"), ok("workspace-contract", "Current"), { name: "workspace-volume", value: "watch", reason: "AlmostFull", message: "93 %" }],
    volume: { pvc: "storage-weebo-portail", size: 20 * 1024 ** 3, percent: 93 },
  }),
  ws("weebo-dotfiles-che", { state: "starting", phase: "Starting", since: NOW, repos: ["git.weebo.poc/batleforc/weebo-dotfiles-che"] }),
  ws("weebo-si", {
    phase: "Stopped",
    state: "stopped",
    since: "2026-10-19T09:00:00Z",
    checks: [{ name: "workspace-dormant", value: "watch", reason: "Dormant", message: "stopped since 2026-10-19T09:00:00Z" }, { name: "workspace-contract", value: "watch", reason: "Outdated", message: "" }],
    open: { kind: "start", url: `${CHE}/dashboard/#/ide/dev-ws-max/weebo-si` },
  }),
];

export const workspaceList: WorkspaceList = { namespace: "dev-ws-max", cheUrl: CHE, items: workspaces, truncated: false, hostBrick: "che", mirrorBrick: "batlehub" };

export function workspaceDetail(name: string): WorkspaceDetail | undefined {
  const workspace = workspaces.find((w) => w.name === name);
  if (workspace === undefined) {
    return undefined;
  }
  return {
    workspace,
    namespace: "dev-ws-max",
    contractReason: workspace.name === "weebo-si" ? "devfile older than the platform contract v3" : null,
    dwocPin: null,
    imageRewrite: "tools=quay.io/devfile/universal-developer-image",
    requested: { networkProfiles: ["dev-registries"], teamTools: ["kubedock"], endpointAccess: ["public"] },
    quota: [
      { resource: "requests.storage", used: "30Gi", hard: "50Gi" },
      { resource: "limits.memory", used: "12Gi", hard: "16Gi" },
      { resource: "limits.cpu", used: "6", hard: "8" },
    ],
    events: workspace.state === "failed" ? [{ at: "2026-11-29T08:40:00Z", kind: "Warning", reason: "FailedMount", message: MOUNT }] : [],
  };
}

export function cloneCheck(name: string): CloneCheck {
  if (name === "weebo-portail") {
    return {
      container: "project-clone",
      outcome: "read",
      diagnostic: "clone-volume-full",
      log: "Cloning into '/projects/weebo-portail'...\nremote: Enumerating objects: 4211, done.\nfatal: write error: No space left on device\nfatal: fetch-pack: invalid index-pack output\nfailed to clone https://***@git.weebo.poc/weebo/weebo-portail.git",
    };
  }
  return { container: "project-clone", outcome: "read", diagnostic: null, log: "Cloning into '/projects/" + name + "'...\ndone." };
}

const todo = (name: string, checks: ProjectCheck[]): HomeBlocks["todo"][number] => ({ namespace: "team-weebo", name, title: name, checks });

export const home: HomeBlocks = {
  truncated: false,
  alerts: {
    items: [
      {
        namespace: "team-weebo",
        name: "weebo-portail",
        kind: "project",
        team: "weebo",
        alert: { source: "am", name: "HighErrorRate", severity: "critical", since: NOW, summary: null, link: null, stale: false },
      },
      {
        namespace: "catalog-public",
        name: "dex",
        kind: "brick",
        team: null,
        alert: { source: "am", name: "DexLatencyHigh", severity: "warning", since: NOW, summary: null, link: null, stale: false },
      },
    ],
    silent: ["grafana"],
    truncated: false,
  },
  todo: [
    todo("weebodevimage", [
      { name: "argocd", value: "todo", reason: "Degraded", message: "che-user-batleforc-test" },
      { name: "runtime-pinned", value: "watch", reason: "Unpinned", message: "node" },
    ]),
    todo("weebo-portail", [{ name: "mirror", value: "watch", reason: "NotSameCommit", message: "github en retard" }]),
  ],
  failing: [
    { namespace: "team-weebo", name: "weebodevimage", status: "build-image", branch: "main", commit: "3f9c2a1", link: "https://git.weebo.poc/batleforc-org/WeeboDevImage/actions/runs/412" },
    { namespace: "team-weebo", name: "dev-cli", status: "clippy", branch: "main", commit: "a17e0bd", link: "https://github.com/batleforc/dev-cli/actions/runs/1" },
  ],
};

const fresh = { stale: false, updatedAt: NOW };

// The platform's 61 bricks and the public projects (`weebo.ts`).
export const bricks: BrickPage = {
  catalog: fresh,
  next: null,
  items: weeboBricks,
};

export function brick(name: string): BrickDetail | undefined {
  const b = bricks.items.find((i) => i.name === name);
  return b === undefined ? undefined : { brick: b, namespace: "catalog-public", global: true, build: null, operations: null, warnings: [] };
}

export const projects: ProjectPage = {
  catalog: fresh,
  truncated: false,
  items: [
    {
      namespace: "team-weebo", name: "weebodevimage", title: "Weebo Dev Image", team: "weebo", forges: ["forgejo", "github"], ready: true, reason: null, shared: false,
      description: "Image de développement des workspaces Weebo.", type: "service", lifecycle: "production", head: "3f9c2a1d5e6f70819a2b3c4d5e6f708192a3b4c5",
      checks: [{ name: "argocd", value: "todo" }, { name: "runtime-pinned", value: "watch" }],
      build: { statuses: 2, failed: 1, pending: 0 },
      // RFC 0014: one brick, one unresolved reference.
      descriptorName: "WeeboDevImage",
      system: "weebo-dev",
      facets: [{ source: "argocd", name: "weebodevimage" }, { source: "angos", name: "weebo/weebodevimage" }],
      deploy: [{ name: "weebodevimage", state: "notComparable", version: null, deployedAt: "2026-11-27T11:00:00Z" }],
      relations: [
        { type: "dependsOn", kind: "resource", name: "forgejo" },
        { type: "dependsOn", kind: "component", name: "weebo-base" },
        { type: "dependsOn", kind: "component", team: "batlehub", name: "batlehub" },
        { type: "dependsOn", kind: "component", team: "mobile", name: "app-mobile" },
      ],
    },
    {
      namespace: "team-weebo", name: "weebo-portail", title: "Weebo Portail", team: "weebo", forges: ["forgejo"], ready: true, reason: null, shared: false,
      description: "Portail de la plateforme.", type: "service", lifecycle: "production", head: "bde2925b4cfe203e229c1e2347fb7b795341d63c",
      checks: [ok("argocd", "SyncedHealthy"), { name: "mirror", value: "watch", reason: "NotSameCommit", message: "" }],
      build: { statuses: 3, failed: 0, pending: 0 },
      apis: ["portal-api"],
      system: "portail",
      relations: [{ type: "dependsOn", kind: "component", name: "weebodevimage" }],
      // RFC 0017: behind by its chart, its dev Application up to date.
      repoKeys: ["git.weebo.poc/batleforc-org/weebo-portail"],
      deploy: [
        { name: "weebo-portail", state: "behind", version: "v0.6.0", deployedAt: "2026-11-30T19:40:00Z" },
        { name: "weebo-portail-dev", state: "upToDate", version: "a1b2c3d", deployedAt: "2026-12-03T10:58:00Z" },
      ],
    },
    {
      namespace: "team-weebo", name: "dev-cli", title: "dev-cli", team: "weebo", forges: [], ready: false, reason: "OwnerNotConfirmed", shared: false,
      description: null, type: null, lifecycle: null, head: null, checks: [], build: { statuses: 1, failed: 1, pending: 0 },
    },
    ...weeboProjects,
  ],
};

export function project(namespace: string, name: string): Project | undefined {
  const p = projects.items.find((i) => i.namespace === namespace && i.name === name);
  if (p === undefined) {
    return undefined;
  }
  const checks = home.todo.find((t) => t.name === name)?.checks ?? [ok("argocd", "SyncedHealthy")];
  return {
    namespace,
    name,
    title: p.title ?? null,
    team: p.team ?? null,
    ready: p.ready ?? null,
    reason: p.reason ?? null,
    message: p.ready === false ? "catalog-info.yaml does not name team weebo as owner" : null,
    description: "Image de développement des workspaces Weebo.",
    type: "service",
    lifecycle: "production",
    system: "weebo-dev",
    visibility: "internal",
    tags: ["devfile", "container"],
    links: [{ title: "Documentation", url: "https://docs.weebo.poc" }],
    sharedWith: [],
    warnings: [],
    eolShown: false,
    exposedHosts: [],
    panels: [],
    interfaces: [],
    checks,
    locations: [
      { forge: "forgejo", slug: `batleforc-org/${name}`, url: `https://git.weebo.poc/batleforc-org/${name}`, confirmed: true, defaultBranch: "main", head: "3f9c2a1", visibility: "public" },
      { forge: "github", slug: `batleforc/${name}`, url: `https://github.com/batleforc/${name}`, confirmed: true, defaultBranch: "main", head: "1b0e9d4", mirrorOf: null, behind: "forgejo", visibility: "public" },
    ],
    // RFC 0017 §4.5: behind with its compare link, up to date, pinned on a tag, not comparable, unknown;
    // phase 2: a chart one version behind, an image running several versions.
    deployments: [
      {
        name, source: "argocd", sync: "OutOfSync", health: "Degraded", link: `https://argo.weebo.poc/applications/argocd/${name}`,
        revision: "3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5", deployedAt: "2026-12-02T23:10:04Z", via: "commit", state: "behind", stateReason: null,
        trackedRef: "develop", pinned: false, compareUrl: `https://git.weebo.poc/batleforc-org/${name}/compare/3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5...develop`,
      },
      {
        name: `${name}-dev`, source: "argocd", sync: "Synced", health: "Healthy", link: `https://argo.weebo.poc/applications/argocd/${name}-dev`,
        revision: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678", deployedAt: "2026-12-03T10:58:00Z", via: "commit", state: "upToDate", stateReason: null,
        trackedRef: "main", pinned: false, compareUrl: null,
      },
      {
        name: "cache", source: "argocd", sync: "Synced", health: "Healthy", link: null,
        revision: "3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5", deployedAt: "2026-11-30T19:40:00Z", via: "commit", state: "behind", stateReason: null,
        trackedRef: "v2.1.0", pinned: true, compareUrl: `https://git.weebo.poc/batleforc-org/${name}/compare/3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5...main`,
      },
      {
        name: "weebo-portail", source: "argocd", sync: "Synced", health: "Healthy", link: null,
        revision: null, deployedAt: "2026-11-30T19:40:00Z", via: "chart", state: "behind", stateReason: null,
        trackedRef: "main", pinned: false, compareUrl: `https://git.weebo.poc/batleforc-org/${name}/compare/v0.6.0...main`,
        deployed: { tag: "v0.6.0", commit: "1e313a5f0c9b8a7d6e5f4a3b2c1d0e9f8a7b6c5d" }, newerTags: ["v0.7.0"],
      },
      {
        name: "api", source: "argocd", sync: "OutOfSync", health: "Healthy", link: null,
        revision: null, deployedAt: "2026-12-01T10:15:00Z", via: "image", state: "upToDate", stateReason: null,
        trackedRef: "main", pinned: false, compareUrl: null,
        deployed: { tag: "v1.4.0", commit: "dc14ccc0a1b2c3d4e5f60718293a4b5c6d7e8f90" }, mixed: true,
      },
      {
        name: "weebo-notify", source: "argocd", sync: "Synced", health: "Healthy", link: null,
        revision: null, deployedAt: "2026-12-01T08:00:00Z", via: null, state: "notComparable", stateReason: "noProjectSource",
        trackedRef: null, pinned: false, compareUrl: null,
      },
      {
        name: "worker", source: "argocd", sync: "Synced", health: "Healthy", link: null,
        revision: null, deployedAt: "2026-12-01T09:30:00Z", via: "image", state: "unknown", stateReason: null,
        trackedRef: "main", pinned: false, compareUrl: null, deployed: { tag: "v2.0.1", commit: null },
      },
    ],
    facetsOmitted: { total: 2, upToDate: 2 },
    technologies: [
      { name: "rust", version: "1.93.0", source: "mise.lock" },
      { name: "node", version: "24", source: "mise.toml" },
    ],
    build: {
      branch: "main",
      commit: "3f9c2a1",
      permissionMissing: false,
      checks: [{ name: "ci", value: "todo", reason: "Failing", message: "build-image" }],
      statuses: [
        { name: "build-image", state: "failure", lint: false, date: NOW, link: home.failing?.[0]?.link ?? null },
        { name: "clippy", state: "success", lint: true, date: NOW, link: null },
      ],
    },
    operations: {
      alerts: [
        { source: "am", name: "HighErrorRate", severity: "critical", since: NOW, summary: "5xx above 5 %", link: "https://alertmanager.weebo.poc/#/alerts", stale: false },
        { source: "gatus", name: "api", severity: "warning", since: NOW, summary: null, link: null, stale: false },
      ],
      alertsTruncated: 0,
      alertsUnmatched: 0,
      alertConditions: [],
      // RFC 0017 §4.5: weebo-portail's own CHANGELOG.md (cocogitto), cleaned as the operator does.
      changes: [
        {
          applications: ["weebo-portail"], source: "changelog", via: "chart", commit: "1e313a5f0c9b8a7d6e5f4a3b2c1d0e9f8a7b6c5d", trackedRef: "main",
          compareUrl: `https://git.weebo.poc/batleforc-org/${name}/compare/v0.6.0...main`,
          deployed: {
            title: "v0.6.0 - 2026-11-30",
            body: "Features\n- (catalog) technologies found in the tree, package.json read (RFC 0014 phase 3) - (1e313a5) - Max Batleforc, Claude Opus 5.5\nBug Fixes\n- (deps) sha2 0.11.2 was yanked, take 0.11.3 - (73a92d1) - Max Batleforc, Claude Opus 5.5",
          },
          pending: [{
            title: "v0.7.0 - 2026-11-30",
            body: "Features\n- (auth) come back to the asked page after signing in (RFC 0015 phase 3) - (dc14ccc) - Max Batleforc, Claude Opus 5.5\n- (catalog) a brick says what it uses (RFC 0016 phase 1) - (da2388f) - Max Batleforc, Claude Opus 5.5",
          }],
          pendingTruncated: false,
        },
        {
          applications: [`${name}-dev`], source: "changelog", via: "commit", commit: "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678", trackedRef: "main",
          compareUrl: `https://git.weebo.poc/batleforc-org/${name}/compare/a1b2c3d4e5f60718293a4b5c6d7e8f9012345678...main`,
          deployed: { title: "v0.7.0 - 2026-11-30", body: "Features\n- (ui) a graph that scales, overview and centred view (RFC 0015 phase 1) - (e208476) - Max Batleforc, Claude Opus 5.5" },
          pending: [], pendingTruncated: false,
        },
        {
          applications: [name, "cache"], source: null, via: "commit", commit: "3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5", trackedRef: "develop",
          compareUrl: `https://git.weebo.poc/batleforc-org/${name}/compare/3f2a9c1d5e6f70819a2b3c4d5e6f708192a3b4c5...develop`,
          deployed: null, pending: [], pendingTruncated: false,
        },
      ],
      changeConditions: [],
      alertSources: [
        { id: "am", readAt: NOW, fresh: true },
        { id: "gatus", readAt: NOW, fresh: true },
      ],
      dashboardUrl: `https://clickstack.weebo.poc/search?service=${name}`,
      links: [
        { title: "Supervision", url: `https://clickstack.weebo.poc/search?service=${name}` },
        { title: "Tableau Grafana", url: `https://grafana.weebo.poc/d/app?var-ns=team-weebo&var-app=${name}` },
      ],
    },
  };
}

export function teamTodo(team: string): TeamTodo | undefined {
  return team === "weebo" ? { team, catalog: fresh, truncated: false, items: home.todo } : undefined;
}

// Synthetic: the memes are SVG drawn for the stub, served by vite from public/stub/.
export const daily: Daily = {
  message: "Maintenance Longhorn ce soir de 20 h à 21 h : sauvegardez vos workspaces.",
  messageBy: "l'admin",
  memes: [
    { src: "/stub/meme-ci.svg", alt: "Un visage pixel impassible, légendé « quand la CI passe du premier coup ».", by: "team weebo" },
    { src: "/stub/meme-friday.svg", alt: "Un serveur en flammes, légendé « déployer un vendredi à 17 h ».", by: "l'admin" },
  ],
};

// RFC 0010 §4.5: three teams. weebo: `component` open, its repository not
// protected (the « à faire » banner, no Forgejo link); mobile: nothing open
// (the empty line); portail: `component` open and protected (the link).
const field = (path: string, label: string, type: string, required: boolean, values: string[] = [], def: string | null = null) => ({
  path, label, type, required, values, default: def, min: null, max: null, names: [], sameAs: null,
});

export const offers: SelfServicePage = {
  teams: ["mobile", "portail", "weebo"],
  truncated: false,
  stale: false,
  forgeUrl: "https://git.weebo.poc",
  pullRequests: { ready: true },
  login: "max",
  teamRepos: [
    { team: "mobile", repo: "mobile/platform", protected: true },
    { team: "portail", repo: "portail/platform", protected: true },
    { team: "weebo", repo: "weebo/platform", protected: false },
  ],
  paths: [],
  offers: [
    {
      id: "component",
      title: "Déclarer un projet",
      group: "catalog.weebo.io",
      kind: "Component",
      fields: [
        field("metadata.name", "Nom", "dns-label", true),
        field("spec.locations[0].forge", "Forge", "enum", false, ["forgejo", "github", "gitlab"], "forgejo"),
        field("spec.locations[0].slug", "Dépôt", "slug", true),
        field("spec.visibility", "Visibilité", "enum", false, ["Team", "Public"], "Team"),
      ],
      teams: [
        { team: "mobile", open: false, reason: "NotInAppProject" },
        { team: "portail", open: true, reason: "Open" },
        { team: "weebo", open: true, reason: "Open" },
      ],
    },
    {
      id: "forgejo-organization",
      title: "Créer une organisation Forgejo",
      group: "forgejo.weebo.io",
      kind: "ForgejoOrganization",
      fields: [field("metadata.name", "Nom", "dns-label", true)],
      teams: [
        { team: "mobile", open: false, reason: "NotInAppProject" },
        { team: "portail", open: false, reason: "CrdMissing" },
        { team: "weebo", open: false, reason: "NotInAppProject" },
      ],
    },
  ],
};

/** `render`: a slug without « / » is the CRD's refusal (§6.P.4), else the object. */
export function render(body: unknown): { status: number; body: Rendered | RenderError } {
  const b = typeof body === "object" && body !== null ? body : {};
  const team = "team" in b && typeof b.team === "string" ? b.team : "";
  const values = "values" in b && typeof b.values === "object" && b.values !== null ? b.values : {};
  const get = (k: string): string => (k in values ? String(Object.entries(values).find(([key]) => key === k)?.[1] ?? "") : "");
  if (team === "") {
    return { status: 400, body: { error: "team_required", reason: null, fields: [] } };
  }
  const name = get("metadata.name");
  const slug = get("spec.locations[0].slug");
  if (!slug.includes("/")) {
    return {
      status: 400,
      body: {
        error: "schema",
        reason: null,
        fields: [{ field: "spec.locations[0].slug", at: null, message: "Dépôt doit s'écrire propriétaire/nom.", raw: `"${slug}" does not match "^[A-Za-z0-9][A-Za-z0-9_.-]{0,99}/[A-Za-z0-9][A-Za-z0-9_.-]{0,99}$"` }],
      },
    };
  }
  const file = `selfservice-component-${name}.yaml`;
  const repo = `${team}/platform`;
  return {
    status: 200,
    body: {
      offer: "component",
      team,
      file,
      teamRepo: repo,
      yaml: `apiVersion: catalog.weebo.io/v1alpha1\nkind: Component\nmetadata:\n  name: ${name}\n  namespace: team-${team}\nspec:\n  locations:\n  - forge: ${get("spec.locations[0].forge")}\n    slug: ${slug}\n  visibility: ${get("spec.visibility")}\n`,
      newFileUrl: team === "weebo" ? null : `https://git.weebo.poc/${repo}/_new/main/?filename=${file}`,
      notChecked: ["cel"],
    },
  };
}

/**
 * Phase 2 (RFC 0010 §4.2), without Forgejo: the authorization URL is the
 * stub's own `/stub/forgejo/authorize`, which sends the browser straight
 * back with an outcome chosen by the name typed: `admin-…` (admin account),
 * `autre-…` (another login), `deja-…` (already declared), `panne-…`
 * (Forgejo down), anything else a pull request #12.
 */
export function startPullRequest(body: unknown): { status: number; body: PullRequestStart | RenderError } {
  const out = render(body);
  const r = out.body;
  if (!("yaml" in r)) {
    return { status: out.status, body: r };
  }
  if (r.newFileUrl === null) {
    return { status: 409, body: { error: "unprotected", reason: null, fields: [] } };
  }
  const name = r.file.replace(/^selfservice-component-/, "").replace(/\.yaml$/, "");
  const outcome = name.startsWith("admin-") ? "admin" : name.startsWith("autre-") ? "login_mismatch" : name.startsWith("deja-") ? "already" : name.startsWith("panne-") ? "forge_down" : "ok";
  return {
    status: 200,
    body: {
      authorizeUrl: `/stub/forgejo/authorize?outcome=${outcome}&offer=${r.offer}`,
      file: r.file,
      teamRepo: r.teamRepo,
      title: `Self-service : Component ${name} (team ${r.team})`,
    },
  };
}

/** Forgejo's authorization, then the callback's redirect, in one hop. */
export function forgejoBack(query: string): string {
  const q = new URLSearchParams(query);
  const outcome = q.get("outcome") ?? "error";
  const offer = q.get("offer") ?? "";
  const pr = outcome === "ok" ? "&pr=12" : "";
  return `/self-service/${encodeURIComponent(offer)}?selfservice=${encodeURIComponent(outcome)}${pr}`;
}

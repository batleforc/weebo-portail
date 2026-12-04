// The stub at platform scale (`task ui:stub`): the 61 Argo CD Applications
// of weebo-si as bricks (weebo-si `51f3c2b`, `2.argo`), its 9 database
// instances as bricks of their own (the `database` Application deploys only
// their operators; each chart declares its own instance), and the **public**
// repositories of batleforc and batlehub as projects. Private repositories
// are left out on purpose: this file is published with the repository.
// Relations, facets and checks are invented, plausible, to exercise the
// graph (RFC 0015): cross-team uses, a hub (Argo CD), an unresolved one.
import type { Brick, ProjectCheck, ProjectRelation, ProjectSummary } from "../client";

const GIT = "https://git.weebo.poc";

/** weebo-si's Applications, `error-pages-{{ $variant }}` read as `error-pages`; and Argo CD, which deploys them. */
const APPS = [
  "angos", "argocd", "auth", "auth-app", "authentik", "authentik-operator", "batlehub", "batlehub-app", "cert-manager", "che", "che-app",
  "che-app-bis", "clickhouse-operator", "clickstack", "clickstack-preauth", "cnpg-operator", "database", "database-app",
  "devworkspace-operator", "dex", "eclipse-che-operator", "error-pages", "external-secrets", "forgejo", "forgejo-app", "hook",
  "hook-app", "ingress", "ingress-app", "kubearmor", "kubearmor-app", "kubearmor-operator", "kyverno", "local-storage",
  "longhorn", "mail", "main-storage", "mongodb-operator", "monitoring", "obi", "openbao-spaces", "otel-cluster", "otel-node",
  "s3-operator", "snapshot-crds", "terra-authentik", "terra-vault", "traefik", "trust-manager", "valkey-operator", "vault",
  "vault-app", "vault-operator", "vault-webhook", "vpn", "weebo-angos", "weebo-batlehub", "weebo-forgejo", "weebo-openbao",
  "weebo-si-endpoint-gateway", "weebo-si-hardening-config", "weebo-si-hardening-operator",
];

const TITLES: Record<string, string> = {
  argocd: "Argo CD", che: "Eclipse Che", forgejo: "Forgejo", dex: "Dex", authentik: "Authentik", batlehub: "BatleHub",
  angos: "Angos", traefik: "Traefik", vault: "Vault", kyverno: "Kyverno", longhorn: "Longhorn", monitoring: "Monitoring",
  database: "Database (opérateurs)", clickstack: "ClickStack", kubearmor: "KubeArmor", mail: "Mail", vpn: "VPN (Netbird)",
};

/** A few bricks that ask for something, the rest synced and healthy. */
const STATES: Record<string, [string, string]> = {
  monitoring: ["OutOfSync", "Degraded"],
  kubearmor: ["OutOfSync", "Healthy"],
  clickstack: ["Synced", "Progressing"],
  "che-app-bis": ["OutOfSync", "Missing"],
};

const LINKS: Record<string, string> = { forgejo: GIT, che: "https://cde.dev.weebo.poc", argocd: "https://argo.weebo.poc", batlehub: "https://hub.weebo.poc" };

/** The instances, as weebo-si declares them: `kind`, CR name, the chart that declares it. */
const DATABASES: [string, string, string][] = [
  ["authentik-pg", "PostgreSQL · authentik", "auth/main"],
  ["batlehub-pg", "PostgreSQL · batlehub", "batlehub"],
  ["forgejo-pg", "PostgreSQL · forgejo", "forgejo"],
  ["stalwart", "PostgreSQL · stalwart (mail)", "mail"],
  ["angos-valkey", "Valkey · angos", "angos"],
  ["batlehub-valkey", "Valkey · batlehub", "batlehub"],
  ["clickstack-clickhouse", "ClickHouse · clickstack", "clickstack"],
  ["clickstack-mongodb", "MongoDB · clickstack", "clickstack"],
  ["s3-main", "S3 (RustFS) · main", "database/sub"],
];

const databases: Brick[] = DATABASES.map(([name, title]) => ({
  namespace: "catalog-public",
  name,
  title,
  owner: "platform",
  sync: "Synced",
  health: name === "stalwart" ? "Progressing" : "Healthy",
  link: null,
}));

/**
 * RFC 0016: what each Application's `catalog.weebo.io/depends-on` would say
 * (invented, plausible). The database instances are stub-only nodes: the
 * product keeps them out (RFC 0016 decision 4).
 */
const DEPENDS_ON: Record<string, string[]> = {
  che: ["dex", "eclipse-che-operator", "devworkspace-operator", "traefik"],
  argocd: ["forgejo", "dex", "vault"],
  forgejo: ["forgejo-pg", "dex", "traefik", "mail"],
  auth: ["authentik-pg", "authentik"],
  dex: ["authentik"],
  batlehub: ["batlehub-pg", "batlehub-valkey", "s3-main", "traefik"],
  angos: ["angos-valkey", "s3-main"],
  mail: ["stalwart", "traefik"],
  clickstack: ["clickstack-clickhouse", "clickstack-mongodb", "otel-cluster"],
  monitoring: ["clickstack", "otel-node"],
  vault: ["vault-operator", "external-secrets"],
  "weebo-si-hardening-operator": ["kyverno", "kubearmor", "che"],
};

const SI_REPO = "git.batleforc.fr/batleforc/weebo-si";
/** RFC 0017: when weebo-si last deployed some of its bricks; the rest with the last sync. */
const SI_DEPLOYED: Record<string, string> = {
  monitoring: "2026-11-28T08:12:40Z", che: "2026-12-01T17:03:22Z", kubearmor: "2026-11-29T21:45:00Z",
  "weebo-si-endpoint-gateway": "2026-11-25T14:30:00Z", argocd: "2026-12-03T10:52:10Z", traefik: "2026-12-03T10:52:10Z",
};
const siAt = (name: string): string => SI_DEPLOYED[name] ?? "2026-12-02T23:10:04Z";

const apps: Brick[] = APPS.map((name) => {
  const [sync, health] = STATES[name] ?? ["Synced", "Healthy"];
  return {
    namespace: "catalog-public",
    name,
    title: TITLES[name] ?? name,
    owner: "platform",
    sync,
    health,
    link: LINKS[name] ?? null,
    // RFC 0017: weebo-si's repository deploys every brick (« Déployée par weebo-si »).
    revision: head(name),
    deployedAt: siAt(name),
    deployedFrom: SI_REPO,
    ...(DEPENDS_ON[name] === undefined ? {} : { relations: (DEPENDS_ON[name] ?? []).map((n) => ({ type: "dependsOn" as const, kind: "resource" as const, name: n })) }),
  };
});

export const weeboBricks: Brick[] = [...apps, ...databases];

const ok = (name: string, reason: string): ProjectCheck => ({ name, value: "ok", reason, message: "" });
const todo = (name: string, reason: string, message = ""): ProjectCheck => ({ name, value: "todo", reason, message });
const watch = (name: string, reason: string, message = ""): ProjectCheck => ({ name, value: "watch", reason, message });

const dep = (name: string, team?: string): ProjectRelation => ({ type: "dependsOn", kind: "component", name, ...(team === undefined ? {} : { team }) });
const res = (name: string): ProjectRelation => ({ type: "dependsOn", kind: "resource", name });
const uses = (name: string, team?: string): ProjectRelation => ({ type: "consumesApi", kind: "api", name, ...(team === undefined ? {} : { team }) });
const provides = (name: string): ProjectRelation => ({ type: "providesApi", kind: "api", name });

/** A stable fake commit per name. */
function head(name: string): string {
  let h = 2166136261;
  for (const c of name) {
    h = Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0;
  }
  return (h.toString(16).padStart(8, "0").repeat(5)).slice(0, 40);
}

type Spec = {
  name: string;
  team: "weebo" | "batlehub" | "perso";
  description: string;
  type?: string;
  system?: string;
  relations?: ProjectRelation[];
  apis?: string[];
  facets?: { source: string; name: string }[];
  checks?: ProjectCheck[];
  build?: { statuses: number; failed: number; pending: number };
  forges?: string[];
  /** RFC 0017: repository keys, versions and states. */
  more?: Pick<ProjectSummary, "repoKeys" | "deploy" | "facetsOmitted">;
};

const SPECS: Spec[] = [
  // Team weebo: the dev environment.
  { name: "weebo-base", team: "weebo", description: "Image de base des images Weebo.", type: "library", system: "weebo-dev", facets: [{ source: "angos", name: "weebo/weebo-base" }], checks: [ok("runtime-pinned", "Pinned")] },
  { name: "weebo-os", team: "weebo", description: "Le système des postes Weebo.", type: "service", system: "weebo-dev", relations: [dep("weebo-base")], checks: [watch("runtime-pinned", "Unpinned", "node latest (Containerfile)")] },
  { name: "weebo-che-project", team: "weebo", description: "Weebo Eclipse Che project wrapper, minimal conf based on the che-min-m.", type: "library", system: "weebo-dev", relations: [dep("weebodevimage"), dep("weebo-dotfiles-che"), res("che")] },
  { name: "weebo-dotfiles-che", team: "weebo", description: "Les dotfiles des workspaces Che.", type: "library", system: "weebo-dev", relations: [dep("weebo-dotfiles-nvim")] },
  { name: "weebo-dotfiles-nvim", team: "weebo", description: "La configuration Neovim.", type: "library", system: "weebo-dev" },
  { name: "dev-cli-lib", team: "weebo", description: "La bibliothèque de Dev_Cli.", type: "library", system: "weebo-dev", checks: [ok("runtime-eol", "Maintained")] },
  { name: "devcomposefile", team: "weebo", description: "Convert Docker Compose files into Devfile.", type: "tool", system: "weebo-dev", relations: [res("che")], forges: ["github"] },
  { name: "weebodevhub", team: "weebo", description: "Le hub du dev environment.", type: "website", system: "weebo-dev", relations: [uses("portal-api")], checks: [todo("runtime-eol", "EolPastGrace", "node 18 end of life since 2025-04-30")] },
  { name: "weebo-skillsagent", team: "weebo", description: "Les skills des agents Weebo, liés par wska.", type: "tool", system: "weebo-dev", relations: [dep("weebodevimage")] },
  // Team weebo: notifications.
  { name: "weebo-notify-v2", team: "weebo", description: "Le service de notification.", type: "service", system: "notify", relations: [provides("notify-api")], build: { statuses: 3, failed: 0, pending: 1 } },
  { name: "weebo-notify", team: "weebo", description: "Kubernetes operator for weebo-notify, built on weebo-operator-kit.", type: "operator", system: "notify", relations: [dep("weebo-notify-v2")] },
  { name: "weebo-che-notify", team: "weebo", description: "Give IA harness the capability needed to notify the user.", type: "tool", system: "notify", relations: [uses("notify-api"), res("che")] },
  // Team weebo: the platform.
  { name: "weebo-si", team: "weebo", description: "L'env de Dev Presque Parfait.", type: "service", system: "weebo-si", relations: [dep("weebo-si-hardening"), dep("proxyauthk8s"), dep("weebo-git-gate"), res("argocd"), res("forgejo"), res("vault"), res("traefik")], checks: [watch("mirror", "NotSameCommit")],
    // RFC 0017: a few bricks behind develop, one unknown, one not comparable,
    // the rest up to date or left out of the 32 and up to date.
    more: {
      repoKeys: ["git.batleforc.fr/batleforc/weebo-si"],
      deploy: [
        { name: "forgejo", state: "behind", version: head("forgejo").slice(0, 7), deployedAt: "2026-12-02T23:10:04Z" },
        { name: "monitoring", state: "behind", version: head("monitoring").slice(0, 7), deployedAt: siAt("monitoring") },
        { name: "che", state: "behind", version: head("che").slice(0, 7), deployedAt: siAt("che") },
        { name: "kubearmor", state: "unknown", version: head("kubearmor").slice(0, 7), deployedAt: siAt("kubearmor") },
        { name: "weebo-si-endpoint-gateway", state: "notComparable", version: head("weebo-si-endpoint-gateway").slice(0, 7), deployedAt: siAt("weebo-si-endpoint-gateway") },
        { name: "argocd", state: "upToDate", version: head("argocd").slice(0, 7), deployedAt: siAt("argocd") },
        { name: "traefik", state: "upToDate", version: head("traefik").slice(0, 7), deployedAt: siAt("traefik") },
      ],
      facetsOmitted: { total: 2, upToDate: 2 },
    } },
  { name: "weebo-si-hardening", team: "weebo", description: "Le durcissement de weebo-si.", type: "operator", system: "weebo-si", relations: [res("kyverno"), res("authentik")], facets: [{ source: "argocd", name: "weebo-si-hardening-operator" }], checks: [ok("argocd", "SyncedHealthy")] },
  { name: "proxyauthk8s", team: "weebo", description: "Kubernetes api server reverse proxy and agregator.", type: "service", system: "weebo-si", relations: [res("dex")], forges: ["github"] },
  { name: "weebo-git-gate", team: "weebo", description: "[POC] Hook that need to be setup on the git server side.", type: "tool", system: "weebo-si", relations: [res("forgejo"), dep("weebo-forgejo-hooks")] },
  { name: "weebo5gitops", team: "weebo", description: "L'infrastructure de Weebo 5.", type: "infrastructure", system: "weebo-si", relations: [res("argocd")] },
  { name: "weebo-kura", team: "weebo", description: "Obsidian sync backend.", type: "service", relations: [res("s3-main")], checks: [todo("ci", "Failed", "build")], build: { statuses: 2, failed: 1, pending: 0 },
    more: { deploy: [{ name: "weebo-kura", state: "notComparable", version: null, deployedAt: "2026-11-20T09:00:00Z" }] } },
  { name: "monofolio-rs", team: "perso", description: "Le portfolio, en Rust.", type: "website", system: "portfolio", relations: [res("traefik")], checks: [watch("runtime-pinned", "Unpinned", "rust latest (Containerfile)")],
    more: { deploy: [{ name: "monofolio", state: "behind", version: "v2.3.1", deployedAt: "2026-10-14T18:20:00Z" }] } },
  { name: "dotfiles", team: "weebo", description: "Les dotfiles du poste.", type: "library", forges: ["github"] },
  // Team batlehub.
  { name: "batlehub", team: "batlehub", description: "Your package hub. Proxy, cache, and host.", type: "service", system: "batlehub", apis: ["batlehub-api"], relations: [res("batlehub-pg"), res("batlehub-valkey"), res("s3-main")], facets: [{ source: "argocd", name: "weebo-batlehub" }], checks: [ok("argocd", "SyncedHealthy"), ok("api-spec", "Readable")], build: { statuses: 4, failed: 0, pending: 0 },
    // RFC 0017: the brick weebo-batlehub is this facet: one row on the Déploiements page.
    more: { deploy: [{ name: "weebo-batlehub", state: "upToDate", version: "v1.2.0", deployedAt: "2026-12-01T12:00:00Z" }] } },
  { name: "batlehub-vsx", team: "batlehub", description: "Batlehub Vscode extensions.", type: "library", system: "batlehub", relations: [uses("batlehub-api")] },
  // Team perso.
  { name: "monofolio", team: "perso", description: "Portfolio meant to test MonoRepo NX.", type: "website", system: "portfolio" },
  { name: "monofolio-ops", team: "perso", description: "Le déploiement du portfolio.", type: "infrastructure", system: "portfolio", relations: [dep("monofolio-rs")] },
  { name: "portfolio-v2", team: "perso", description: "L'ancien portfolio.", type: "website", system: "portfolio" },
  { name: "bot-terre", team: "perso", description: "Un bot Discord.", type: "service" },
  { name: "keyboard-zmk", team: "perso", description: "Le firmware du clavier.", type: "library" },
  { name: "cuistops-capi", team: "perso", description: "KubeVirt m'entraine jusqu'au bout de la CAPI !", type: "infrastructure", relations: [dep("batlehub", "batlehub")] },
];

export const weeboProjects: ProjectSummary[] = SPECS.map((s) => ({
  namespace: `team-${s.team}`,
  name: s.name,
  title: s.name,
  team: s.team,
  forges: s.forges ?? ["forgejo", "github"],
  ready: true,
  reason: null,
  shared: false,
  description: s.description,
  type: s.type ?? null,
  lifecycle: "production",
  head: head(s.name),
  checks: s.checks ?? [ok("runtime-pinned", "Pinned")],
  build: s.build ?? null,
  ...(s.system === undefined ? {} : { system: s.system }),
  ...(s.relations === undefined ? {} : { relations: s.relations }),
  ...(s.apis === undefined ? {} : { apis: s.apis }),
  ...(s.facets === undefined ? {} : { facets: s.facets }),
  ...s.more,
}));

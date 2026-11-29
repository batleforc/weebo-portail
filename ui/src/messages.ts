// French strings of the portal (RFC 0007 §11: French in v1, one file).
// Condition reasons and brick states stay as their codes (Synced, Healthy).

export const messages = {
  brand: "Weebo-SI",
  skip: "Aller au contenu",
  nav: "Navigation principale",
  navBricks: "Briques",
  navProjects: "Projets",
  signIn: "Se connecter",
  signOut: "Se déconnecter",
  signedInAs: "Connecté en tant que",
  signedOut: {
    title: "Portail de plateforme",
    body: "Connectez-vous avec votre compte Weebo pour voir les briques de la plateforme.",
  },
  denied: {
    title: "Accès refusé",
    body: "Votre compte n'a pas accès au portail.",
  },
  loginError: {
    title: "Connexion impossible",
    body: "Votre session a expiré et la reconnexion a échoué.",
  },
  unavailable: {
    title: "Cluster injoignable",
    body: "Le cluster ne répond pas. Le catalogue n'est pas lisible pour le moment.",
  },
  notFound: {
    title: "Page introuvable (404)",
    body: "Cette page n'existe pas, ou vous n'y avez pas accès.",
  },
  internal: {
    title: "Erreur",
    body: "Le portail n'a pas pu lire le catalogue.",
  },
  retry: "Réessayer",
  loading: "Chargement du catalogue…",
  bricks: {
    title: "Briques",
    caption: (count: number) => `${String(count)} brique${count > 1 ? "s" : ""} de la plateforme, celles qui demandent attention d'abord`,
    colState: "État",
    colBrick: "Brique",
    colSync: "Sync",
    colHealth: "Santé",
    colLink: "Lien",
    linkLabel: (title: string) => `${title} dans Argo CD (nouvel onglet)`,
    linkText: "Argo CD",
    ok: "À jour",
    attention: "À voir",
    unknown: "inconnu",
    hidden: (count: number) => `… ${String(count)} autre${count > 1 ? "s" : ""}, toutes`,
    quietStates: "Synced / Healthy",
    show: "Afficher",
    hide: "Masquer",
    more: "Charger la suite",
    loaded: (count: number) => `${String(count)} brique${count > 1 ? "s" : ""} de plus chargée${count > 1 ? "s" : ""}`,
    empty: "Aucune brique publique pour le moment.",
  },
  projects: {
    title: "Projets",
    caption: (count: number) =>
      `${String(count)} projet${count > 1 ? "s" : ""} : ceux de votre team, ceux qu'on vous a partagés, les publics`,
    colState: "État",
    colProject: "Projet",
    colTeam: "Team",
    colForges: "Forges",
    ready: "Prêt",
    refused: "Refusé",
    pending: "En attente",
    notConfirmed: "non confirmé : ",
    pendingNote: "pas encore lu par l'opérateur",
    shared: "partagé avec vous",
    noTeam: "aucune",
    truncated: "La liste est tronquée : il y a plus de projets que ce que le portail lit en une page.",
    empty: "Aucun projet lisible pour vous : ni public, ni de votre team, ni partagé avec vous.",
    emptyHint: "Une team déclare un projet par un Component dans son dépôt de déclaration.",
  },
  project: {
    back: "Tous les projets",
    team: "Team",
    visibility: "Visibilité",
    sharedWith: "Partagé avec",
    nobody: "personne",
    locations: "Emplacements",
    colForge: "Forge",
    colSlug: "Dépôt",
    colVisibility: "Visibilité",
    colBranch: "Branche",
    colHead: "Commit",
    unconfirmed: "non confirmé : rien n'en est lu",
    repoLabel: (slug: string, forge: string) => `${slug} sur ${forge} (nouvel onglet)`,
    archived: "archivé",
    links: "Liens",
    linkLabel: (title: string) => `${title} (nouvel onglet)`,
    warnings: "Avertissements",
    health: "Santé",
    refusedTitle: "Déclaration refusée",
    pendingTitle: "Pas encore lu",
    pendingBody: "L'opérateur de catalogue n'a pas encore écrit l'état de ce projet.",
  },
  checks: {
    value: { todo: "À faire", watch: "À surveiller", unknown: "Inconnu", ok: "Bon" },
    health: (todo: number, watch: number, ok: number) =>
      `${String(todo)} à faire · ${String(watch)} à surveiller · ${String(ok)} bon${ok > 1 ? "s" : ""}`,
    unknown: (n: number) => ` · ${String(n)} sans réponse`,
    none: "aucun contrôle pour le moment",
    argocd: {
      degraded: { text: "une Application Argo CD est dégradée", gesture: "ouvrir l'Application dans Argo CD" },
      outOfSync: { text: "une Application Argo CD n'est pas synchronisée", gesture: "synchroniser l'Application" },
      noAnswer: { text: "Argo CD ne dit pas encore l'état d'une Application" },
      ok: { text: "les Applications Argo CD sont synchronisées et saines" },
    },
  },
  tabs: {
    label: "Onglets du projet",
    code: "Code",
    deploiement: "Déploiement",
  },
  deploy: {
    title: "Applications Argo CD",
    colApp: "Application",
    colSync: "Sync",
    colHealth: "Santé",
    none: "Aucune Application Argo CD ne déploie ce projet.",
    checks: "Contrôles",
    linkLabel: (name: string) => `${name} dans Argo CD (nouvel onglet)`,
  },
  todo: {
    heading: "À faire",
    title: (team: string) => `À faire — team ${team}`,
    caption: (count: number) => `${String(count)} projet${count > 1 ? "s" : ""} avec quelque chose à faire ou à surveiller`,
    empty: (team: string) => `Rien à faire pour la team « ${team} ».`,
    open: (name: string) => `Voir le déploiement de ${name}`,
    link: (team: string) => `Ce que la team ${team} a à faire`,
    truncated: "La liste est tronquée : la team a plus de projets que ce que le portail lit en une page.",
  },
  updatedAt: (at: string) => `mis à jour par l'opérateur le ${at}`,
  neverUpdated: "jamais mis à jour par l'opérateur",
  stale: {
    title: "Catalogue périmé",
    body: (at: string) => `L'opérateur de catalogue n'a rien écrit depuis le ${at}. Ce que vous voyez date de cette heure.`,
    never: "L'opérateur de catalogue n'a encore rien écrit. Ce que vous voyez peut être incomplet.",
  },
} as const;

/** `29/11 à 21:58`, in the viewer's time zone. */
export function formatDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  const day = new Intl.DateTimeFormat("fr-FR", { day: "2-digit", month: "2-digit" }).format(date);
  const time = new Intl.DateTimeFormat("fr-FR", { hour: "2-digit", minute: "2-digit" }).format(date);
  return `${day} à ${time}`;
}

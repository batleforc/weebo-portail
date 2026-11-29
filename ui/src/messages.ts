// French strings of the portal (RFC 0007 §11: French in v1, one file).
// Condition reasons and brick states stay as their codes (Synced, Healthy).

export const messages = {
  brand: "Weebo-SI",
  skip: "Aller au contenu",
  nav: "Navigation principale",
  navHome: "Accueil",
  navBricks: "Briques",
  navProjects: "Projets",
  navSelfService: "Self-service",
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
    emptyHint:
      "Une team déclare un projet par un Component dans son dépôt de déclaration : voir « Décrire son projet » dans le User Guide (user-guide/decrire-son-projet).",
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
    // RFC 0007 §4.5: « miroir · en retard sur github ».
    mirror: "miroir",
    behind: (forge: string) => `en retard sur ${forge}`,
    inSync: "à jour",
    notSame: (forge: string) => `pas au même commit que ${forge}`,
    links: "Liens",
    linkLabel: (title: string) => `${title} (nouvel onglet)`,
    warnings: "Avertissements",
    health: "Santé",
    refusedTitle: "Déclaration refusée",
    pendingTitle: "Pas encore lu",
    pendingBody: "L'opérateur de catalogue n'a pas encore écrit l'état de ce projet.",
  },
  // RFC 0008 §4.5 (phase 2): the technologies of the Code tab.
  tech: {
    title: "Technologies",
    colName: "Technologie",
    colVersion: "Version",
    colSource: "Source",
    colSupport: "Fin de vie",
    none: "Technologies inconnues : ni mise.toml, ni mise.lock, ni Containerfile, ni Dockerfile",
    unpinned: "non épinglé",
    maintained: "maintenu",
    eol: (since: string | null | undefined) => (since ? `fin de vie depuis le ${since}` : "fin de vie"),
    unknown: "inconnu",
    notJudged: "non suivi",
    credit: "Données de fin de vie :",
    creditLink: "endoflife.date (licence MIT, nouvel onglet)",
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
    objects: {
      failed: { text: "un objet du projet dans une brique est en échec (Failed)", gesture: "lire sa condition Ready avec kubectl" },
      unknown: { text: "une brique ne dit pas encore l'état d'un objet du projet" },
      ready: { text: "les objets du projet dans les briques sont prêts" },
    },
    mirror: {
      behind: {
        text: "deux emplacements ne sont pas au même commit, un miroir est en retard",
        gesture: "attendre la prochaine passe du miroir, ou la lancer dans Forgejo",
      },
      ok: { text: "tous les emplacements sont au même commit" },
    },
    runtimeEol: {
      pastGrace: {
        text: "une version est en fin de vie depuis plus longtemps que le délai accordé",
        gesture: "passer à une version suivie",
      },
      withinGrace: {
        text: "une version vient de passer en fin de vie",
        gesture: "prévoir la montée de version",
      },
      maintained: { text: "les versions suivies sont maintenues" },
      noAnswer: { text: "la source de fin de vie ne répond pas" },
      unknownVersion: { text: "une version ne correspond à aucun cycle connu de la source de fin de vie" },
    },
    runtimePinned: {
      unpinned: {
        text: "un outil ou une image est demandé en « latest », sans version fixée",
        gesture: "lancer « mise lock », ou fixer le tag de l'image",
      },
      pinned: { text: "toutes les versions sont fixées" },
    },
    // RFC 0010 §4.5: fixed phrases per reason, like the other checks.
    branchProtection: {
      unprotected: { text: "la branche par défaut n'est pas protégée", gesture: "la protéger dans la forge" },
      protected: { text: "la branche par défaut est protégée" },
      noAnswer: { text: "la forge ne dit pas si la branche par défaut est protégée" },
    },
    interfaces: {
      unreadable: { text: "une interface déclarée n'a pas de spécification lisible", gesture: "corriger le chemin ou le contenu de la définition" },
      notRead: { text: "une spécification n'a pas été lue (lien, ou chemin hors du dépôt)" },
      readable: { text: "les spécifications déclarées sont lisibles" },
      notExposed: { text: "ce projet déclare une interface et n'expose aucun hôte" },
      notDeclared: { text: "ce projet expose des hôtes sans déclarer d'interface", gesture: "ajouter un « kind: API » au catalog-info.yaml" },
      exposed: { text: "les interfaces déclarées et les hôtes exposés concordent" },
    },
    build: {
      ciFailing: { text: "un statut de CI est en échec sur la branche principale", gesture: "ouvrir le run sur la forge" },
      ciPending: { text: "un statut de CI est en attente sur la branche principale" },
      ciPassing: { text: "aucun statut de CI en échec" },
      lintFailing: { text: "un statut de lint est en échec", gesture: "ouvrir le run sur la forge" },
      lintPassing: { text: "aucun lint en échec" },
    },
    workspace: {
      failed: { text: "le workspace est en échec", gesture: "lire le message du cluster, puis le relancer dans Che" },
      notFailed: { text: "le workspace n'est pas en échec" },
      dormant: { text: "arrêté depuis longtemps : son volume retient de la place", gesture: "le supprimer dans Che s'il ne sert plus" },
      noDate: { text: "arrêté, depuis une date inconnue" },
      recent: { text: "arrêté récemment" },
      notStopped: { text: "en service" },
      outdated: { text: "le devfile suit une version dépassée du contrat de plateforme", gesture: "mettre à jour le devfile" },
      current: { text: "le devfile suit le contrat de plateforme" },
      contractUnknown: { text: "contrat de plateforme inconnu (contrôle pas encore actif)" },
      almostFull: { text: "le volume est presque plein", gesture: "libérer de l'espace, ou demander un volume plus grand" },
      room: { text: "le volume a de la place" },
      noUsage: { text: "remplissage du volume inconnu" },
    },
  },
  dashboard: {
    title: "Accueil",
    workspaces: "Mes workspaces",
    caption: (count: number) => `${String(count)} workspace${count > 1 ? "s" : ""}, lu${count > 1 ? "s" : ""} avec votre compte`,
    empty: "Aucun workspace.",
    openChe: "Ouvrir Che",
    openCheLabel: "Ouvrir Che (nouvel onglet)",
    truncated: "La liste est tronquée : vous avez plus de workspaces que ce que le portail lit en une page.",
    state: {
      running: "En marche",
      starting: "Démarrage",
      stopping: "Arrêt en cours",
      stopped: "Arrêté",
      failed: "En échec",
      unknown: "État inconnu",
    },
    since: (at: string) => `depuis le ${at}`,
    // `≈` is shown, « environ » is read (RFC 0009 §11).
    volume: "volume",
    approx: "environ",
    volumeUnknown: "volume : inconnu",
    open: { ide: "Ouvrir", start: "Démarrer" },
    openLabel: {
      ide: (name: string) => `Ouvrir ${name} dans Che (nouvel onglet)`,
      start: (name: string) => `Démarrer ${name} dans Che (nouvel onglet)`,
    },
    unavailable: {
      title: "Cluster injoignable",
      body: "Le cluster ne répond pas. Vos workspaces ne sont pas lisibles pour le moment.",
    },
    todo: "À faire sur mes projets",
    todoEmpty: "Rien à faire.",
    failing: "CI en échec",
    failingEmpty: "Aucune.",
    failingLink: (status: string, name: string) => `voir sur la forge : ${status} de ${name} (nouvel onglet)`,
    failingAt: (branch: string, commit: string) => `${branch} · ${commit}`,
    blocksTruncated: "Ces blocs sont tronqués : vos projets dépassent ce que le portail lit pour une page.",
    queue: "Ce qui bloque",
    clear: "Rien ne bloque ce matin.",
    summary: (todo: number, watch: number) =>
      `${String(todo)} à faire · ${String(watch)} à surveiller`,
    blockedWorkspaces: "Workspaces",
    checks: "Contrôles sur mes projets",
    nothing: "Rien.",
  },
  daily: {
    band: "Du jour",
    meme: "Meme du jour",
    by: (who: string) => `posté par ${who}`,
    next: "Suivant",
    nextLabel: "Afficher le meme suivant",
  },
  command: {
    label: "Aller à un projet, un workspace ou une brique",
    placeholder: "Aller à…",
    shortcut: "Ctrl K",
    loading: "Chargement…",
    none: "Aucun résultat.",
    results: (n: number) => `${String(n)} résultat${n > 1 ? "s" : ""}`,
    kind: { project: "projet", workspace: "workspace", brick: "brique" },
  },
  workspace: {
    back: "Tous mes workspaces",
    diagnostics: "Diagnostic",
    rawMessage: "Message du cluster :",
    rawEvent: "Événement du cluster :",
    noMessage: "Le cluster n'a écrit aucun message.",
    facts: "Ce que la plateforme en dit",
    contract: "Contrat de plateforme",
    contractReasonLabel: "(raison :",
    problem: "Problème :",
    image: "Image",
    imageNone: "non réécrite",
    dwocPin: "Configuration épinglée",
    none: "aucune",
    requested: "Demandé par le devfile",
    networkProfiles: "profils réseau",
    teamTools: "outils de team",
    endpointAccess: "accès aux endpoints",
    nothing: "rien",
    requestedNote: "Ce que le devfile demande. Ce qui a été accordé, le hardening ne l'écrit pas encore.",
    volume: "Volume",
    volumeOf: (size: string) => `de ${size}`,
    quota: "Quotas du namespace",
    unknown: "inconnu",
    noQuota: "aucun quota",
    checks: "Contrôles",
    events: "Événements récents de ses pods",
    noEvents: "Aucun événement récent sur ses pods.",
  },
  diagnostics: {
    "volume-mount-failed": {
      text: "Le volume du workspace n'a pas pu être monté.",
      gesture: "Réessayez ; si cela persiste, prévenez un admin.",
    },
    "clone-volume-full": {
      text: "Le clone du projet a échoué : le volume est plein.",
      gesture: "Libérez de l'espace ou demandez un volume plus grand.",
    },
  },
  clone: {
    check: "Vérifier le clone",
    checkLabel: (name: string) => `Vérifier le clone de ${name}`,
    reading: "Lecture du log du clone…",
    logOf: (container: string, name: string) => `Fin du log de « ${container} » pour ${name} (lu avec votre compte, non conservé) :`,
    nothingKnown: "Aucune erreur connue dans le log du clone.",
    empty: "Le log du clone est vide.",
    refused: "Vos droits ne permettent pas de lire ce log.",
    gone: "Le log n'est plus disponible : relancez le workspace, puis cherchez la cause.",
    noClone: "Ce workspace ne clone aucun projet : il n'y a pas de log de clone.",
    tooMany: "Trop de vérifications : réessayez dans une minute.",
    unavailable: "Le cluster ne répond pas : réessayez plus tard.",
    failed: "La vérification n'a pas abouti.",
  },
  tabs: {
    label: "Onglets du projet",
    code: "Code",
    build: "Build",
    interfaces: "Interfaces",
    deploiement: "Déploiement",
    exploitation: "Exploitation",
    /** Read by the owning team and whom it lets in: not by everyone. */
    restricted: "accès restreint",
  },
  build: {
    title: "Statuts du dernier commit",
    head: (branch: string, commit: string) => `${branch} · ${commit}`,
    colName: "Statut",
    colState: "État",
    colDate: "Date",
    colLink: "Run",
    state: { failure: "Échec", pending: "En attente", other: "Autre", success: "Succès" },
    lint: "lint",
    linkText: "voir sur la forge",
    linkLabel: (name: string) => `voir sur la forge : ${name} (nouvel onglet)`,
    none: "Aucun statut sur le dernier commit de la branche principale.",
    forgeRights: "Les journaux s'ouvrent sur la forge, avec vos droits sur le dépôt.",
    permissionMissing: "L'opérateur n'a pas le droit de lire les statuts de ce dépôt (ForgePermissionMissing). Prévenez un admin.",
    checks: "Contrôles",
  },
  interfaces: {
    title: "Interfaces déclarées",
    none: "Aucune interface déclarée.",
    colName: "Interface",
    colKind: "Type · cycle de vie",
    colSpec: "Spécification",
    spec: { readable: "lisible", unreadable: "illisible", unknown: "non lue" },
    at: (path: string) => `lue dans ${path}`,
    linkText: "lien déclaré",
    linkLabel: (name: string) => `lien déclaré pour ${name}, jamais téléchargé (nouvel onglet)`,
    exposed: "Exposé",
    exposedNone: "aucun hôte exposé",
    checks: "Contrôles",
  },
  operations: {
    title: "Supervision",
    link: "Ouvrir la supervision dans ClickStack",
    // The visible text first, whole (RGAA 6.1.5, label in name).
    linkLabel: (name: string) => `Ouvrir la supervision dans ClickStack : ${name} (nouvel onglet)`,
    none: "Aucun lien de supervision pour ce projet.",
    note: "La supervision s'ouvre dans ClickStack, avec vos droits.",
  },
  brick: {
    back: "Toutes les briques",
    owner: "Propriétaire",
    global: (owner: string) => `${owner} (brique globale)`,
    kind: (sync: string, health: string) => `Resource · ${sync} · ${health}`,
    tabsLabel: "Onglets de la brique",
    link: "Argo CD",
    warnings: "Avertissements",
  },
  deploy: {
    title: "Briques du projet",
    colApp: "Objet",
    colSource: "Brique",
    colSync: "Sync",
    colHealth: "Santé",
    noSync: "pas de Sync",
    none: "Aucune brique ne connaît ce projet (Argo CD, angos, BatleHub, Authentik).",
    source: (s: string): string => {
      switch (s) {
        case "argocd":
          return "Argo CD";
        case "batlehub":
          return "BatleHub";
        case "authentik":
          return "Authentik";
        default:
          return s;
      }
    },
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
  // RFC 0010 §4.3, §4.5 (phase 1). Kubernetes terms stay as they are.
  selfService: {
    title: "Self-service",
    loading: "Lecture des offres…",
    team: "Team",
    chooseTeam: "Choisissez une team.",
    filter: "Filtrer les teams",
    noMatch: "Aucune team ne correspond.",
    oneTeam: (team: string) => `team ${team}`,
    noTeam: "Vous n'êtes membre d'aucune team : demandez l'accès à un membre de la team qui vous concerne.",
    truncated: "Toutes vos teams ne sont pas listées : le portail en lit 64 au plus.",
    noOffer: "Aucune offre n'est configurée sur la plateforme.",
    offers: "Offres",
    open: "Ouvertes",
    closed: "Fermées",
    openWord: "Ouverte",
    closedWord: "Fermée",
    ask: "Demander",
    askNamed: (title: string) => `Demander : ${title}`,
    askDisabled: (title: string) => `Demander : ${title} — choisissez une team`,
    stale: "La plateforme n'a pas revu les offres depuis trois passes : toutes sont fermées, état inconnu.",
    reason: {
      NotInAppProject: (team: string) => `l'AppProject team-${team} n'autorise pas ce type`,
      CrdMissing: () => "l'opérateur de ce type n'est pas installé",
      DeniedByPolicy: (team: string) => `la politique de l'opérateur n'autorise pas team-${team}`,
      Unknown: () => "état inconnu : la plateforme n'a pas pu le vérifier",
      InvalidOffer: () => "offre mal écrite, signalée aux admins",
    },
    closedBecause: (why: string) => `Fermée : ${why}.`,
    guide: "Voir la page « Self-service » de la documentation de la plateforme.",
    none: (team: string, why: string) => `Aucune offre n'est ouverte pour ${team} : ${why}.`,
    protection: {
      landmark: "Protection de branche",
      word: "À faire",
      unprotected: (repo: string, owner: string) =>
        `main de ${repo} n'est pas protégée. Demandez à un propriétaire de l'organisation ${owner} de la protéger.`,
      unknown: (repo: string) => `la forge ne dit pas si main de ${repo} est protégée.`,
    },
    form: {
      heading: (title: string, team: string) => `${title} · team ${team}`,
      back: "Revenir aux offres",
      required: "requis",
      submit: "Vérifier",
      submitting: "Vérification…",
      dnsHint: "minuscules, chiffres, « - »",
      namesHint: (team: string) => `${team}-… : minuscules, chiffres, « - »`,
      slugHint: "propriétaire/nom",
      intHint: (min?: number | null, max?: number | null) =>
        `un entier${min == null ? "" : ` d'au moins ${String(min)}`}${max == null ? "" : ` d'au plus ${String(max)}`}`,
      errorsTitle: "Le type refuse l'objet",
      at: (path: string) => `à ${path}`,
      chooseTeamFirst: "Choisissez une team au-dessus avant de vérifier.",
    },
    result: {
      title: (team: string, file: string) => `Objet valide pour team ${team} · ${file}`,
      word: "Valide",
      cel: "Les règles CEL du CRD seront vérifiées par le cluster à l'application.",
      format: "Les formats (dates, adresses) du CRD seront vérifiés par le cluster à l'application.",
      copy: "Copier le YAML",
      copied: "YAML copié",
      copyFailed: "Copie impossible : sélectionnez le YAML à la main.",
      forgejo: "Créer le fichier dans Forgejo",
      forgejoLabel: (repo: string) => `Créer le fichier dans Forgejo, dépôt ${repo} (nouvel onglet)`,
      paste: "Dans Forgejo, collez le YAML puis choisissez « Créer une nouvelle branche pour ce commit et commencer une pull request ».",
      noLink: (repo: string, owner: string, file: string) =>
        `main de ${repo} n'est pas encore protégée : pas de lien vers Forgejo. Demandez à un propriétaire de l'organisation ${owner} de la protéger, puis créez ${file} à la racine du dépôt par une pull request.`,
      after: "Rien n'est créé avant la fusion ; le projet apparaîtra ensuite dans Projets.",
      yaml: "YAML de l'objet",
    },
    refused: {
      team_required: "Choisissez la team où créer l'objet.",
      not_member: (team: string) => `Vous n'êtes pas membre de ${team} : demandez l'accès à un membre de la team.`,
      offer_closed: (why: string) => `Offre fermée : ${why}.`,
      no_forgejo_user: "Vous n'avez pas de compte Forgejo déclaré dans weebo : demandez à un admin de la team.",
      too_many_requests: "Trop de demandes : réessayez dans une minute.",
      origin: "Requête refusée : elle ne vient pas du portail. Rechargez la page.",
      not_found: "Cette offre n'existe plus. Rechargez la page.",
      signedOut: "Votre session a expiré : reconnectez-vous.",
      unavailable: "Le cluster ne répond pas. Réessayez.",
      internal: "Le portail n'a pas pu vérifier l'objet.",
    },
    // RFC 0010 §4.5, phase 2: before the click, then every outcome of the
    // return from Forgejo, each naming who refuses and the way out.
    pr: {
      heading: "Pull request",
      open: "Ouvrir la pull request",
      opening: "Ouverture…",
      before: "Vous passerez par Forgejo pour autoriser le portail (sans écran après la première fois). Les comptes administrateurs de Forgejo sont refusés.",
      notReady: "Indisponible : l'application OAuth2 du portail n'est pas installée dans Forgejo. Passez par la phase 1 ci-dessous.",
      unprotected: (repo: string) => `Indisponible tant que main de ${repo} n'est pas protégée. Passez par la phase 1 ci-dessous.`,
      okWord: "Ouverte",
      refusedWord: "Refusé",
      stoppedWord: "Interrompu",
      ok: (n: number, title: string, login: string, repo: string) => `Pull request #${String(n)} « ${title} » ouverte par ${login} sur ${repo} · à faire relire par la team.`,
      okNoLink: (login: string, repo: string) =>
        `Pull request ouverte par ${login} sur ${repo} · à faire relire par la team. Forgejo a renvoyé un lien hors de la forge : il n'est pas affiché.`,
      see: "Voir la pull request dans Forgejo",
      seeLabel: (n: number) => `Voir la pull request dans Forgejo (#${String(n)}, nouvel onglet)`,
      already: (file: string) => `Déjà déclaré : ${file} existe sur main.`,
      admin: "Refusé : votre compte Forgejo est administrateur. Utilisez un compte sans droit d'admin, révoquez l'autorisation « Portail » dans vos réglages Forgejo, ou passez par la phase 1 ci-dessous.",
      login_mismatch: (login: string) => `Refusé : le compte Forgejo autorisé n'est pas le vôtre (${login}). Rien n'a été écrit.`,
      denied: "Autorisation annulée dans Forgejo. Rien n'a été écrit.",
      expired: "Délai dépassé (10 min) : recommencez ; votre saisie est conservée.",
      expiredLost: "Délai dépassé (10 min) ou demande inconnue : rien n'a été écrit ; recommencez depuis l'offre.",
      session: "Votre session a expiré pendant l'autorisation : reconnectez-vous.",
      state_mismatch: "Refusé : le retour de Forgejo ne correspond pas à votre demande. Rien n'a été écrit ; recommencez.",
      forbidden: (repo: string, owner: string) => `Forgejo refuse : vous ne pouvez pas écrire dans ${repo} (403). Demandez l'accès à un propriétaire de l'organisation ${owner}.`,
      conflict: "Refusé : la branche de cette demande existe déjà avec un autre contenu. Rien n'a été écrit ; recommencez.",
      forge_down: "Forgejo ne répond pas. Rien n'a été écrit ; réessayez, ou passez par la phase 1.",
      not_member: (team: string) => `Vous n'êtes plus membre de ${team} : rien n'a été écrit.`,
      offer_closed: "L'offre s'est fermée pendant l'autorisation : rien n'a été écrit.",
      unprotected_back: (repo: string) => `main de ${repo} n'est plus protégée : rien n'a été écrit.`,
      invalid: "L'objet n'est plus valide pour cette offre : vérifiez-le de nouveau. Rien n'a été écrit.",
      invalid_client: "Forgejo ne reconnaît plus l'application du portail. Rien n'a été écrit ; passez par la phase 1 et prévenez les admins.",
      error: "La pull request n'a pas pu être ouverte. Rien n'a été écrit ; recommencez, ou passez par la phase 1.",
      retry: "Réessayer",
      signIn: "Se reconnecter",
      too_large: "Votre saisie est trop longue pour passer par Forgejo : passez par la phase 1 ci-dessous.",
      no_client: "Indisponible : l'application OAuth2 du portail n'est pas installée dans Forgejo. Passez par la phase 1 ci-dessous.",
    },
  },
  updatedAt: (at: string) => `mis à jour par l'opérateur le ${at}`,
  neverUpdated: "jamais mis à jour par l'opérateur",
  stale: {
    title: "Catalogue périmé",
    body: (at: string) => `L'opérateur de catalogue n'a rien écrit depuis le ${at}. Ce que vous voyez date de cette heure.`,
    never: "L'opérateur de catalogue n'a encore rien écrit. Ce que vous voyez peut être incomplet.",
  },
} as const;

/** Bytes in Gio, one decimal at most: `10 Gio`, `9,3 Gio`. */
const GIO = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 1 });

export function formatGio(bytes: number): string {
  return `${GIO.format(bytes / 2 ** 30)} Gio`;
}

const RESOURCES: Record<string, string> = {
  "requests.storage": "stockage",
  "requests.cpu": "processeur demandé",
  "requests.memory": "mémoire demandée",
  "limits.cpu": "processeur maximal",
  "limits.memory": "mémoire maximale",
  pods: "pods",
  persistentvolumeclaims: "volumes",
};

/** A quota's resource in words when known, else as the apiserver names it. */
export function resourceName(resource: string): string {
  return RESOURCES[resource] ?? resource;
}

/** A quantity as the apiserver writes it, binary suffixes in French: `100Gi` → `100 Gio`. */
export function formatQuantity(q: string): string {
  const m = /^(\d+(?:\.\d+)?)(Ki|Mi|Gi|Ti)$/.exec(q);
  return m === null ? q : `${m[1] ?? ""} ${(m[2] ?? "").charAt(0)}io`;
}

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

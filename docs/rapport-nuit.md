# Rapport de nuit — RFC 0007, 0008, 0009

Branche `feat/rfc-0007-0009`, jamais poussée. Suivi du protocole de
`docs/plan-implementation.md`.

## Démarrage (2026-11-29, 02:03)

- Disque : 124 Gio libres sur `/var/mnt/data`.
- Test de la clé `25D243AB4B6AC9E7` : **échec** (« Pas de pinentry »). Les
  commits sont faits avec `--no-gpg-sign --signoff`. Au réveil :
  `git rebase --signoff -S main`.
- Hooks git non installés (`cog install-hook` jamais lancé) : `cog verify`
  et `gitleaks` sont lancés à la main avant chaque commit.
- Écart : les commits portent `Co-Authored-By: Claude Opus 5.5` (le modèle
  qui tourne cette nuit) et non `Claude Fable 5.2` écrit dans le plan.
- `c92c5e8` docs(rfc) : les trois RFC et le plan.
- 02:25 : la clé répond désormais ; les deux premiers commits ont été
  re-signés par `git rebase --signoff -S main` (branche jamais poussée).

## Lots

| Lot | État | Commit | `du -sh target` |
| --- | --- | --- | --- |
| 0 — Socle | vert | `d05e968` | 1,6 Gio |
| 1 — Briques | vert | `f23bcc0` | 7,1 Gio |
| 2 — Projets | vert | `53b599c` | 12 Gio (+1,8 Gio `fuzz/target`) |
| 3 — Santé de base | vert, **non signé** | `b9fefa8` | 13 Gio |
| 4 — Mes workspaces | vert, **non signé** | `37088e4` | 14 Gio |
| 5 — GitHub, GitLab, public | vert, **non signé** | `f3d27b8` | 8 Gio après `cargo clean` (+1,8 Gio `fuzz/target`) |
| 6 — Technologies | vert, **non signé** | `4984951` | 11 Gio (+2,2 Gio `fuzz/target`) |
| 7 — Build et onglets | vert, **non signé** | `3da46ff` | 12 Gio (+2,3 Gio `fuzz/target`) |
| 8 — Volumes et quotas | vert, **non signé** | `3829c34` | 13 Gio (+2,4 Gio `fuzz/target`) |
| 9 — Vérifier le clone | vert, **non signé** | `836f8b6` | 5,4 Gio après `cargo clean` à 16 Gio (+2,4 Gio `fuzz/target`) |
| 10 — Autres briques | vert, **non signé** | `cfdf3d4` | 6,6 Gio (+2,5 Gio `fuzz/target`) |
| 11 — Interfaces et Exploitation | vert, **non signé** | `6ae83e7` | 8,3 Gio (+2,8 Gio `fuzz/target`) |

### Lot 0 — Socle

- Barrière rejouée : `lint`, `test` (envtest : usurpé → 403), `chart:test`,
  `recu` sans diff verts ; `audit` rouge une fois (réseau vers GitHub), vert
  au second essai. `pnpm audit` : 2 avis *moderate*, sous le seuil high.
- Écarts : crates hexagone nommées `catalog-domain`… (le nom `domain` porte
  un avis RUSTSEC sur crates.io) ; dépendances du §8 fixées dans la RFC mais
  ajoutées au `Cargo.toml` à leur premier usage ; `js-yaml` forcé en 4.3.2
  dans `ui/` (dépendance de HeyApi touchée par 3 avis high) ;
  `ui/tsconfig.json` exclut `src/client` (HeyApi 0.99 et
  `exactOptionalPropertyTypes`) — à trancher au lot 1 ; chart autonome sans
  `weebo-operator-lib`.
- Image non construite (DNS de Docker Hub en échec dans podman).
- Détail : `docs/socle.md`.

### Lot 1 — Briques

- Barrière rejouée : tout vert du premier coup (30 suites Rust dont 5
  envtest, 11 vitest ; chart : 25 objets, 15/15 violations du self-test).
  Aucune mention d'usurpation hors `testkit`.
- Écarts : **pas d'`openidconnect`** (tire `rsa`, RUSTSEC-2023-0071 sans
  correctif) → flux OIDC écrit à la main sur `reqwest` + `jsonwebtoken`,
  `aud`/`azp` vérifiés (règle le fait 4 du §15) ; pas de `trybuild`
  (`compile_fail` doctests) ; client HeyApi en `// @ts-nocheck`, plus exclu
  du tsconfig ; `public_readers_group` est une valeur du chart.
- Reporté : élection de leader (1 réplique), métriques `catalog_*` /
  `portal_*`, cache par session et pool de clients (`shortcut:` dans
  `relay.rs`), sélecteur de thème, Spectral.
- weebo-si (non commité) : client Dex `portal` + `trustedPeers`,
  `2.argo/helm/portal/`, `2.argo/app/templates/portal.yaml`, `AppProject`
  `portal`, label public sur auth/che/forgejo/angos/batlehub/mail/monitoring,
  `2.terra/vault/terra-map/portal.tf`, namespace `portal` dans `auth-read`,
  docs authflow/netflow régénérées, `graphify-out/` réécrit.
- Détail : `docs/briques.md`.
- Commit d'abord non signé (clé sortie du cache), re-signé à 03:52 par
  rebase : les identifiants ont changé (tableau à jour).

### Lot 2 — Projets

- Barrière rejouée : verte du premier coup (34 suites Rust dont 6 envtest,
  21 vitest, `fuzz:check`) ; fuzz `descriptor` 60 s : 233 616 exécutions,
  aucun plantage.
- Écarts : `serde-saphyr` au lieu de `serde_yaml_bw` (déjà lié par kube,
  refuse alias et ancres) ; pas de contrôleur ni de finalizer (passe
  périodique ; le finalizer vient avec la copie publique, lot 5) ; pas de
  facettes ; `status.team` ajouté ; pas de pagination de
  `/api/v1/components` (100 par namespace, `truncated`, `shortcut:`).
- Un test du lot 1 (`chart_rbac.rs`) a été **modifié, pas affaibli** :
  l'opérateur lit le catalogue partout depuis la phase 2, la vérification
  « un ServiceAccount n'est pas lecteur public » vise désormais un compte
  sans droit ; trois refus de plus ont été ajoutés pour l'opérateur.
- Seul `weebodevimage` peut être confirmé en phase 2 (seul miroir Forgejo).
- `fuzz/Cargo.lock` n'est couvert que par `trivy fs`, pas `cargo audit`.
- weebo-si (non commité) : `2.argo/helm/catalog-teams/` (teams `weebo` et
  `mobile`), `2.argo/app/templates/catalog-teams.yaml`, valeurs du portail
  (forge, ExternalSecret `catalog-operator-forges`), team `mobile` dans
  `che/hardening`, AuthentikUser `mobile-test`, docs régénérées.
- Quatre dépôts : `owner: WeeboDev` → `owner: weebo` dans
  `catalog-info.yaml`, rien d'autre.
- Détail : `docs/projets.md`.

### Lot 3 — Santé de base

- Barrière rejouée : verte (`audit` rouge une fois sur le réseau, vert au
  second essai). Envtest `todo.rs` : la page « à faire » de `weebo` montre
  `che-user-batleforc-test` en `OutOfSync`/`Degraded` ; un membre de
  `mobile` reçoit 404.
- Écarts : seules les Applications Argo CD sont rattachées aux projets ;
  une Application rattachée reste aussi une brique (la RFC 0007 en veut
  une facette seulement) ; `CheckProvider` attendu au lot 7 ; la route
  `todo` suppose le namespace `team-<nom>` ; pas de métrique
  `catalog_checks` ; raisons `NoAnswer` et `SyncedHealthy` inventées.
- Rien hors dépôt.
- Détail : `docs/sante.md`.

### Lot 4 — Mes workspaces

- Barrière rejouée : verte du premier coup (38 suites Rust, 33 vitest).
- Lecture des `DevWorkspace` avec le jeton de l'utilisateur seulement,
  namespace tiré de `preferred_username` ; contrôles `workspace-*` côté
  portail (RFC 0009 §4.2, §7.2), opérateur non touché ; tableau de bord
  éteint par défaut dans le chart.
- Écarts : **deux lectures sur cinq** (`get_usage` au lot 8,
  `list_workspace_pods` et `tail_init_log` au lot 9) ; pas de nouvelle
  crate (domaine dans `portal-http/src/dashboard.rs`) ; pas de
  `/me/dashboard` ; la fiche relit la liste (au-delà du 100e workspace :
  404) ; motif en sous-chaîne ; CRD DevWorkspace réduite pour envtest ;
  fixture `FailedMount` reconstruite depuis la citation de la RFC [R3] ;
  hypothèse : Dex envoie `preferred_username` avec le scope `profile`.
- Rien hors dépôt.
- Détail : `docs/workspaces.md`.

### Lot 5 — GitHub, GitLab et le public

- Barrière rejouée : verte du premier coup (41 suites Rust, 34 vitest) ;
  fuzz `descriptor` 60 s : 318 441 exécutions, aucun plantage. `cargo clean`
  fait en début de lot (14 Gio).
- GitHub App en RS256 sur `jsonwebtoken`/aws-lc-rs sans nouvelle
  dépendance (clé PKCS#1 seulement), jeton d'installation en lecture seule ;
  forge `gitlab` ; jusqu'à 8 emplacements confirmés chacun par son
  descripteur ; contrôle `mirror` ; copie publique avec finalizer et
  balayage. L'opérateur gagne `patch` sur `components`, borné par une
  nouvelle politique d'admission `catalog-operator-components` (non nommée
  par la RFC).
- Écarts : un miroir se confirme par son descripteur (la RFC le dit
  confirmé par construction) ; emplacement hors `allowed_owners` ignoré
  plutôt que `LocationNotAllowed` ; sans contrôleur, une suppression attend
  le `resync` (10 min) ; cache ETag borné en nombre, pas en octets.
- weebo-si (non commité) : forges `github`/`gitlab` **en commentaire** dans
  `2.argo/helm/portal/values.yaml` ; ExternalSecret à une clé par forge.
- Détail : `docs/forges-et-public.md`.
- Incident orchestrateur : gitleaks a signalé `private-key` sur
  `github.rs:65` mais le commit est passé (le code de sortie était masqué
  par un `tail` dans ma commande). C'était un faux positif — la chaîne
  d'armure PEM `-----BEGIN RSA PRIVATE KEY-----` utilisée pour lire la clé,
  aucune clé réelle. Annotée `// gitleaks:allow` avec sa raison, commit
  amendé ; `gitleaks git` sur `main..HEAD` est propre. Le contrôle gitleaks
  bloque désormais vraiment le commit.

### Lot 6 — Technologies

- Barrière rejouée : verte du premier coup. Quatre cibles de fuzz nouvelles
  (`mise_toml`, `mise_lock`, `containerfile`, `eol`), 60 s chacune, aucun
  plantage. La fixture `Containerfile` a été renommée `from-lines.txt`
  (trivy la prenait pour une vraie image sans `USER`).
- **Données de fin de vie masquées** (`portal.showEol: false`) : le dépôt
  endoflife.date est sous MIT, mais les conditions de l'API n'ont pas pu
  être lues (DNS). L'opérateur calcule tout ; le portail retire `support`,
  `eolFrom` et `runtime-eol`. `operator.technologies` est éteint par défaut.
- Écarts : pas encore de `CheckProvider` (prévu lot 7) ; fichiers relus à
  chaque nouveau commit et non à chaque passe ; images jugées seulement
  pour Docker Hub et rust/node/python/golang/ruby/php ; fin de vie sans
  date = « à surveiller » ; pas de métrique `catalog_eol_up` ni de battement
  `endoflife` ; réponses endoflife.date enregistrées écrites à la main.
- Rien hors dépôt. Détail : `docs/technologies.md`.

### Lot 7 — Build et accès par onglet

- Le sous-agent a été coupé par la limite d'usage, puis relancé où il
  s'était arrêté. Barrière rejouée : verte du premier coup ; fuzz
  `commit_statuses` 60 s : 5 097 359 exécutions, aucun plantage.
- `CatalogBuild`, statuts de commit des trois forges, `ci` et `lint` via
  `CheckProvider` et `StatusWriter::for_tab` (introduits ici, les contrôles
  des lots 3 et 6 y passent aussi), `spec.tabs` (CEL) et droits d'onglet par
  RBAC, Build d'une brique seulement si le descripteur nomme la team
  (sinon `OwnerNotConfirmed`), `catalog-platform`, fiche de brique, blocs
  2 et 3 de l'accueil, permissions GitHub `statuses` et `checks` en lecture.
- Écarts : pas de `CatalogOperations` (lot 11) ; Forgejo : seul `/status`
  combiné ; valeur GitLab inconnue = « autre » ; bloc 3 absent si aucun
  `CatalogBuild` lisible ; projets partagés par nom hors « mes projets » ;
  nouvelle clé portail `[catalog] platform_namespace` ; l'accueil essaie
  chaque namespace de team (borné à 200, `shortcut:`) ; cadenas en emoji.
- Tests modifiés, non affaiblis : T11 GitHub attend 4 permissions en
  lecture ; T9 `App.test.ts` accepte le lien interne vers la fiche de brique
  (toujours aucun `javascript:`) ; trois envtest créent `catalog-platform`.
- weebo-si (non commité) : namespace `catalog-platform`, clés `platform*`
  et `build.enabled: false` dans `2.argo/helm/portal`, destination
  `catalog-platform` dans l'`AppProject` `portal`.
- Détail : `docs/build-et-onglets.md`.

### Lot 8 — Volumes et quotas

- Barrière rejouée : verte du premier coup ; fuzz `longhorn_volume` 60 s :
  4 532 563 exécutions, aucun plantage.
- L'opérateur écrit un `WorkspaceUsage` par namespace de workspace ; son
  RBAC est large (il ne sait pas nommer ces namespaces) mais une nouvelle
  politique d'admission `catalog-operator-workspace-usage` (non nommée par
  la RFC) le borne à l'objet `usage` des namespaces labellisés
  `hardening.weebo.io/workspace-namespace: "true"`. Le portail lit avec le
  jeton de l'utilisateur ; `mobile-test` reçoit 403 sur l'objet de `max`.
- Écarts : battement `longhorn` hors de la date du catalogue ; balayage à
  chaque passe ; deux appels par écriture ; pas de métrique
  `catalog_workspace_usage_last_sync_seconds`. Hypothèses : Longhorn en
  `v1beta2` (sinon « inconnu »), PVC `storage-<id>` ou `claim-devworkspace`,
  volume sans `actualSize` ignoré ; CRD Longhorn réduite pour envtest.
- weebo-si (non commité) : `RoleBinding`
  `dev-ws-<username>-workspace-usage-reader` dans
  `2.helm/user-app/templates/dev-ns.yaml` ; `operator.workspaceUsage` éteint
  dans `2.argo/helm/portal/values.yaml`.
- Détail : `docs/volumes-et-quotas.md`.

### Lot 9 — Vérifier le clone

- Barrière rejouée : verte du premier coup ; fuzz `clone_log` 60 s :
  926 342 exécutions, aucun plantage. `target/` à 16 Gio → `cargo clean`.
- Le client du tableau de bord a désormais ses cinq lectures. Sur clic,
  log de `project-clone` lu avec le jeton de l'utilisateur (64 Kio max),
  identifiants masqués dans les URL, diagnostic `clone-volume-full`, rien
  gardé, 6 vérifications par minute et par utilisateur. Le compte du
  portail ne lit toujours pas `pods/log`.
- Écarts : **fixture reconstruite**, pas provoquée (cluster interdit) ;
  envtest n'a pas de kubelet, le contenu du log vient d'un faux apiserver ;
  masquage plus large que `://nom:jeton@` ; masquage dans `catalog-api` ;
  bouton affiché sur tout workspace non arrêté ; issue `noClone` ajoutée ;
  `futures` ajouté à `portal-http` (déjà tiré par kube). Risque résiduel
  accepté par la RFC : un secret affiché autrement qu'en URL n'est pas
  masqué.
- Rien hors dépôt. Détail : `docs/verifier-le-clone.md`.

### Lot 10 — Les autres briques

- Barrière rejouée : verte du premier coup ; fuzz `brick_object` 60 s :
  5 060 882 exécutions, aucun plantage.
- Sources `angos`, `batlehub`, `authentik` éteintes par défaut, lecture
  seule (`get/list/watch`), sélecteur de label, 5 000 objets max ; facette
  seulement depuis le namespace de la team ou un namespace sans team (T12) ;
  contrôle `objects` dans l'onglet Déploiement. `assert-render.sh` refuse
  toute règle de l'opérateur hors `catalog.weebo.io` qui ne soit pas une
  lecture.
- Écarts : page « Décrire son projet » écrite dans weebo-si (la maquette de
  la RFC la place dans son User Guide) ; aucune valeur de label posée dans
  weebo-si (aucun CR n'appartient clairement à `weebodevimage`) ; CRD
  réduites pour envtest ; pas de colonne `angos` dans la liste ; coupure à
  5 000 non journalisée (`shortcut:`).
- weebo-si (non commité) : clé optionnelle `catalogComponent` dans les
  charts angos, batlehub et auth/sub (6 fichiers) ; trois sources éteintes
  dans `2.argo/helm/portal/values.yaml` ;
  `0.docs/content/docs/user-guide/decrire-son-projet.mdx` et son
  `meta.json`.
- Détail : `docs/autres-briques.md`.

### Lot 11 — Interfaces et Exploitation

- Barrière rejouée : verte du premier coup. Fuzz 60 s, aucun plantage :
  `repo_path` 13 471 991, `api_spec` 110 230, `ingress_route` 4 554 448.
- Kind `API` → `Component.status.interfaces` ; `$text` relatif par
  `RepoPath::parse` (refuse `..`, absolu, schéma, `%`, hors
  `[A-Za-z0-9._-/]`, 200 octets) et `Forge::repo_file` (1 Mio) ; URL
  gardées en lien, jamais téléchargées ; hôtes d'`IngressRoute` par motif
  strict, label seul ; `api-spec`, `api-exposure` ; `CatalogOperations`,
  rôle `catalog-operations-reader`, lien ClickStack construit sans appel.
- Écarts : CRD `IngressRoute` réduite ; « lisible » défini par hypothèse
  pour `asyncapi`/`graphql`/`grpc` ; Exploitation d'une brique seulement à
  côté de son Build ; pas de battement pour `IngressRoute` ; chemin non
  ASCII refusé ; format `/search?service=<nom>` de ClickStack non vérifié.
- weebo-si (non commité) : `operator.interfaces` et `operator.operations`
  éteints dans `2.argo/helm/portal/values.yaml`.
- Détail : `docs/interfaces-et-exploitation.md`.

## Fin de nuit

- Les douze lots sont verts et commités ; aucun n'a eu besoin d'une
  relance pour rouge. Le lot 7 a été coupé par la limite d'usage et repris.
- `cargo clean` fait dans `target/` et `fuzz/target/` ; `ui/node_modules`
  (451 Mio) gardé. 275 Gio libres sur `/var/mnt/data`.
- **Trou d'audit à corriger** : le scanner de mauvaises configurations de
  trivy ne lit pas plusieurs CRD générées (`catalogbuild.yaml`,
  `component.yaml`, `workspaceusage.yaml`, …) : schemars écrit
  `minimum: 0.0` pour les entiers non signés et trivy attend un entier. La
  commande reste verte, mais ces fichiers ne sont pas analysés. Correctif
  probable : que `crdgen` écrive `minimum: 0`.
- **Statut des RFC** : aucune n'est passée en `Implemented` et leurs §18
  ne sont pas écrites. Le code des trois est complet, mais leurs
  observations §6.P n'ont pas été jouées sur le cluster ; le statut et la
  révision face à l'arbre viennent après.
- Non fait sur toute la nuit : aucune image construite (DNS de Docker Hub
  dans podman), aucun test en navigateur ni lecteur d'écran, aucune
  connexion à un vrai Dex, à une vraie forge ou au cluster.

## Gestes du réveil

1. `task image:build TARGET=portal` et `TARGET=operator`, puis
   `task audit:image IMAGE=…` sur chacune.
2. Les sept sondes « à confirmer » de la RFC 0007 §15 : versions et avis du
   §8 ; `expiry.idTokens` de Dex et renouvellement de Che ; phrases de
   `SelfSubjectRulesReview` [R19] et état du cluster face à [R22] ; `aud`
   `weebo-kube` et scope `audience:server:client_id:portal` ; groupe
   autorisé par Dex (app `che` en `enabled: false`) ; validation stricte des
   champs par Argo CD ; `ValidatingAdmissionPolicy` servie en `v1`.
3. weebo-si, lot 1 : `terraform apply` sur `2.terra/vault` **avant** la
   synchro de Dex (sinon Dex, réplique unique, ne redémarre pas et Che et
   `kubectl` perdent la connexion) ; publier le chart `weebo-portail`
   (`oci://ghcr.io/batleforc/charts`) ; observations 1, 9, 11, 12, 13 du
   §6.P ; connexion Che et `kubectl` OIDC.
4. Lot 2 : créer sur `git.weebo.poc` les dépôts publics `weebo/platform` et
   `mobile/platform` et y copier
   `weebo-si/2.argo/helm/catalog-teams/declarations/<team>/` ; jeton Forgejo
   `read:repository` dans Vault `mv/portal/forges/forgejo` (`token`) ;
   pousser `owner: weebo` dans dev-cli, weebodevimage, Weebo4, weebodevhub
   puis resynchroniser le miroir WeeboDevImage ; onboarder `mobile-test`
   (avec O7, seul `weebo_moderator` se connecte par Dex : à trancher) ;
   observations 2, 3, 5, 6, 7, 8, 10 du §6.P.
5. Lot 3 : poser le label `catalog.weebo.io/component` sur les Applications
   qui déploient un projet depuis GitHub (un `repoURL` GitHub ne correspond
   pas à l'emplacement Forgejo confirmé avant le lot 5) ; voir
   `#/teams/weebo/a-faire`.
6. Lot 4 : `portal.dashboard.enabled: true` dans `weebo-si/2.argo/helm/portal`
   et vérifier `cheUrl` ; vérifier que le jeton Dex du client `portal` porte
   `preferred_username` ; observations 1, 2, 5, 6, 7 de la RFC 0009 §6.P ;
   confirmer le préfixe `/dashboard/` de Che.
7. Lot 5 : créer la GitHub App, l'installer sur des dépôts choisis, sa clé
   dans Vault `mv/portal/forges/github` (`private_key`) et son `appId` ;
   dépôt de test gitlab.com et jeton dans `mv/portal/forges/gitlab`
   (`token`) ; décommenter les deux forges **après** les écritures Vault ;
   vérifier le proxy DNS de Cilium ; observations 4 et 14 du §6.P.
8. Lot 6 : confirmer la licence des données de l'API endoflife.date, puis
   `portal.showEol: true` et `operator.technologies.enabled: true` dans
   `weebo-si/2.argo/helm/portal` ; vérifier la sortie Cilium vers
   `endoflife.date:443` ; observations 1, 2, 4, 12 de la RFC 0008 §6.P.
9. Lot 7 : ajouter « Commit statuses » et « Checks » en lecture à la GitHub
   App et les accepter sur l'installation ; vérifier la liste des
   `AppProject` réservés aux admins (`infra`, `monitoring`, `database`,
   `security`) puis `operator.build.enabled: true` ; observations 3, 5-8,
   11, 13-15 de la RFC 0008 §6.P (il faut une troisième team).
10. Lot 8 : appliquer le `RoleBinding` de `user-app`, puis
    `operator.workspaceUsage.enabled: true` ; vérifier Longhorn en
    `v1beta2` ; observations 4 et 10 de la RFC 0009 §6.P.
11. Lot 9 : sur un workspace de test, remplir le volume, redémarrer, lancer
    la vérification ; garder le vrai log comme fixture et graine de fuzz et
    corriger le motif s'il diffère ; observations 3, 8, 9 de la RFC 0009
    §6.P (l'audit doit montrer `get pods/log` au nom de l'utilisateur).
12. Lot 10 : poser `catalogComponent: team-<team>.<projet>` sur les CR d'un
    projet déclaré ; allumer `operator.angos`, `operator.batlehub`,
    `operator.authentik` ; publier la page « Décrire son projet ».
13. Lot 11 : allumer `operator.interfaces` et `operator.operations`,
    labelliser l'`IngressRoute` d'un projet déclaré ; observations 9 et 10
    de la RFC 0008 §6.P ; vérifier le format de lien de ClickStack.
14. Corriger le `minimum: 0.0` des CRD pour que trivy les analyse.
15. Une fois les observations vues : §18 et statut `Implemented` des RFC.
16. Signer les commits : `git rebase --signoff -S main` (lots 3 à 11 et ce
    rapport sont non signés). : `git rebase --signoff -S main`.

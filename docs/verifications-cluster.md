# Vérifications sur le cluster (RFC 0007 à 0019)

Tout ce que le code ne peut pas prouver seul : les observations des §6.P,
les sondes « à confirmer » et les mesures, à jouer en une séance sur le vrai
cluster, le vrai Forgejo, le vrai Che et un vrai navigateur. Écrit le
2026-12-03 depuis un poste sans `kubeconfig` ; aucune ligne n'a été jouée.

Chaque ligne : ce qu'on fait, où, et ce qu'on doit voir. Un écart trouvé
s'écrit dans le §18 de la RFC, puis la RFC passe `Implemented` quand toutes
ses lignes sont vues.

Notation : `$P` = `https://portal.weebo.poc`, `$F` = `https://git.weebo.poc`,
`kubectl` = celui de la personne nommée (OIDC), jamais un compte admin, sauf
mention `(admin)`.

## 0. Avant tout

| # | Geste | Attendu |
| --- | --- | --- |
| 0.1 | Fusionner `feat/portal-paths` de weebo-si dans `develop` (déploiement), puis monter le chart du portail à la version qui porte ces RFC | Argo CD `portal` Synced/Healthy ; `kubectl -n portal get deploy` : `portal` et `catalog-operator` prêts |
| 0.2 | `kubectl -n portal get lease catalog-operator -o jsonpath='{.spec.holderIdentity}'` (admin) | le nom du pod de l'opérateur ; `weebo_catalog_leader` vaut 1 sur `/metrics` |
| 0.3 | `kubectl -n portal scale deploy catalog-operator --replicas=2` (admin), attendre 1 min, journaux du second pod | « waiting for the leader lease », aucune passe ; revenir à 1 réplique |
| 0.4 | `curl -s <pod opérateur>:9090/metrics \| grep weebo_catalog_source_up` | une ligne par source configurée, à 1 |
| 0.4b | même `curl`, sur l'opérateur puis sur le portail, après une connexion et un « Vérifier le clone » | `weebo_catalog_components{ready="true"}` = le nombre de `Component` prêts ; `weebo_catalog_grants` > 0 ; `weebo_catalog_checks` ; `weebo_portal_logins_total{result="success"}`, `weebo_portal_kube_requests_total`, `weebo_portal_log_reads_total`, `weebo_portal_diagnostics_total` ; aucun nom de personne, de team ou de projet dans les étiquettes |
| 0.5 | weebo-forgejo : ses deux exceptions d'audit expirent le **2026-12-05** (RUSTSEC-2026-0620, CVE-2026-137898) | décider : version corrigée, ou nouvelle date datée et justifiée |

## RFC 0007 — portail et catalogue

Sondes « à confirmer » (§15), avant les observations :

| Sonde | Commande | Attendu |
| --- | --- | --- |
| `expiry.idTokens` de Dex | lire la config Dex (admin) | la durée réelle ; ne **jamais** la raccourcir |
| Phrases de `SelfSubjectRulesReview` | `kubectl auth can-i --list -n team-weebo` | les verbes attendus, aucune règle `*` |
| `aud` et scope | décoder un jeton du client `portal` | `aud` contient `weebo-kube` ; scope `audience:server:client_id:portal` accepté |
| Groupe autorisé par Dex | connexion d'un second développeur | il entre (sinon O7 : seul `weebo_moderator` se connecte) |
| Validation stricte d'Argo CD | appliquer un `Component` avec un champ inconnu | refus de l'apiserver |
| `ValidatingAdmissionPolicy` en `v1` | `kubectl api-resources \| grep validatingadmissionpolicies` | `admissionregistration.k8s.io/v1` |

§6.P :

| # | Geste | Attendu |
| --- | --- | --- |
| 1 | `curl -si $P/api/v1/components` sans cookie | `401` |
| 2 | committer un `Component` dans `weebo/platform` | `kubectl get component -n team-weebo` : `Ready=True`, la fiche montre ses emplacements |
| 3 | `kubectl get components -n team-weebo` puis `-n catalog-public`, puis `-A` | même liste que le portail ; `-A` : `Forbidden` |
| 4 | pousser sur GitHub avant la passe du miroir | « en retard sur github », puis « à jour » |
| 5 | `mobile` déclare un dépôt dont le descripteur nomme `weebo` ; puis en second emplacement | `OwnerNotConfirmed`, rien du dépôt dans `status` ; puis `LocationNotConfirmed` |
| 6 | déclarer `github:torvalds/linux` | `LocationNotAllowed`, aucun appel dans le journal de l'opérateur |
| 7 | un membre de `mobile` : `GET $P/api/v1/components/team-weebo/weebodevimage` | `404` ; l'audit de l'apiserver montre un `403` à **son** nom |
| 8 | ajouter `sharedWith: [mobile]`, puis annuler le commit | `200`, puis `404` |
| 9 | `kubectl auth can-i --as=system:serviceaccount:portal:portal --list` (admin) | aucun droit sur le catalogue |
| 10 | compte de l'opérateur : `get secrets`, `create pods`, `patch applications` ; un `RoleBinding` vers `cluster-admin` ; un rôle `update components` | non, non, non ; refusé ; refusé par `catalog-operator-grants` |
| 11 | depuis le pod du portail : `curl https://api.github.com` | délai dépassé, `DROP` dans Hubble |
| 12 | un jeton Dex de Che (`azp: che-cluster`) mis dans le cookie de session | `401` |
| 13 | `kubectl -n portal scale deploy catalog-operator --replicas=0` (admin) | bandeau « périmé » ; remis à 1, il repart seul |
| 14 | supprimer un `Component` public ; deux teams avec le même nom public | sa copie de `catalog-public` disparaît ; deux copies distinctes |

## RFC 0008 — santé, technologies, Build, interfaces

| # | Geste | Attendu |
| --- | --- | --- |
| licence | lire les conditions de l'API endoflife.date | si l'usage est permis : `portal.showEol: true`, `operator.technologies.enabled: true` |
| GitHub App | ajouter « Commit statuses » et « Checks » en lecture, accepter sur l'installation | l'onglet Build lit les statuts GitHub |
| 1 | `kubectl get component weebodevimage -o yaml` | une entrée par outil de `mise.lock` à sa version exacte et par image ; la fiche montre les mêmes |
| 2 | `FROM rust:latest` dans un Containerfile | `runtime-pinned` « à surveiller » |
| 3 | casser la CI | `catalogbuild` : FAILED 1 ; le lien du portail ouvre le run |
| 4 | dev-cli avec `rust@1.84` | `runtime-eol` n'est pas « inconnu » |
| 5 | partager `tabs.build` avec la team B | B lit le `CatalogBuild` ; C reçoit `Forbidden` |
| 6 | C dans le portail | ni onglet Build, ni `ci` ; `/build` → `404` |
| 7 | C : `kubectl get component` | aucun nom de statut, ni `ci` ni `lint` |
| 8 | `kubectl apply` d'un composant `Team` avec un onglet Build `Public` | refusé |
| 9 | `$text: https://169.254.169.254/latest/meta-data` | aucune sortie dans Hubble, `api-spec` « inconnu » |
| 10 | `$text: ../../autre-depot/secret` | aucun appel de forge pour ce chemin |
| 11 | « voir sur github » d'un dépôt privé, sans droit | `404` de GitHub |
| 12 | couper endoflife.date | « inconnu » à l'expiration du cache, jamais « bon » |
| 13 | une heure sans changement de forge | `resourceVersion` inchangé |
| 14 | Application de label propriétaire `b` vers un dépôt de `a` | aucun `CatalogBuild` dans `team-b`, `OwnerNotConfirmed` |
| 15 | éteindre `features.build` et redémarrer | aucun `CatalogBuild` ni droit d'onglet restant |
| ClickStack | ouvrir le lien `https://clickstack.weebo.poc/search?service=<nom>` | la recherche du service (format jamais vérifié) |
| GitLab | une valeur de `status` réelle | connue (sinon « autre ») |

## RFC 0009 — tableau de bord et workspaces

| # | Geste | Attendu |
| --- | --- | --- |
| Che | ouvrir le lien d'un workspace arrêté | le préfixe `/dashboard/` de Che est le bon |
| Longhorn | `kubectl get volumes.longhorn.io -A` (admin) | servi en `v1beta2` (sinon « inconnu ») |
| 1 | nombre de workspaces de l'accueil | = `kubectl get dw -n dev-ws-<moi>` ; sous chaque nom, « dépôt : » suivi de l'adresse que clone le workspace, sans identifiant ni lien |
| 2 | un workspace en `FailedMount` | `volume-mount-failed` et le message brut |
| 3 | remplir un volume, redémarrer, « Vérifier le clone » | `clone-volume-full` ; l'audit montre `get pods/log` au nom de la personne ; **garder le vrai log** comme fixture et graine de fuzz |
| 4 | même volume avant l'échec | `workspace-volume` « à surveiller » |
| 5 | workspace arrêté, le bouton | ouvre Che ; `kubectl get dw -w` ne montre aucun changement venu du portail |
| 6 | le workspace de quelqu'un d'autre | `404`, aucune requête vers son namespace |
| 7 | `kubectl auth can-i --as=system:serviceaccount:portal:portal get pods/log -A` (admin) | `no` |
| 8 | `https://user:s3cret@host` dans le log | `***`, `s3cret` nulle part |
| 9 | 7e diagnostic dans la minute | `429` |
| 10 | compte de l'opérateur : `get pods`, `get secrets`, `create/delete rolebindings` dans un namespace de workspace | `no` partout |

## RFC 0010 — self-service

Aucune des douze observations n'a été faite contre le client réel.

| # | Geste | Attendu |
| --- | --- | --- |
| 1, 2 | ouvrir `$P/self-service`, choisir une team, rendre l'offre `component` | les teams de la personne ; YAML, fichier et lien une fois `main` protégé |
| 3 | fusionner la PR | `kubectl get component -n team-weebo weebo-image` : `Ready`, appliqué par Argo CD |
| 4, 5, 6 | valeurs refusées, team d'autrui, offre forgée | messages sous le champ ; `403 not_member` avant toute lecture ; offre fermée refusée |
| 7 | une seconde PR ; `grep` du jeton dans les journaux | aucun écran de consentement ; zéro occurrence |
| 8 | compte admin de Forgejo | refusé, aucun `POST /contents` dans le journal d'accès de Forgejo |
| 9 | `branch-protection` allumé | « à faire » sur un dépôt sans protection |
| 10 | `state` altéré ou autre session | rien n'est écrit |
| 11 | `ForgejoOrganization` `weebo-x`, `portail-B`, sans `ownerRef` | refus du cluster : **citer** les messages dans le §18 |
| 12 | politiques déployées (`weebo-allow`, `che-workspaces`) | mêmes décisions qu'avant la mise à jour |
| alerte | poser l'alerte `invalid_client` de `docs/metriques.md` dans weebo-si ; supprimer puis recréer l'application OAuth2 | l'avertissement part dans les 15 min, puis se tait |
| maquettes | comparer les écrans au §4.5 | écarts notés au §18 |

## RFC 0011 — créer un dépôt

| # | Geste | Attendu |
| --- | --- | --- |
| 1 | team `weebo`, nom `essai` | PR fusionnée ; `$F/weebo/essai` privé, fichiers du modèle, `main` protégé |
| 2 | organisation `mobile` | `400` sous « Organisation » |
| 3 | YAML à la main avec `remoteName: mobile` | erreur de synchro, message de weebo-forgejo cité, pas de `mobile/essai` |
| 4 | `repository: ops/secrets` | refusé par `allowedTemplates` |
| 5 | un membre de la team pousse une branche sur `weebo/essai` | accepté |
| 6 | dépasser le quota | refusé |

Puis écrire le §18 de la RFC 0011.

## RFC 0012 — « Nouveau projet » (après 0.1)

| # | Geste | Attendu |
| --- | --- | --- |
| 5 (d'abord) | ouvrir `https://cde.dev.weebo.poc/#https://git.weebo.poc/<team>/<nom>` | le dépôt privé s'ouvre dans un workspace ; forme jamais essayée |
| 1 | parcours avec `essai` | une PR, un commit, deux fichiers ; après fusion, le dépôt existe et le `Component` est `Ready` |
| 2 | nom `portal` | `409 exists`, aucun `POST` sur `weebo/platform` |
| 3 | `mobile` poste `team: weebo` | `403 not_member` |
| 4 | `forgejoRepositories.enabled: false` | « NotInAppProject », `paths/render` → `409` |
| 6 | `/metrics` du portail | `weebo_portal_selfservice_pull_requests_total{target="nouveau-projet",outcome="ok"}` = 1, un point dans l'histogramme |
| 30 jours | relire les deux mesures de `docs/metriques.md` | au moins une demande par team ; médiane de confirmation sous 30 min |
| métriques | poser `podAnnotations` et `networkPolicy.metricsFrom` (`docs/metriques.md`) dans weebo-si | le collecteur `otel-node` lit `/metrics` |

## RFC 0013 — agencement (thème sombre, lecteur d'écran)

| # | Geste | Attendu |
| --- | --- | --- |
| 1 | accueil | 3 projets ; baie : Projets 3, Briques 3, Workspaces 4 |
| 2 | facette Briques | 3 lignes, aucune cachée derrière un bouton |
| 3 | filtre « dev », puis « xyz » | « 1 projet sur 3 » ; la phrase vide et « Effacer le filtre » |
| 4 | `mobile` | aucune ligne ni compte pour un projet de `weebo` |
| 5 | `/projets` et `/briques` | la bonne facette |
| 6 | sur une fiche, la cellule Déploiement | saute à sa section ; le fil d'Ariane reste collé |
| thème | « Thème » dans l'en-tête : Sombre, recharger, puis Système et changer le thème du poste | Sombre tient au rechargement sans éclair clair ; en Système, la page suit le poste sans recharger ; Échap rend le focus au bouton |
| lecteur | Orca sur la liste et une fiche | compte inconnu et « non jugé » dits ; région `status` du filtre annoncée |

## RFC 0014 — relations et graphe

| # | Geste | Attendu |
| --- | --- | --- |
| 0 | déclarer le `catalog-info.yaml` de weebo-si et celui de weebo-portail (écrit à la racine) | les deux `Component` `Ready` |
| 1 | `kubectl get component -n team-weebo weebo-si -o jsonpath='{.status.relations}'` | les trois références ; la fiche de weebodevimage : « Utilisé par : weebo/weebo-si » |
| 2 | `mobile` déclare `component:weebo/weebodevimage` non partagé | « non résolue », rien de plus dans l'onglet réseau |
| 3 | `n-existe-pas` | DOM identique, aucune requête de plus |
| 4 | pnpm dans `ui/package.json` | 10.33.0, aucun chemin `node_modules`, `forge_calls` +1 page d'arbre |
| 5 | **mesurer l'arbre sur Forgejo et GitLab** (§18 : seul GitHub l'est) : `curl -s "$F/api/v1/repos/<o>/<r>/git/trees/main?recursive=true" \| jq '.tree \| length'` et la taille de la réponse, pour ce dépôt et le plus gros ; idem `https://gitlab.com/api/v4/projects/<id>/repository/tree?recursive=true&per_page=100` | entrées et octets notés au §18 ; aucun `TooLarge` sous `MAX_TREE` (8 Mio) |
| 6 | GitHub tronqué / `429` simulés | racine seule et un avertissement / aucun appel de plus |
| 7 | clavier et Orca sur le graphe | « weebodevimage, projet, à faire, lien » |
| 8 | facettes `argocd`, `angos` | noter lesquelles mènent à une brique, lesquelles à un nœud source |

## RFC 0015 — graphe à l'échelle et adresses

| # | Geste | Attendu |
| --- | --- | --- |
| 1 | `curl -sI $P/projets/team-weebo/weebodevimage` | `200 text/html`, `no-cache`, CSP |
| 2 | `/api/v1/n-existe-pas`, `/auth/x`, `/scalar/x`, `/assets/x.js` | `404`, pas de HTML |
| 3 | `$P/#/projets/team-weebo/weebodevimage` | réécrit en chemin, sans rechargement |
| 4 | `$P/#//evil.example/x`, `$P/#/projets/../../x` | « introuvable », reste sur l'origine |
| 5 | clic sur un projet, Retour, clic milieu | pas de rechargement ; focus rendu ; nouvel onglet |
| 6 | 61 projets | 24 nœuds et « et 37 autres », hauteur sous 2 100 px, Tab par colonne |
| 7 | `/graphe/team-mobile/secret` | « pas dans votre catalogue », même DOM qu'un projet absent |
| 8 | vue d'ensemble | 4 nœuds de team au plus, « 61 » sur l'arête Argo CD |
| 9 | fin d'un flux du self-service | `/self-service/<offre>?selfservice=ok` et son bandeau |
| ingress | l'`IngressRoute` du portail dans weebo-si | une règle `Host` seule, sans `PathPrefix` |

## RFC 0016 — briques et workspaces dans le graphe

| # | Geste | Attendu |
| --- | --- | --- |
| 7 (d'abord) | le jeton d'une personne liste les ConfigMap de son namespace de workspace ; aucune autre fonction du durcissement ne pose la même paire de labels | vrai ; sinon rouvrir la décision 3 |
| 1 | `kubectl get resource -n catalog-public che -o jsonpath='{.spec.relations}'` | 3 références |
| 2 | vue de Che | les 3 workspaces de max, plus Dex, DWO, Traefik |
| 3 | `alice` | aucun nœud de workspace, rien de max dans `/me/workspaces` |
| 4 | `/graphe/workspaces/weebo-si` pour alice | « introuvable » |
| 5 | ConfigMap `registry-config` ; puis la supprimer | « miroir → BatleHub » ; puis disparu |
| 6 | `catalog.weebo.io/depends-on: "Resource:Foo!"` | avertissement sur la fiche de la brique |

## RFC 0018 — liens, runbook, contact

| # | Geste | Attendu |
| --- | --- | --- |
| 9 (d'abord) | un lien `{repo}` (`weebo%2Fweebo-portail`) | ouvre la bonne page de l'outil cible ; sinon rouvrir la décision 3 |
| 1 | 3 modèles de `operations.links` | 3 `status.links`, `{namespace}` = `team-weebo` |
| 2 | une brique | aucun lien `{namespace}` ; `{argocdApp}` vise sa propre Application |
| 3 | un hôte `{component}` | l'opérateur refuse de démarrer ; le bandeau le dit après 3 resync |
| 4 | `spec.system: x/../admin?y=1#z` | encodé `x%2F..%2Fadmin%3Fy%3D1%23z` ; `..` seul : lien retiré |
| 5 | `kubectl annotate ns team-weebo platform.weebo.io/contact=https://…` (admin) ; puis `javascript:x` | lien affiché en une passe ; puis texte seul |
| 6 | `checks.runbook: true` | weebo-notify « à surveiller » (fiche, à faire, « Ce qui bloque ») ; `experimental` : aucun contrôle |
| 7 | max ; alice | max voit les contrôles des autres teams et une brique `Degraded` sous « plateforme » seulement ; alice ne voit rien de team-weebo |
| 8 | alice sur une fiche de weebo | aucun `operations`, mais le contact |

## RFC 0019 — alertes par composant

| # | Geste | Attendu |
| --- | --- | --- |
| 6 (d'abord) | `curl -H "Authorization: Bearer <jeton du rôle le plus faible>" https://grafana…/api/alertmanager/grafana/api/v2/alerts?active=true` ; puis un compte sans droit | `200` avec les alertes ; `403`, **pas** `200 []` ; noter le nom réel de l'en-tête d'horodatage du webhook |
| 7 (d'abord) | `curl https://<gatus>/api/v1/endpoints/statuses` | la forme lue par l'adaptateur ; `security` la protège-t-il ? |
| ClickStack | chercher une API de liste des alertes en cours | s'il y en a une : écrire l'adaptateur (décision 6) ; sinon, rien |
| 1 | règle de test `HighErrorRate` | `.status.alerts[0].name` ; deux passes de plus : `resourceVersion` inchangé |
| 2 | webhook ; 3 appels en 10 s | `pass started reason=webhook` ; une seule passe anticipée |
| 3 | `POST` non signé | `401`, pas de passe anticipée |
| 4 | appel signé portant une alerte inventée | `204`, l'alerte n'apparaît nulle part |
| 5 | `/hooks/alerts/inconnu` | `401`, compteur `source="unknown"` +1, le nom absent du journal |
| 8 | Kuma `team-weebo/weebo-portail` en panne ; `google` | affiché ; compté dans `weebo_catalog_alerts_unmatched{source="kuma"}` |
| 9 | bob | « Réservé », aucune alerte dans `/me/dashboard` ; la copie publique n'a pas de champ d'alerte |
| 10 | Gatus `team-autre` ; `generatorURL` vers un autre hôte | jeté ; lien retiré |
| 11 | Alertmanager coupé | « Source am injoignable », anciennes alertes « (pas à jour) », `alert_source_up` = 0, bandeau du catalogue éteint, alertes gardées après un redémarrage de l'opérateur |
| tri | 60 alertes sur plusieurs teams, dont une critique dans la dernière team lue | l'accueil commence par la critique la plus ancienne |
| `namespaces` | chaque source dont les règles ne sont pas revues dans weebo-si | porte `namespaces` (`docs/interfaces-et-exploitation.md`) |
| horodatage | point de contact Grafana en `hmac` | l'en-tête d'horodatage est réglé ; un appel rejoué après 5 min → `401` |

## Navigateur et lecteur d'écran, toutes RFC

- Comparer les écrans aux maquettes des RFC 0010 (§4.5), 0012, 0018 et
  0019 ; noter les écarts au §18 de chacune.
- Orca sur les pages des RFC 0013 à 0016 (jamais essayé).

# Déploiements et révisions (RFC 0017)

La section Déploiement d'un projet dit, pour chaque Application Argo CD qui
le déploie, quelle version tourne, depuis quand, et si elle est en retard.
Deux chemins, dans cet ordre : par **commit** (une Application qui lit le
dépôt du projet, phase 1), sinon par **artefact** (le tag d'une image ou la
version du chart du projet, retrouvé parmi les tags de son dépôt, phase 2).
Phase 3 : **ce qui a changé** (le `CHANGELOG.md` à la révision déployée,
la release de la forge à défaut), dans l'onglet Exploitation. Phase 4 : la
**page Déploiements**, toutes les Applications sur une page.

## Ce que l'opérateur lit

Pour chaque Application qui touche un dépôt du projet (`spec.source` ou
`spec.sources[]`) :

- **la version** : le dernier élément de `status.history[]`, son `revision`
  ou le `revisions[i]` aligné sur `spec.sources[i]`. Seul un commit (40 ou
  64 caractères hexadécimaux) compte ; une révision OCI `sha256:` n'en est
  jamais un ;
- **la date** : le `deployedAt` du même élément ;
- **l'état** : `status.sync.status` et `status.sync.revision(s)`.

Une Application qui ne lit aucun dépôt du projet passe au chemin par
artefact (ci-dessous) ; sans artefact du projet, elle reste listée, « non
comparable : aucune source ni artefact de ce projet ».

## Le chemin par artefact

Les candidats d'une Application sont :

- chaque image `nom:tag` de `status.summary.images` (16 lues, 256
  caractères chacune ; une image par condensat seul, `nom@sha256:…`, est
  ignorée) ;
- sa source Helm : `chart` (ou le dernier segment d'un `repoURL` `oci://`)
  à la version du **dernier déploiement**,
  `status.history[-1].source(s).targetRevision`, pas celle que `spec`
  demande. Pour un chart OCI, `history[-1].revision` est un condensat
  `sha256:`, jamais montré.

**Convention de nom** : un candidat est du projet si le dernier segment de
son nom (après le dernier `/`, sans tenir compte de la casse) est le nom du
dépôt, le nom du projet (`Component`) ou le `metadata.name` de son
`catalog-info.yaml`. `ghcr.io/batleforc/weebo-portail:0.3.0` est du projet
`weebo-portail` ; `…/weebo-portail-operator:0.3.0` ne l'est pas, ni un chart
tiers (`redis`, `external-dns`).

**Convention de tag** : seul un tag semver est une version (`1.2.3` ou
`v1.2.3`, préversion permise comme `v0.8.0-rc.1`), au motif
`^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$` et sans `..`. `latest`, `main`,
`stable` ne sont jamais des versions : un projet qui ne publie que ceux-là
est « non comparable : aucun tag de version (semver) sur ses images ».

Le tag est cherché tel quel, puis préfixé de `v` (`0.3.0`, puis `v0.3.0`),
dans la **première page** de tags du dépôt du projet (sa première location
confirmée) : 100 chez GitHub et GitLab, 50 chez Forgejo. Trouvé, la version
montrée est ce tag, « v0.3.0 (chart) » ou « v0.3.0 (image) » (le chart
d'abord à version égale) :

- **à jour** si aucun tag semver **stable** de la page n'est plus haut ;
- sinon **en retard**, « en retard : 4 versions plus récentes (v0.7.0) », et
  un lien « Comparer v0.3.0…main » vers la branche par défaut. Une
  préversion n'est jamais comptée ; au-delà de 16, « au moins 16 » ;
- plusieurs versions du projet dans une Application (un chart et une image
  qui divergent) : la plus haute, et « plusieurs versions dans cette
  Application ».

L'état `Synced`/`OutOfSync` n'entre pas dans ce jugement : il reste affiché
à côté. Causes de « non comparable » propres à ce chemin :

| Cause | Texte |
| --- | --- |
| tag absent de la première page (ou liste de plus de 2 Mio) | « version absente des derniers tags du dépôt » ; un `warn` au journal quand la page est pleine |
| aucun tag semver | « aucun tag de version (semver) sur ses images » |
| la forge répond `403` sur la liste | « la forge refuse la liste des tags » |

La liste des tags n'est lue que pour un projet dont une Application a un
artefact du projet, une fois par cadence de la forge (même attente après une
erreur ou un quota). L'opérateur n'en garde que `(tag, commit)`, avec l'ETag
de la réponse : la lecture suivante est conditionnelle (`304`). Un nom de tag
lu sur une forge n'entre jamais dans un chemin de requête ; il n'entre dans le
lien de comparaison qu'au motif ci-dessus, comme un seul segment.

## La référence suivie

Le `targetRevision` de la source du projet dit ce qui est comparé :

| `targetRevision` | Référence suivie | Comparée avec |
| --- | --- | --- |
| vide ou `HEAD` | la branche par défaut | sa tête |
| un commit | épinglée sur ce commit | la tête de la branche par défaut |
| une branche | cette branche | sa tête, lue sur la forge |
| un tag (la forge répond 404 sur la branche) | épinglée sur ce tag | la tête de la branche par défaut |

Une branche doit passer la même règle de nom que le reste du portail, sinon
l'Application est « non comparable : révision suivie illisible ». Au plus
4 branches sont lues par projet et par passe ; au-delà, « non comparable :
plus de 4 branches suivies ». Ces lectures suivent la cadence de la forge (même
attente après une erreur ou un quota) et sont gardées entre deux passes.

## Les états

- **à jour** : `Synced` et la révision synchronisée est la tête de la
  référence suivie ;
- **en retard** : tout autre cas comparable, avec un lien « Comparer » vers la
  forge ;
- **non comparable** : avec sa raison ;
- **état inconnu** : la forge n'a pas été lue à ce tour ; la référence suivie
  du tour précédent est gardée, et au chemin par artefact la version trouvée
  au tour précédent.

L'état est toujours écrit en mots ; le cuivre ne fait que le souligner.

Le contrôle `argocd` du projet reste calculé sur toutes ses Applications. La
fiche en montre au plus 32, les plus urgentes d'abord, rangées par nom ; les
autres sont comptées (« et N autres Applications, toutes à jour. »).

## Le lien de comparaison

Il n'existe que pour une Application en retard : du commit déployé (ou du tag,
au chemin par artefact) à la référence suivie. Il est construit à partir de
l'URL configurée de la forge et du dépôt du projet, jamais d'une valeur lue
dans l'Application : `/compare/a...b` sur GitHub et Forgejo,
`/-/compare/a...b` sur GitLab. L'hôte doit être celui de la forge ; une
référence qui contient `@`, `?`, `#`, `%` ou `\` ne donne pas de lien, et un
`/` est encodé `%2F`. Le portail ne l'affiche qu'en `https://`, dans un nouvel
onglet.

## Ce qu'une brique publique expose (T7)

L'index des briques est lisible par tous. Une brique Argo CD y gagne trois
champs :

- `revision` : le commit déployé ;
- `deployedAt` : sa date ;
- `deployedFrom` : la clé du dépôt d'où il vient (`hôte/chemin`, sans schéma,
  sans identifiant ni jeton, limitée à `[a-z0-9._/-]`).

« Déployée par &lt;projet&gt; » n'est jamais écrit par le serveur : le
navigateur le retrouve en comparant `deployedFrom` aux `repoKeys` des projets
que la personne voit déjà. Quelqu'un qui ne liste pas le projet ne voit donc
que le commit et sa date.

## Ce qui a changé (phase 3)

Construit par la passe des projets, après le choix des 32 facettes, écrit
dans le `CatalogOperations` du projet (`status.changes`, écrivain unique :
`sweep_operations`) ; lu donc sous les droits de `tabs.operations`, comme
les alertes. Réglage : `[features.operations] changelog = true` (défaut ;
chart `operator.operations.changelog`). `false`, ou l'onglet Exploitation
éteint : aucune lecture, aucun champ `changes`.

- **Quels commits** : les commits déployés distincts des facettes gardées,
  dans leur ordre, 4 au plus (chemin 1 : la révision de l'historique ;
  chemin 2 : le commit du tag trouvé). Les Applications d'un même commit
  font un seul bloc.
- **Quel fichier** : `CHANGELOG.md` à la racine seulement, lu par
  `repo_file` (1 Mio) à ce commit, puis à la tête de la ref suivie s'il en
  diffère.
- **Sections** : un titre `## …` ouvre une section ; `- - -` (cocogitto)
  est ignoré. Chemin 2 : la section déployée est la première dont le titre
  nomme le tag (avec ou sans `v`, version entière : `v0.1.1` n'est pas dans
  `v0.1.10`), la première à défaut. Chemin 1 : la première section, dite
  « Contient <titre> et les commits qui suivent ». En attente : les
  sections de la tête absentes au commit déployé (`Unreleased` compte), 5
  au plus, la plus récente d'abord ; au-delà, « ou plus ».
- **Nettoyage** : `[texte](url)` → `texte`, `**` et `__` retirés, `#` d'un
  titre retiré, rien d'autre ; seul `\n` reste des caractères de contrôle
  (ESC, `\r` partent ; la suite d'une séquence ANSI reste du texte), ni
  format Unicode (`Cf`), ni U+2028/2029. Titre ≤ 128 caractères, corps ≤
  **2 Kio** (coupé en fin de ligne, « … »), 256 Kio du fichier analysés.
  L'onglet l'affiche en texte (`white-space: pre-wrap`).
- **À défaut de fichier** : chemin 2, la release du tag sur la forge
  (`GET …/releases/tags/<tag>` chez GitHub et Forgejo, `…/releases/<tag>`
  chez GitLab ; 64 Kio ; le tag passe `tag_ok` et entre comme un segment
  encodé) ; chemin 1 : rien, et l'onglet le dit (« Aucun changelog : pas
  de CHANGELOG.md à … »), cas de weebo-si.
- **Illisible** (> 1 Mio, binaire, non UTF-8, `4xx`) : condition
  `ChangelogUnreadable` dans `status.changeConditions`, pas de section.
- **Lien de comparaison** : construit pour chaque bloc, de la version
  déployée à la ref suivie ; au chemin 1 il reste affiché quand rien
  n'attend (des commits non publiés peuvent attendre).
- **Lectures** : un fichier par commit, gardé tant qu'une passe s'en sert
  (un commit ne change pas) ; une release par (dépôt, tag, commit). Une
  forge qui ne répond pas, ou une facette « état inconnu » : les
  changements précédents restent, sans réécriture.
- **Copie publique** (`catalog-public`) : construite champ par champ ;
  `changes` n'y entre que pour un dépôt que la forge a dit **public** à
  cette passe ; `changeConditions` jamais.
- **Taille** : le `CatalogOperations` le plus gros que l'opérateur puisse
  écrire (tout champ à sa borne, JSON au pire) fait 229 Kio, dont 147 Kio
  de `changes` ; accepté par l'apiserver (test envtest
  `max_size_operations_is_accepted`). Avec 4 Kio par section, le texte des
  changements seul passait 64 Kio (99 Kio) : la borne est de 2 Kio (§10.3
  de la RFC).

Métrique `weebo_catalog_changelog_reads_total{result}` (`read`, `cached`,
`absent`, `unreadable`).

## La page Déploiements (phase 4)

`/deploiements`, entrée « Déploiements » de la baie, sous « Vue ». Une ligne
par Application Argo CD : Application, Composant (le projet, ou « &lt;nom&gt; ·
brique »), Team (« plateforme » pour une brique), Version (le tag, ou le
commit sur 7 caractères), État en mots, Déployée le.

- **Aucune lecture de plus** (T8) : la page lit les mêmes listes que le
  Graphe (les projets, et jusqu'à 5 pages de briques), avec le jeton de la
  personne, et les assemble dans le navigateur. Un projet que la personne
  ne liste pas n'y paraît jamais ; une personne qui n'est pas admin ne voit
  que les briques publiques.
- **Une brique et une facette de même nom** (la même Application) font une
  seule ligne, celle de la brique, avec l'état de la facette.
- **État d'une brique** : celui de la facette de même nom du projet que son
  `deployedFrom` désigne (ou, au chemin 2, sans `deployedFrom`, d'un autre
  projet listé qui a cette facette) ; absente et comptée dans les écartées
  quand toutes les écartées sont à jour, « à jour » ; sinon « non comparé ».
- **État** : « à jour », « en retard », « non comparable », « état
  inconnu » ou « non comparé ». La liste des projets ne porte que l'état de
  chaque Application : « en retard sur develop » ou « 4 versions plus
  récentes » se lisent sur la fiche du projet.
- **Filtres** : la team (« toutes », chaque team, « plateforme » pour les
  briques, comme « Ce qui bloque ») et « en retard seulement ». Les comptes
  en tête (« 4 en retard · 12 non comparables · 71 Applications »)
  suivent la team et sont annoncés à chaque changement.
- **Tri** par défaut : en retard, puis état inconnu, puis non comparable,
  puis la date de déploiement la plus ancienne. Chaque colonne se trie d'un
  clic (`aria-sort`), un second clic inverse.

## Montée de version

Les champs sont écrits seulement quand les CRD les connaissent :
`facetsOmitted` dans `Component`, `deployedFrom` dans `Resource` et
`changes` dans `CatalogOperations` (sans lui, le changelog est éteint). Avec un
CRD ancien, l'opérateur l'écrit dans ses logs (niveau `error`) et continue
sans eux : appliquer d'abord les CRD du chart, puis l'opérateur.

La métrique `weebo_catalog_deployments{state}` compte les Applications par
état (voir [les métriques](metriques.md)).

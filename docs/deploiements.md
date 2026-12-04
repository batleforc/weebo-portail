# Déploiements et révisions, phase 1 (RFC 0017)

La section Déploiement d'un projet dit, pour chaque Application Argo CD qui
le déploie, quelle version tourne, depuis quand, et si elle est en retard sur
la référence qu'elle suit. La phase 1 couvre le chemin « commit » : une
Application qui lit le dépôt du projet. Les tags, images, charts et la page
Déploiements viennent dans les phases suivantes.

## Ce que l'opérateur lit

Pour chaque Application qui touche un dépôt du projet (`spec.source` ou
`spec.sources[]`) :

- **la version** : le dernier élément de `status.history[]`, son `revision`
  ou le `revisions[i]` aligné sur `spec.sources[i]`. Seul un commit (40 ou
  64 caractères hexadécimaux) compte ; une révision OCI `sha256:` n'en est
  jamais un ;
- **la date** : le `deployedAt` du même élément ;
- **l'état** : `status.sync.status` et `status.sync.revision(s)`.

Une Application qui ne lit aucun dépôt du projet reste listée, « non
comparable : aucune source de ce projet ».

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
  du tour précédent est gardée.

L'état est toujours écrit en mots ; le cuivre ne fait que le souligner.

Le contrôle `argocd` du projet reste calculé sur toutes ses Applications. La
fiche en montre au plus 32, les plus urgentes d'abord, rangées par nom ; les
autres sont comptées (« et N autres Applications, toutes à jour. »).

## Le lien de comparaison

Il n'existe que pour une Application en retard. Il est construit à partir de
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

## Montée de version

Les champs sont écrits seulement quand les CRD les connaissent :
`facetsOmitted` dans `Component` et `deployedFrom` dans `Resource`. Avec un
CRD ancien, l'opérateur l'écrit dans ses logs (niveau `error`) et continue
sans eux : appliquer d'abord les CRD du chart, puis l'opérateur.

La métrique `weebo_catalog_deployments{state}` compte les Applications par
état (voir [les métriques](metriques.md)).

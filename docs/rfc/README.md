# RFC

Une RFC décrit un changement avant qu'on le construise : ce qu'il résout, son
contrat, sa sécurité, son exploitation et les alternatives écartées.

Statuts : `Draft`, `In review`, `Accepted`, `Implemented`, `Rejected`,
`Superseded by NNNN`. Un fichier ne change ni de place ni de numéro.

| # | Titre | Statut |
| --- | --- | --- |
| [0007](0007-portail-catalogue.md) | Le portail de plateforme : un catalogue des briques et des projets | Accepted |
| [0008](0008-catalogue-etendu-sante.md) | Catalogue étendu : interfaces, technologies, santé des projets et accès par onglet | Accepted |
| [0009](0009-tableau-de-bord.md) | Le tableau de bord : mes workspaces, mes projets, mes CI | Accepted |
| [0010](0010-self-service.md) | Le self-service : demander un objet de plateforme depuis le portail | Implemented |
| [0011](0011-creer-un-depot.md) | Créer un dépôt de projet depuis le self-service | Accepted |
| [0012](0012-nouveau-projet.md) | Nouveau projet : un parcours qui enchaîne les offres | Accepted (phases 1 et 2 livrées) |
| [0013](0013-agencement.md) | Agencement : retrouver ses objets | Accepted (phases 1 à 3 livrées) |
| [0014](0014-relations-et-graphe.md) | Relations entre composants, graphe et détection en profondeur | Accepted (livrée en v0.5.0 et v0.6.0) ; page Graphe revue par la 0015 |
| [0015](0015-graphe-a-l-echelle-et-adresses.md) | Un graphe qui tient à l'échelle, et des adresses réelles | Implemented |
| [0016](0016-briques-et-workspaces-dans-le-graphe.md) | Les liens entre briques, et les workspaces dans le graphe | Implemented |
| [0017](0017-deploiements-et-revisions.md) | Ce qui est déployé, ce qui a changé : versions, changelog, weebo-si au catalogue et page Déploiements | Draft |
| [0018](0018-exploitation-liens-runbook-contact.md) | Exploitation : liens paramétrés, runbook, contact de la team et ce qui bloque pour toutes les teams | Implemented |
| [0019](0019-alertes-par-composant.md) | Les alertes en cours, par composant | Implemented (sans ClickStack) |
| [0020](0020-plugins.md) | Les plugins : un contrat pour étendre le portail sans le recoudre | Accepted (phases 0 à 3 livrées, premier plugin à choisir) |

Les numéros continuent ceux de
[weebo-si](https://github.com/batleforc/weebo-si), où ces trois RFC ont été
écrites avant d'être transmises ici le 2026-11-29. La 0017 (déploiements et révisions, découpée de la 0014) est écrite le 2026-12-03 ; la 0020 (plugins) est écrite le 2026-12-04 ; la prochaine nouvelle est la 0021.

Ordre de lecture : la 0007 pose le socle (portail sans privilège, opérateur
de catalogue), la 0008 et la 0009 s'appuient dessus.

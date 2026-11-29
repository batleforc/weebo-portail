# Vérifier le clone (lot 9, RFC 0009 phase 4)

Ce que le lot 9 ajoute aux lots 0 à 8 : le bouton « Vérifier le clone »,
qui lit **sur un clic, avec le jeton de l'utilisateur**, la fin du log du
conteneur de clone de son workspace, masque les identifiants, reconnaît
`clone-volume-full` et renvoie le tout au navigateur sans rien garder. Le
portail n'a toujours aucun droit propre ; l'opérateur n'est pas touché.

## Ce qui tourne

```mermaid
sequenceDiagram
    participant B as navigateur
    participant P as portail
    participant K as kube-apiserver
    B->>P: GET /api/v1/me/workspaces/{name}/clone-check (clic)
    P->>P: 6 / min / utilisateur, sinon 429 et rien n'est lu
    P->>K: list devworkspaces (jeton utilisateur)
    P->>K: list pods ?labelSelector=controller.devfile.io/devworkspace_id=<id>
    P->>K: get pods/<pod>/log ?container=project-clone&tailLines=200&limitBytes=65536
    K-->>P: fin du log (lue au plus 64 Kio)
    P->>P: masquage, puis recherche du motif
    P-->>B: outcome, diagnostic, log masqué (rien n'est gardé)
```

- **Route** `GET /api/v1/me/workspaces/{name}/clone-check` (tag
  `dashboard`) : nom DNS sinon `400` (avant le compteur) ; flag éteint ou
  workspace absent : `404` ; au-delà de 6 appels par minute et par
  utilisateur (clé : l'e-mail du jeton, compteur en mémoire par réplique) :
  `429` `too_many_requests`, **avant toute lecture**. Réponse `CloneCheck` :

  | `outcome` | Quand | Page |
  | --- | --- | --- |
  | `read` | le log a été lu | la phrase du diagnostic s'il y en a un, puis « Fin du log de « project-clone » (lu avec votre compte, non conservé) », ou « Aucune erreur connue… », ou « Le log du clone est vide » |
  | `refused` | l'apiserver refuse (`403`) la liste des pods ou le log | « Vos droits ne permettent pas de lire ce log. » |
  | `gone` | pas de `devworkspaceId`, aucun pod, ou `404`/`400` de l'apiserver | « Le log n'est plus disponible : relancez le workspace, puis cherchez la cause. » |
  | `noClone` | le pod n'a pas de conteneur d'initialisation `project-clone` | « Ce workspace ne clone aucun projet » |

- **Deux lectures de plus** dans `relay::WorkspaceClient`, qui a désormais
  les cinq de la RFC (§5.1) et rien d'autre :
  - `list_workspace_pods(namespace, id)` : les pods portant le label
    `controller.devfile.io/devworkspace_id=<id>`. L'`id` vient du
    `status.devworkspaceId` et doit être un label DNS, sinon rien n'est lu
    (il entre dans un sélecteur). Le label est vérifié une seconde fois
    côté portail ; le pod le plus récent est choisi ;
  - `tail_init_log(namespace, pod, id, lignes)` : **ne prend aucun nom de
    conteneur** (T5). Rien n'est lu si le pod ne porte pas le label du
    workspace ou n'a pas `project-clone` parmi ses conteneurs
    d'initialisation ; un conteneur principal n'est jamais lu. Le flux est
    lu au plus 64 Kio + 1 octet (`futures::AsyncReadExt::take`), quoi que
    fasse l'apiserver de `limitBytes`.
- **Masquage et diagnostic** (`catalog_api::clone_log`, pur, cible de fuzz
  `clone_log`) :
  - `RawLog` : les octets lus, coupés à 64 Kio ; au-delà, la dernière ligne
    partielle est jetée (une moitié d'adresse échapperait au masquage). Ni
    `Debug`, ni `Display`, ni `Serialize` (T3, doctests `compile_fail`) ;
    seul `mask(lignes)` en sort quelque chose ;
  - `mask` : dans chaque mot (séparé par des blancs), tout ce qui est entre
    le premier `://` et le dernier `@` devient `***` :
    `https://user:jeton@host/repo` → `https://***@host/repo`, et
    `https://jeton@host` aussi. Trop masquer vaut mieux qu'un jeton à
    l'écran ;
  - `diagnose`, sur le texte **masqué** : `clone-volume-full` si le texte
    contient « no space left on device » (sans casse). Motifs littéraux du
    code, pas de configuration.
- **Journal** : le portail écrit « clone check requested » et rien du log ;
  `ApiError::from_kube` ne journalise que le code de l'apiserver.
- **Pages** : « Vérifier le clone » sur l'accueil (sous chaque ligne) et sur
  la fiche, **sur tout workspace qui n'est pas arrêté** ; mis en avant
  (cuivre) quand `workspace-volume` est « à surveiller ». Aucun log lu sans
  clic, aucun rafraîchissement. Seul le résultat court (phrase du
  diagnostic, refus, « aucune erreur connue ») est annoncé dans une zone
  `aria-live="polite"` ; le log suit, hors de cette zone, dans un `pre`
  atteignable au clavier, nommé par le workspace, en texte échappé par Vue
  (T6). Phrases dans `ui/src/messages.ts` (revue `accessibilite-check`).

## Configuration

Aucune clé nouvelle : `log_tail_lines` (lot 4, 1 à 1 000, défaut 200) est
désormais lu. Les 64 Kio et les 6 par minute sont des constantes du code
(RFC §7.1 T7, §4.4).

## Droits

Inchangés. La lecture se fait avec le jeton de l'utilisateur, que le RBAC de
Che autorise dans son namespace [R1]. Le compte `portal` n'a toujours aucun
droit (`chart:test`, et `workspaces.rs` vérifie qu'il ne peut pas
`get pods/log`).

## Tests : menaces et observations

| Ligne | Test |
| --- | --- |
| §6.P.3 | `portal-http/tests/clone_check.rs` (apiserver enregistreur) : log du volume plein → `read`, `clone-volume-full`, fin du log ; `clone_cluster.rs` (envtest, identité usurpée dans testkit) : la lecture des pods et du log passe le RBAC **en tant que max** ; `catalog-api` `a_full_volume_is_recognised_after_masking` ; `ClonePanel.test.ts` (phrase avant le log) |
| §6.P.8, T2 | `clone_check.rs` : `https://user:<secret>@host/repo` → `https://***@host/repo`, le secret nulle part dans la réponse ; `catalog-api` `credentials_of_an_address_are_masked` (avec et sans `:`, plusieurs par ligne, adresse cachée dans une autre) ; fuzz `clone_log` |
| §6.P.9, T7 | `clone_check.rs` : le 7ᵉ appel → `429`, aucune requête envoyée ; log de 10 Mio → au plus 64 Kio, `limitBytes=65536` et `tailLines=200` demandés ; `catalog-api` `t7_a_huge_log_is_cut_and_its_partial_line_dropped` ; `limit` `ten_per_minute_per_client_then_a_new_window` |
| T3 | `clone_check_logs.rs` (seul dans son binaire) : après trois vérifications, les logs du portail disent « clone check requested » et ne contiennent ni le secret, ni `***@`, ni une ligne du log ; doctests `compile_fail` (`RawLog`, `MaskedLog` ne se formatent pas) |
| T4 (étendu au log) | `clone_check.rs` : des `GET` seulement, vers `devworkspaces`, `pods` et `pods/<pod>/log` de `dev-ws-max` ; flag éteint ou sans session → rien n'est envoyé |
| T5 | `clone_check.rs` : `?container=tools` ignoré ; un pod d'un autre workspace renvoyé par la liste et le conteneur principal ne sont jamais lus ; pod sans `project-clone` → `noClone`, aucun log demandé ; `clone_cluster.rs` : `mobile-test` reçoit `403` sur les pods et les logs de `dev-ws-max` |
| T6 (étendu au log) | `clone_check.rs` (`<script>` renvoyé en texte) ; `ClonePanel.test.ts` (aucun élément créé) |
| §4.3 refus | `clone_cluster.rs` : un utilisateur qui peut lister ses pods mais pas lire leurs logs → `refused` ; `clone_check.rs` : `403` sur le log → `refused`, pas de pod → `gone` |
| §6.P.7 | inchangé : `workspaces.rs` (le compte `portal` ne peut pas `get pods/log`) |

**Envtest n'a pas de kubelet** : son apiserver répond un log vide (`200`)
pour un pod sans nœud. L'envtest prouve donc l'identité et le refus RBAC ;
le contenu du log (volume plein, secret, 10 Mio) est servi par un faux
apiserver (`tests/common` `log_apiserver`).

## Écarts avec la RFC

- **Fixture reconstruite, pas provoquée** : « provoquer une fois l'erreur
  sur un workspace de test et la garder comme fixture » (plan, §15.2)
  demande le cluster. `crates/catalog-api/tests/fixtures/clone-volume-full.log`
  est écrite d'après la maquette de §4.5 et le code lu en [R7] (« Encountered
  error while setting up project »). Le texte « No space left on device »
  reste une hypothèse. La fixture ne contient aucun secret : les tests
  ajoutent l'adresse à identifiant à l'exécution (gitleaks).
- **Masquage par mot**, du premier `://` au dernier `@` : plus large que
  `://nom:jeton@` (les jetons sans `:` et les adresses imbriquées sont
  masqués). Les autres formes de secret (variable affichée par un script,
  en-tête) restent visibles de leur propriétaire (risque résiduel de T2).
- **Module, pas crate** : le masquage et le diagnostic sont dans
  `catalog-api` (déjà partagé par le portail et l'opérateur, sans
  dépendance lourde) pour que la cible de fuzz ne compile pas la pile HTTP
  du portail ; la RFC les met dans `portal-dashboard`.
- **« A un pod » lu sur l'état** : le bouton est proposé sur tout workspace
  non arrêté, sans lister les pods à l'affichage (§7.5 : trois lectures par
  page). Un workspace en échec sans pod répond « plus disponible ».
- **`noClone`** : un état de plus que la RFC (pod sans conteneur de clone,
  workspace sans projet).
- **Un seul conteneur lu** : `project-clone` (la maquette ne montre que
  lui), pas tous les conteneurs d'initialisation.
- **Clé du compteur** : l'e-mail du jeton (unique par utilisateur). Une
  vérification refusée par `400` (nom invalide) n'est pas comptée.
- **Dépendance** `futures` (déjà dans l'arbre par kube, sans nouvelle
  version) ajoutée à `portal-http` pour lire le flux borné.
- **Réponses non compressées** (revue `eco-check`) : un log fait jusqu'à
  64 Kio ; la couche `CompressionLayer` n'est pas branchée dans le portail
  (avant ce lot aussi). À trancher selon ce que Traefik compresse déjà.
- **Pas de métriques** `portal_diagnostics_total` ni `portal_log_reads_total`
  (§10.1), comme les lots précédents.

## Hypothèses prises (faits « à confirmer »)

- §15.2 : texte de l'erreur « No space left on device », non observé.
- §15.4 : nom `project-clone` et label `controller.devfile.io/devworkspace_id`
  lus sur `main` du DevWorkspace Operator, version déployée non comparée.
- Un `400` de l'apiserver sur le log (pod pas encore placé, conteneur pas
  démarré) vaut « plus disponible ».

## Au réveil

1. Sur un workspace de test : remplir son volume, le redémarrer, cliquer
   « Vérifier le clone » ; garder le log réel (sans identifiant) à la place
   de `crates/catalog-api/tests/fixtures/clone-volume-full.log` et de
   `fuzz/corpus/clone_log/clone-volume-full.log`, et corriger le motif si le
   texte diffère (§15.2).
2. Observation 3 de §6.P : `clone-volume-full` et la fin du log ; dans
   l'audit de l'apiserver, un `get pods/log` au nom de **l'utilisateur**.
3. Observation 8 : un dépôt cloné avec `https://user:<jeton>@host/repo` →
   `https://***@host/repo` dans la réponse, rien dans `kubectl logs` du
   portail.
4. Observation 9 : sept clics en une minute → le septième dit « Trop de
   vérifications ».

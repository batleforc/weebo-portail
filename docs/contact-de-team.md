# Le contact d'une team (RFC 0018, pour weebo-si)

Une team déclare **une fois** qui appeler pendant un incident, par une
annotation sur **son namespace** (celui qui porte le label
`platform.weebo.io/team`), posée par weebo-si :

```yaml
metadata:
  name: team-weebo
  labels:     { platform.weebo.io/team: weebo }
  annotations:
    platform.weebo.io/contact: "https://chat.weebo.poc/channel/weebo-astreinte"
```

- **Un canal, pas une personne** : le contact est lu par tous les lecteurs
  des projets de la team, et par toute personne connectée pour un projet
  public (décision 6). Écrire un canal d'astreinte, jamais un nom ni un
  numéro personnel.
- `https://…` : le portail en fait un lien (nouvel onglet). Toute autre
  valeur est montrée **en texte** (« #weebo-astreinte sur le chat »), jamais
  comme lien (`javascript:` y compris).
- La valeur est rognée, ses caractères de contrôle et de format Unicode
  (bidi, largeur nulle) retirés, 256 caractères au plus.
- L'opérateur la recopie dans `Component.status.contact` de chaque projet
  de la team à la passe suivante (aucun appel de plus : la liste des
  namespaces porte déjà leurs annotations), et la retire quand l'annotation
  part. Une **brique** n'a pas de contact (décision 8).
- Où on la voit : la fiche du projet (« Contact », sous les faits) et
  l'onglet Exploitation, même quand cet onglet est « Réservé » : le contact
  est porté par le `Component`, que la personne lit déjà.
- CRD pas à jour (Helm n'actualise jamais `crds/`) : sans `status.contact`
  dans la CRD `Component` installée, l'opérateur ne l'écrit pas (un `error` au
  démarrage) ; appliquer `deploy/crd` puis redémarrer.
- Effacer un contact : retirer l'annotation.

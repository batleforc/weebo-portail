# Le message et les mèmes du jour

Un bandeau facultatif sur le portail : un message (280 caractères au plus) et
quelques images, montrés à toute personne connectée. Rien n'est lu dans le
cluster, aucun jeton n'est utilisé : tout vient de la configuration.

## Configuration

```toml
[features.daily]
message = "Bonne semaine à toutes et à tous"
message_by = "Max"           # facultatif : qui a écrit le message, 64 caractères au plus
memes_dir = "/run/daily-memes"

[[features.daily.memes]]
file = "chat.png"            # ^[A-Za-z0-9._-]{1,64}\.(png|jpg|jpeg|webp)$, sans point au début
alt = "Un chat devant un terminal"   # obligatoire, 200 caractères au plus
by = "team weebo"            # facultatif : qui l'a posté
```

Le portail **refuse de démarrer** si le message dépasse 280 caractères ou
son auteur (`message_by`) 64, si un nom de fichier ne suit pas le motif (`..`, `/`, point initial, autre
extension, `.gif` compris), si un `alt` est vide ou trop long, ou s'il y a
des mèmes sans `memes_dir`.

## Ce que le portail sert

- `GET /api/v1/daily` (session obligatoire, `401` sinon) :
  `{ "message": "…", "messageBy": "…", "memes": [{ "src": "/daily/memes/chat.png", "alt": "…", "by": "…" }] }`.
  Sans `[features.daily]` : `{ "message": null, "messageBy": null, "memes": [] }` (`200`), et l'UI
  masque le bandeau.
- `/daily/memes/<file>` : **seulement les fichiers listés**, une route par
  fichier, jamais le répertoire entier, et **session obligatoire** (`401`
  sinon), comme le reste du portail. Même origine, donc la CSP
  `img-src 'self' data:` ne change pas. En-têtes : `Cache-Control: private,
  max-age=86400` (aucun cache partagé ; un `304` le garde) et
  `X-Content-Type-Options: nosniff`.

## Images

- **WebP** de préférence, sinon PNG ou JPEG, **300 Kio au plus** : au
  démarrage, le portail avertit (`meme of the day missing or over 300 KiB`)
  pour chaque image absente ou plus lourde.
- **Pas d'image animée** : une animation n'aurait pas de contrôle de pause
  (RGAA 13.8, WCAG 2.2.2). Le GIF est refusé au démarrage ; un WebP animé
  ne doit pas être utilisé non plus (le portail ne peut pas le détecter).
- Un `alt` qui dit ce que montre l'image, pas « mème ».

## Chart

```yaml
portal:
  daily:
    message: "Bonne semaine"
    messageBy: Max                  # facultatif
    memesConfigMap: daily-memes     # ConfigMap existante, images en binaryData
    memes:
      - { file: chat.png, alt: "Un chat devant un terminal", by: team weebo }
```

`[features.daily]` n'est rendu que si `message` ou `memes` est rempli. La
ConfigMap est montée en lecture seule sur `/run/daily-memes` ; chaque clé de
`binaryData` est un nom de fichier. Créer la ConfigMap :

```bash
kubectl -n portal create configmap daily-memes --from-file=chat.png
```

Une ConfigMap tient au plus 1 Mio : trois images de 300 Kio y tiennent.
Le portail ne reçoit aucun droit Kubernetes de plus.

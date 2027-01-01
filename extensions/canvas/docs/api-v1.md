# L'API HTTP de `canvas`, v1

Servie sous `/ext/canvas/`, au nom de l'Acteur que le core identifie. Le JSON est en anglais. Le
code : `src/adapters/http.rs`.

- `GET /ext/canvas` : `{"extension": "canvas", "api": ["v1"]}`.
- `GET /ext/canvas/icon.svg`, `GET /ext/canvas/ui/<fichier>` : l'icône de la barre du haut, le
  bundle d'UI (`canvas.js`, `chunks/…`, `fonts/…`).

Erreurs : `{"error": <slug>, "message"}` avec `invalid` (400), `not_found` (404), `conflict` (409),
`unavailable` (503, le core ne
tient pas de Session hébergée, ou il ouvre sans la Garde de pilotage une node qui en demande une :
voir « La Garde de pilotage »), `internal` (500). Un refus de l'Hôte est celui du core : 403 `{"error": "operation_refused",
"message", "reason", "sentence"}` ; une personne lit `sentence` (la phrase de l'extension de droits,
sinon la phrase générique du core), jamais `reason`, la cause technique.

## Un Canvas

```json
{
  "id": "4f0c…", "name": "Agent cockpit",
  "project_id": "prj-…", "project_name": "pdo-extensions",
  "background": null, "scene_version": 12,
  "created_at": "2026-10-28T21:00:00.000Z", "created_by": "iam:alice",
  "updated_at": "…", "trashed_at": null, "trashed_by": null,
  "link": "#/ext/canvas/topbar/end/4f0c…",
  "rights": { "write": true, "trash": true, "restore": true, "purge": false,
              "choose_folder": false,
              "refusals": { "purge": "You can't delete canvases in Project P. Ask a Maintainer of P.",
                            "choose_folder": "…" } },
  "machine_folder_refused": null,
  "nodes": { "active": 3, "awaiting": 1 }
}
```

`project_id` : au plus un Projet, `null` sans. `rights` : ce que l'Acteur pourrait faire, demandé à
l'Hôte sans rien faire (l'UI grise le geste refusé ; le démon refuse de toute façon) ; `refusals`
donne, pour chaque droit refusé et lui seul, la phrase que lit une personne (l'infobulle du geste
grisé) ; `choose_folder` est l'action de `canvas/machine` (voir « Les Nodes de canvas »).
`machine_folder_refused` : pourquoi aucune node ne travaille dans un dossier de la machine de PDO,
comme le dit l'Hôte ; `null` quand un tel dossier peut être choisi. `nodes` : ses nodes qui tiennent une session, et celles d'entre elles qui attendent
quelqu'un.

## Les routes

| Route | Ce qu'elle fait | Opération (`canvas/canvas`) |
|---|---|---|
| `GET /v1/canvases[?project=<id>\|none]` | les Canvas actifs lisibles | `read` de chacun (un refus le cache) |
| `POST /v1/canvases` `{name, project_id?}` | crée (201) | `create`, dans le Projet donné |
| `GET /v1/canvases/{id}` | un Canvas, de la Corbeille compris | `read` |
| `PATCH /v1/canvases/{id}` `{name}` | renomme | `update` |
| `PUT /v1/canvases/{id}/project` `{project_id}` | rattache, change de Projet, détache (`null`) | `attach`, dans l'ancien et le nouveau Projet |
| `POST /v1/canvases/{id}/trash` | met à la Corbeille (409 s'il y est), après avoir terminé ses nodes actives | `trash` |
| `POST /v1/canvases/{id}/restore` | restaure (409 hors Corbeille) | `restore` |
| `DELETE /v1/canvases/{id}` | supprime pour de bon, depuis la Corbeille (204 ; 409 sinon) ; les sessions de ses nodes sont oubliées | `delete` (Droit de suppression) |
| `GET /v1/trash[?project=…]` | la Corbeille lisible, la plus récente d'abord | `read` |
| `GET /v1/rights[?project=<id>]` | `{"create": bool, "refusals": {"create"?: <phrase>}}` dans ce Projet, ou hors Projet | `create`, demandée sans rien faire |
| `GET /v1/canvases/{id}/scene[?deleted=true]` | la scène : `{canvas_id, scene_version, background, elements, files, render_version}` | `read` |
| `POST /v1/canvases/{id}/scene` `{elements, background?}` | enregistre des Éléments (409 en Corbeille) : `{applied, scene_version, stale}` ; termine et oublie la session de la node dont il supprime le dernier Élément | `update` ; la Garde de pilotage de chaque node dont il supprime ou ajoute un Élément |
| `PUT /v1/canvases/{id}/files/{file}` | une image, corps brut, `Content-Type: image/*` (201 neuve, 200 déjà là) | `update` |
| `GET /v1/canvases/{id}/files/{file}` | ses octets, avec son type | `read` |
| `PUT /v1/canvases/{id}/render` `{scene_version, x, y, svg}` | l'Image d'une version de scène (409 en Corbeille, ou pour une version que la scène n'a pas eue) : `{kept, scene_version}` | `update` |
| `GET /v1/canvases/{id}/render` | ce que le démon tient de l'Image (404 sans) | `read` |
| `GET /v1/canvases/{id}/view[?zone=x,y,w,h]` | le PNG du Canvas, ou d'une zone agrandie (400 hors bornes) | `read` |
| `GET /v1/canvases/{id}/export?format=png\|svg\|excalidraw` | le Canvas en fichier, en pièce jointe | `read` |
| `GET /v1/canvases/{id}/live` | la WebSocket du Canvas ouvert (voir « En direct ») ; 403, 404, ou 409 en Corbeille, avant l'upgrade | `read`, et `update` pour dessiner |
| `GET /v1/events` | la WebSocket des changements des Canvas lisibles (voir « En direct ») | `read` de chacun |
| `GET /v1/canvases/{id}/nodes` | ses nodes, la plus ancienne d'abord | `read` |
| `POST /v1/canvases/{id}/nodes` `{name?, folder?, repository?, branch?, no_repository?, harness?, model?, effort?, prompt?}` | pose une node, non démarrée (201) | `update` ; `canvas/machine` × `choose_folder` avec `folder` |
| `GET /v1/nodes/{id}` | une node | `read` de son Canvas |
| `PATCH /v1/nodes/{id}` `{name?, folder?, repository?, branch?, no_repository?, harness?, model?, effort?, prompt?}` | renomme, configure (appliqué à la prochaine relance), change où elle travaille tant qu'elle n'a pas démarré (409 après) | `update` ; `choose_folder` pour un dossier ; sa Garde de pilotage pour un nouveau nom ou une configuration |
| `POST /v1/nodes/{id}/start` `{…le formulaire, facultatif}` | applique le formulaire, puis démarre la node, aussitôt ou dès qu'une place se libère (409 si elle tourne ; relance une node terminée) | `update`, et l'action de `canvas/machine` qu'elle demande |
| `POST /v1/nodes/{id}/terminate` | termine sa session : elle reste, terminée (409 non démarrée) | `update`, et sa Garde de pilotage |
| `POST /v1/nodes/{id}/relaunch` | relance une node terminée (409 sinon) ; une session ouverte sans la Garde de pilotage que la node demande est oubliée puis rouverte, gardée, comme une session `outdated` | `update`, et l'action de `canvas/machine` qu'elle demande |
| `POST /v1/nodes/{id}/resume` `{answer?}` | reprend une node mise de côté, avec la réponse donnée à son agent (409 si elle ne l'est pas) | `update`, et sa Garde de pilotage |
| `POST /v1/nodes/{id}/copy` `{canvas_id}` | pose sur `canvas_id` une copie de la node, non démarrée (201) | `read` de son Canvas ; sur `canvas_id`, comme la pose |
| `GET /v1/caller/node` | la node d'où vient l'appel (son agent), 404 d'ailleurs ; `?cwd=` : le dossier de l'appel | `read` de son Canvas |
| `GET /v1/counter` | le compteur de l'icône « Canvas » pour l'appelant (`PageCounter` du core) | aucune |
| `GET /v1/send-targets` | les nodes qui tournent des Canvas actifs lisibles, chacune avec `canvas_name` (voir « Envoyer à la node ») | `read` de chaque Canvas, et la Garde de pilotage de chaque node (un refus la cache) |
| `POST /v1/nodes/{id}/send[?name=<nom>]` | une image, corps brut : gardée, une ligne qui la donne déposée dans l'invite de la node, non soumise : `{file, path, node}` | `read` de son Canvas, et sa Garde de pilotage ; le core demande `session` × `type` |
| `GET /v1/nodes/{id}/images/{file}` | les octets d'une image envoyée à la node (404 sans) | `read` de son Canvas, et sa Garde de pilotage |

Les Opérations portent le Projet du Canvas (aucun : hors Projet, le Rôle d'instance décide).

### La Garde de pilotage

Une node qui demande `canvas/machine` ouvre sa Session hébergée avec cette action nommée pour Garde
de pilotage (`OpenSession::guarded_by` du core) : dans un dossier choisi, `choose_folder` ; dans le dossier par
défaut, dans la copie d'un dépôt ou dans un dossier vide, aucune. Le core demande la garde avant tout geste qui pilote le terminal (l'ouvrir par
`/sessions/<id>/pty`, prendre la main, y écrire, le reconfigurer, le relancer) : qui ne la passe pas
n'en voit rien, pas même en lecture seule. Le core la
demande aussi pour terminer la session, par l'Hôte comme par `/sessions/<id>/terminate`. Canvas
demande la même garde pour ses propres gestes sur la node : terminer, la terminer avec son Canvas
(refusée, la node continue et le Canvas reste hors de la Corbeille), effacer son Élément de la
scène ou en poser un de plus (quel que soit son état : la sauvegarde entière est refusée, 403, rien
n'en est gardé ; seule compte une copie qui l'emporte sur celle de la scène), faire revenir son
Élément effacé (sans la garde, la sauvegarde passe mais le démon efface à nouveau l'Élément, une
version au-dessus de la copie envoyée, et rend cette copie dans `stale` : elle l'emporte dans chaque
navigateur), la renommer, la configurer,
la reprendre, lui envoyer une image ou en lire une (et la liste des cibles la cache).

- Un core plus ancien que la garde ouvre la session sans elle : canvas la termine aussitôt et
  répond 503 `unavailable` (« update PDO »), jamais une session que tout lecteur piloterait.
- Une session ouverte sans garde avant cette version la garde à vie, relances comprises : à sa
  relance (ou à Start sur la node terminée), canvas l'oublie (`forget_session`) puis la rouvre,
  gardée. Un Agent y perd la reprise de sa conversation ; si la réouverture échoue, la node redevient non démarrée et se démarre plus tard. Une session encore vivante reste
  sans garde jusqu'à ce qu'on la termine. Il en va de même d'une session dont la garde ne suit plus
  la node : le Canvas a changé de Projet depuis son ouverture.
- Mettre le Canvas à la Corbeille demande la garde de chacune de ses nodes actives : une seule
  refusée, aucune n'est terminée.
- Le core ne garde pas la lecture des métadonnées de la session (`/sessions/<id>/hosted`, son
  journal) : la garde cache le terminal, pas la session.

## Les Nodes de canvas

Une node (ADR-0014) est un agent posé sur un Canvas. Le démon la crée à la pose,
non démarrée ; la scène la montre par un Élément `embeddable` dont le lien est
`pdo-canvas-node:<id>`. Démarrer ouvre sa **Session hébergée** par l'Hôte du core, sous la clé
`<id>` de la node, au nom de l'Acteur qui démarre, dans le Projet du Canvas : un agent (son
harnais, son modèle, son effort, son prompt initial ; vides, ceux de l'instance), que le core
exécute comme un Run.

```json
{
  "id": "9b1e…", "canvas_id": "4f0c…", "kind": "agent", "name": "Infra",
  "folder": null, "repository": null, "branch": "main", "no_repository": false,
  "place": { "kind": "copy", "repository": null, "branch": "main" },
  "config": { "harness": null, "model": "opus", "effort": "high", "prompt": "Check the drift" },
  "state": "awaiting_user",
  "session": { "id": "pdo-…-__session__-iter-1", "run_id": "…", "cwd": null, "started_by": { … },
               "end_reason": null, "wait_message": "Apply the plan?", "waiting": null,
               "set_aside": null, "outdated": false, "stopped_by_update": false, "terminal_zoom": 100,
               "started_at": "…", "updated_at": "…" },
  "link": "pdo-canvas-node:9b1e…",
  "created_at": "…", "created_by": "iam:alice", "updated_at": "…"
}
```

- `state` : `not_started`, puis celui de sa session (`starting`, `running`, `awaiting_user`,
  `ended`), lu au core à chaque lecture. `session.id` ouvre son terminal (`/sessions/<id>/pty` du
  core).
- `place` : où elle travaille, ou travaillerait à son prochain démarrage. `folder`, un dossier de la
  machine de PDO (`path`, `null` pour celui par défaut : le dépôt principal du Projet du Canvas,
  sinon le home) ; `copy`, sa propre copie d'un dépôt du Projet (`repository`, `null` pour le
  principal), sur une branche neuve tirée de `branch` (`null` pour celle par défaut) ; `empty`, un
  dossier vide à elle. L'Hôte décide : tant qu'il laisse choisir un dossier, `folder`, sauf si la
  node demande une copie ; sinon `copy`, ou `empty` sans Projet ni dépôt.
- `folder` (chemin absolu) demande `canvas/machine` × `choose_folder` ; 409 quand l'Hôte n'en laisse
  choisir aucun, avec sa raison, et aucune réponse ne donne alors de chemin. `repository`, `branch`
  et `no_repository` choisissent la copie ; le dernier choix entre dossier et copie l'emporte. Rien
  de cela ne change une fois la node démarrée.
- `config` : celle du formulaire jusqu'au démarrage, puis celle que tient le core ; une
  modification s'applique à la prochaine relance.
- Sans place libre, la node démarre plus tard, seule : `state` est `starting` et `session.waiting`
  en donne la raison (`{reason, remedy?}`). `terminate` annule l'attente. Son rang et sa préparation
  se lisent sur son Run (`GET /runs/<run_id>` du core : `queue_rank`, `preparation`).
- `session.set_aside` : mise de côté pendant qu'elle attendait quelqu'un, elle a rendu sa place et
  garde sa conversation ; `phase` vaut `set_aside`, puis `waiting` (sa reprise attend une place) et
  `resuming`. `resume` la reprend ; `answer` est gardée et donnée à son agent à son retour.
- Terminer garde la node, terminée ; la relancer reprend la conversation de son agent quand son
  harnais le peut, au nom de qui relance. `session.outdated` : la relance ouvre plutôt une nouvelle
  conversation, avec le même nom, la même configuration et le même prompt, là où l'Hôte place
  maintenant la node ; `session.stopped_by_update` : c'est la mise à jour qui l'a terminée.
- Fermer le navigateur ou redémarrer le démon ne termine aucune node : le core tient ses sessions. La mise à jour depuis une
  version où une node n'était pas un Run les termine, une fois.
- `session.started_at` : l'ouverture de sa session, d'où la durée qu'affichent les confirmations.
- Supprimer l'Élément d'une node (un `POST …/scene` qui marque `isDeleted` un Élément jusque-là
  affiché) termine sa session et la fait oublier au core (son Run, ses Artefacts live, les images
  envoyées), au nom de qui enregistre, si plus aucun Élément de la scène ne la
  montre ; l'UI le confirme avant. Modifier un Élément déjà supprimé ne termine rien. Restaurer
  l'Élément (Ctrl+Z) rend la node non démarrée, avec son nom, sa configuration et son prompt. Supprimer l'Élément d'une node dont on ne
  passe pas la Garde de pilotage refuse tout l'enregistrement (403) ; l'UI remet l'Élément et dit
  le refus.
- Mettre un Canvas à la Corbeille termine ses nodes actives ; le restaurer les rend terminées. Si
  le core refuse d'en terminer une, le Canvas reste actif et la réponse porte ce refus.
- Copier une node (`…/copy`) pose une node neuve, non démarrée, au même endroit et de la même
  configuration (celle de sa session si elle a démarré), nommée « <nom> (copy) » ;
  jamais une seconde session. L'UI la pose à chaque Élément collé ou dupliqué qui montre une node.
- Les Terminaux d'avant ont été retirés des dessins à la mise à jour : leur Élément est marqué
  supprimé. Un enregistrement qui en remet un l'efface à nouveau et le rend dans `stale`.

**Le compteur de l'icône** (`GET /v1/counter`, déclaré au core par `with_counter`) : les nodes
actives (`starting`, `running`, `awaiting_user`) que l'appelant a démarrées ou relancées,
`accent` dès que l'une attend quelqu'un. Sans extension d'identité (l'appelant est l'opérateur
local), toutes les nodes actives. Le core le relit à chaque événement de `canvas` et de ses
Sessions hébergées.

```json
{ "count": 2, "accent": true, "detail": "2 active nodes you started, 1 awaiting you" }
```

**`canvas/machine`** : la seconde Ressource de `canvas` au catalogue, ce qu'une node atteint de la
machine du démon au-delà du dossier par défaut, avec une action nommée, `choose_folder` (un dossier hors
du dossier par défaut). Une
extension de droits la règle sur cette Ressource ; `iam` la donne par défaut au Maintainer et à
l'Administrateur, pas au Developer.

Le préambule d'une Session hébergée de `canvas` (`session_preamble`) dit à l'agent ce qu'est une
Node de canvas, où il travaille, comment voir son Canvas (`pdo ext canvas view`, `--zone`, et
`--out -` quand il n'est pas sur la machine de PDO), où publier ses Artefacts live
(`$PDO_LIVE_DIR`) et comment poser une question (le dialogue de son harnais déclare l'attente) ; son environnement (`session_env`) porte `PDO_CANVAS_NODE` et
`PDO_CANVAS_ID`. `GET /v1/caller/node` reconnaît la node d'un appel quand l'extension d'identité
nomme son Acteur `<utilisateur>@<id de la session>` (`iam`) ; sinon, à `?cwd=`, le dossier de
l'appel, quand il est dans la copie ou le dossier vide de la node (la CLI le donne). `cwd` désigne
la node et n'ajoute aucun Droit : l'Acteur de l'appel doit pouvoir lire son Canvas. Le préambule
donne aussi l'id du Canvas.

## Envoyer à la node

`GET /v1/send-targets` : les nodes dont la session tourne (`running`, `awaiting_user` sans être
mise de côté : le core n'écrit que dans celles-là) des Canvas actifs que l'Acteur peut lire, Canvas par Canvas (le plus
ancien d'abord), chacune comme `GET /v1/nodes/{id}` la rend, plus `canvas_name`. L'UI met celles
du Canvas ouvert en tête.

`POST /v1/nodes/{id}/send` : le corps est l'image, brute (PNG, JPEG, GIF ou WebP, reconnue à ses
premiers octets ; 32 Mo au plus). Le démon la garde dans le dossier de données de l'extension
(`sends/<id de la node>/<nom>-<12 hex>.<ext>`, `nom` tiré de `?name=`, `image` sans), hors de tout dépôt, puis
dépose dans l'invite de la node, par `type_in_session` de l'Hôte (sans Entrée), une ligne suivie
d'une espace. Pour une node dans un dossier de la machine de PDO, c'est son chemin absolu, entre apostrophes s'il contient autre chose que des
caractères simples (comme un terminal écrit un fichier qu'on y dépose) ; pour toute autre, la
commande qui écrit l'image là où l'agent travaille (``[image: `pdo ext canvas image <file> --node
<id> > /tmp/<file>`]``), et `path` est `null`. Réponse : `{file, path, node}`.

- 400 : pas une image ; 404 : node inconnue ; 409 : la node n'a pas démarré,
  est mise de côté ou terminée, son Canvas est à la Corbeille, ou le core n'a pas pu écrire.
- 403 : l'Acteur ne lit pas le Canvas de la node, ou le core refuse `session` × `type` (le Droit
  d'écrire dans la session). Refusé, rien n'est déposé et le fichier est supprimé.
- Un envoi ne change pas le Canvas : ni événement de `canvas` ni `operation_applied`.

## La scène

`elements` : les Éléments d'Excalidraw, en JSON, tels qu'il les écrit, du plus bas au plus haut
(son `index` fractionnaire). Chacun porte au moins `id`, `version` et `versionNonce`. À
l'enregistrement, chaque Élément remplace celui du démon s'il est plus récent : la `version` la
plus haute gagne, à égalité le `versionNonce` le plus bas (ADR-0011). Un Élément supprimé
(`isDeleted`) est gardé : une copie plus ancienne ne le fait pas revenir ; `?deleted=true` le rend
aussi. Un Élément illisible refuse tout l'enregistrement (400). Une `version` au-delà de 2^53 - 1
(le plus grand entier qu'un navigateur compte exactement, `Number.MAX_SAFE_INTEGER`) est ramenée à
cette borne ; à la borne, aucune copie ne peut monter plus haut, donc toute copie différente de
celle du démon l'emporte (le dernier enregistrement gagne) et personne ne peut figer un Élément.
`scene_version` monte quand un enregistrement change quelque chose.

`stale` : les copies du démon qui ont battu des Éléments envoyés (même version et nonce plus bas,
ou version plus haute) ; l'envoyeur les prend à la place des siennes pour converger. Un
navigateur ouvert en direct met sa session dans l'en-tête `X-Canvas-Session` : le relais ne lui
renvoie pas ce qu'il vient d'envoyer.

`files` : `[{id, mime_type, created}]`, les images du Canvas, chacune lue par
`GET …/files/{id}`. Une image est enregistrée une fois et ne change plus sous son id ; 25 Mo au
plus, `image/*` seulement.

## En direct

`GET /v1/canvases/{id}/live` : une WebSocket par Canvas ouvert (ADR-0011), des messages texte JSON.
Le démon tient une salle par Canvas ouvert ; le dessin passe toujours par `POST …/scene`, jamais
par la WebSocket.

Du démon au navigateur :

| `type` | Champs | Quand |
|---|---|---|
| `welcome` | `session`, `read_only`, `sentence` | à l'ouverture : la session à mettre dans `X-Canvas-Session`, et pourquoi le navigateur ne dessine pas, en phrase pour une personne (`null` s'il dessine) |
| `scene` | ceux de `GET …/scene?deleted=true` | en réponse à `sync`, si la scène a bougé depuis la version donnée |
| `elements` | `scene_version`, `elements`, `background` | après chaque enregistrement d'un autre qui change la scène : les Éléments gardés, et le fond s'il a changé (`null` sinon) |
| `presence` | `session`, `actor`, `name`, `avatar_url`, `read_only`, `pointer` (`{x, y, tool}` ou `null`), `button`, `selected` | pour chaque autre présent : à l'arrivée de l'un ou de l'autre, puis à chaque changement de son pointeur ou de sa sélection |
| `left` | `session` | un autre présent est parti |
| `node` | `node` (une node, comme `GET /v1/nodes/{id}`) | à chaque changement d'une node du Canvas, à tous les présents (son auteur compris) : posée, démarrée, renommée, configurée, en attente, mise de côté, terminée, relancée, oubliée |

Changement de cette version : `welcome` porte `sentence` (la phrase du refus pour une personne) à la place de `reason` (la cause technique), retiré.

Mettre le Canvas à la Corbeille ferme ses WebSockets. La session est aléatoire ; le relais ne
saute une session donnée par `X-Canvas-Session` que si elle est celle de l'Acteur qui enregistre.

Le nom vient du core (le `display_name` de l'Acteur, à défaut son nom stocké) : un présent ne peut
pas se faire passer pour un autre. La présence n'est jamais enregistrée.

Du navigateur au démon : `{"type": "sync", "scene_version"}` (`null` : il ne la connaît pas),
`{"type": "pointer", "x", "y", "tool", "button"}`, `{"type": "selection", "ids"}`.

`GET /v1/events` : `{"type": <name>, "canvas_id"}` pour chaque événement de Canvas ou de node
ci-dessous (`scene_saved` excepté), à qui peut lire le Canvas ; `{"type": "resync"}` à un abonné trop lent,
qui en a manqué : il relit les listes.

## L'Image d'un Canvas

Le navigateur qui enregistre une nouvelle version de scène exporte son SVG un instant après
(`exportToSvg` d'Excalidraw, thème clair, échelle 1, sans ses polices : les inclure demande de les
découper à chaque enregistrement) et l'envoie avec la version
qu'il montre et son coin haut gauche dans le Canvas (`x`, `y` : les bornes des Éléments, moins la
marge). Le démon en lit la taille : avec `x` et `y`, ce sont les **bornes** de l'Image, en
coordonnées du Canvas. Il garde l'Image de la version la plus haute (`kept: false` pour une plus
ancienne) ; 64 Mo au plus (les images y sont incluses). L'Image n'est pas un changement de la
scène : ni événement ni `operation_applied`.

```json
{
  "canvas_id": "4f0c…", "scene_version": 12, "canvas_scene_version": 12, "stale": false,
  "bounds": { "x": -100, "y": 50, "width": 420, "height": 180 },
  "rendered_at": "…", "rendered_by": "iam:alice"
}
```

`stale` : la scène a changé depuis, sans qu'un navigateur ait encore dessiné l'Image. La scène dit
aussi la version de son Image (`render_version`, `null` sans) : un navigateur qui peut dessiner et
l'ouvre en retard envoie l'Image de la version qu'il charge.

`view` rastérise l'Image (`resvg`, avec les polices d'Excalidraw du bundle, sous OFL) sur la couleur
de fond du Canvas : tout le Canvas, agrandi jusqu'à 2 fois, 2048 px au plus de long ; ou la `zone`
(`x,y,w,h` en coordonnées du Canvas, qui doit toucher les bornes), agrandie jusqu'à 2048 px de
long, 8 fois au plus. Le PNG porte en en-têtes ce qu'il montre, chaque rectangle en `x,y,w,h` :

| En-tête | Valeur |
|---|---|
| `X-Canvas-Bounds` | les bornes de l'Image |
| `X-Canvas-Area` | ce que montre le PNG : les bornes, ou la zone |
| `X-Canvas-Pixels` | la taille du PNG, `w,h` en pixels |
| `X-Canvas-Scale` | pixels par unité du Canvas |
| `X-Canvas-Scene-Version` | la version de scène de l'Image |
| `X-Canvas-Current-Version` | la version de scène actuelle |

`export` : `png` (le PNG de `view`), `svg` (le SVG de l'Image, avec les fichiers WOFF2 des polices
d'Excalidraw que ses textes nomment, chacun avec son `unicode-range`), `excalidraw` (le fichier
qu'Excalidraw ouvre : `{type: "excalidraw", version: 2, source, elements, appState, files}`, les
Éléments non supprimés et leurs images en `data:`). Nommé d'après le Canvas
(`Content-Disposition`), jamais servi comme une page.

## Les événements

Après chaque mutation réussie, `canvas` publie sur `/ws` (enveloppe `extension_event` du core),
gardé par la lecture du Canvas, puis l'`operation_applied` :

| `name` | `payload` |
|---|---|
| `canvas_created`, `canvas_changed`, `canvas_trashed`, `canvas_restored`, `canvas_purged` | `{"canvas": <Canvas, sans rights ni link>}` |
| `scene_saved` | `{"canvas_id", "scene_version"}` |
| `node_created`, `node_changed` | `{"node": <Node>}` |

Un enregistrement qui ne change rien ne publie rien.

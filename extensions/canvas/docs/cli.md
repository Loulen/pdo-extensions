# La CLI de `canvas`

`pdo ext canvas <commande> …` : un relais de l'API `/ext/canvas/v1`, appelée dans le démon au nom
de l'Acteur de l'invocation (`agent:<run>/<node>` depuis une session de node, l'Opérateur local
sinon). Sortie texte par défaut, le JSON de l'API avec `--json` (avec `link`, le lien profond du
Canvas). Le code : `src/adapters/cli.rs`.

```text
pdo ext canvas list [--trash] [--project <project-id> | --no-project] [--json]
pdo ext canvas create <name> [--project <project-id>] [--json]
pdo ext canvas rename <canvas> <new name> [--json]
pdo ext canvas attach <canvas> (<project-id> | --none) [--json]
pdo ext canvas delete <canvas> [--json]
pdo ext canvas restore <canvas> [--json]
pdo ext canvas purge <canvas> [--json]
pdo ext canvas view [<canvas>] [--zone x,y,w,h] [--out <file.png>] [--json]
pdo ext canvas export <canvas> --format png|svg|excalidraw [--out <path> | --out -] [--json]
pdo ext canvas node list [<canvas>] [--json]
pdo ext canvas node create <canvas> [--kind agent|terminal] [--name <name>] [--folder <path>]
      [--harness <h>] [--model <m>] [--effort <e>] [--prompt <text> | --prompt -] [--start] [--json]
pdo ext canvas node start <node> [--canvas <canvas>] [--json]
pdo ext canvas node terminate <node> [--canvas <canvas>] [--json]
pdo ext canvas node relaunch <node> [--canvas <canvas>] [--json]
pdo ext canvas node configure <node> [--canvas <canvas>] [--name <name>] [--harness <h>]
      [--model <m>] [--effort <e>] [--prompt <text> | --prompt -] [--json]
pdo ext canvas send <node> <image> [--canvas <canvas>] [--json]
pdo ext canvas help
```

`<canvas>` : l'id d'un Canvas, ou son nom exact. `delete`, `rename`, `attach`, `view` et `export`
cherchent parmi les Canvas actifs, `restore` et `purge` dans la Corbeille ; deux Canvas du même nom demandent l'id.

`list` écrit une ligne par Canvas : son nom, son Projet (« No project » sans), son id ; avec
`--trash`, qui l'a supprimé et quand.

`delete` termine les nodes actives du Canvas et les nomme (« Terminated its active nodes: … ») ;
`restore` les rend terminées, relançables.

## Voir et exporter un Canvas

`view` écrit le PNG de l'Image du Canvas (CONTEXT.md : la dernière version de scène qu'un navigateur
a dessinée) et donne ses **bornes**, en coordonnées du Canvas. Le navigateur dessine l'Image au repos,
environ 5 s après la dernière modification, et quand on quitte le Canvas (ADR-0013) : pendant que
quelqu'un écrit, elle peut avoir quelques secondes de retard sur la scène.



```text
$ pdo ext canvas view Funnel
Image: ~/.pdo/extensions/canvas/views/4f0c….png (840x360 px)
Canvas "Funnel", bounds -100,50,420,180 (x,y,w,h in canvas coordinates)
$ pdo ext canvas view Funnel --zone -70,100,220,40
Image: ~/.pdo/extensions/canvas/views/4f0c…-zone--70_100_220_40.png (1760x320 px)
Canvas "Funnel", bounds -100,50,420,180 (x,y,w,h in canvas coordinates)
Zone -70,100,220,40, enlarged 8x
```

Le PNG va dans le dossier de données de l'extension (`views/`, un fichier par Canvas et par zone,
remplacé à chaque `view`), hors du dépôt de qui l'appelle ; `--out` l'écrit ailleurs (un fichier
ou un dossier), depuis le dossier courant. Une zone qui ne touche pas les bornes est refusée (code 2) ; un Canvas qu'aucun
navigateur n'a encore dessiné aussi (code 4 : l'ouvrir une fois dans la page). Quand la scène a
changé sans être redessinée, une ligne `Note:` le dit (`stale` en `--json`). `--json` :
`{path, canvas_id, name, bounds, area, zone, scale, width, height, scene_version,
canvas_scene_version, stale}`.

`export --format png|svg|excalidraw` écrit le fichier dans le dossier courant, nommé d'après le
Canvas (`Funnel.png`) ; `--out` donne un dossier ou un fichier, `--out -` écrit les octets sur la
sortie standard. Un `.excalidraw` s'ouvre dans un Canvas par le menu d'Excalidraw (Open), qui en
recrée les Éléments et les images.

`view` sans Canvas, depuis une Node de canvas (son agent ou son terminal), rend le Canvas de cette
node : le démon la reconnaît à l'Acteur de l'appel quand l'extension d'identité nomme l'agent d'une
Session hébergée par sa session (`iam`). D'ailleurs, il demande le Canvas (code 4).

## Les nodes

`node create` pose une node sur un Canvas, non démarrée, comme l'outil Agent ou Terminal de la
page ; `--start` la démarre aussitôt. Sans `--name`, elle s'appelle « Agent N » ou « Terminal
N » ; sans `--folder`, elle travaille dans le dossier par défaut (le dépôt principal du Projet du
Canvas, sinon le home). `--prompt -` lit le prompt initial sur l'entrée standard. Un Terminal et un
dossier choisi demandent `canvas/machine` (code 3 sinon) ; un Cap de sessions plein refuse le
démarrage et la relance tout de suite (code 4, avec le message du core).

```text
$ pdo ext canvas node create Cockpit --name Infra --model opus --start
Started agent "Infra": running
Folder: /code/infra
Node: 9b1e…
Canvas: "Cockpit"
$ pdo ext canvas node list Cockpit
Infra  agent  running  9b1e…
```

`<node>` : l'id d'une node, ou son nom exact parmi celles des Canvas lisibles (`--canvas` réduit la
recherche à un Canvas ; deux nodes du même nom demandent l'id). `terminate` la garde, terminée ;
`relaunch` reprend la conversation d'un agent quand son harnais le peut, ouvre un shell neuf pour
un Terminal ; `configure` change son nom ou sa configuration, appliquée à la prochaine relance.
`--json` : la node, comme l'API la rend (`docs/api-v1.md`).

## Envoyer une image à une node

`send` dépose une image (PNG, JPEG, GIF ou WebP) dans l'invite d'une node Agent qui tourne, comme
« Send to node… » du navigateur : l'image est copiée dans le dossier de données de l'extension
(`sends/`, un fichier par envoi) et une ligne qui en donne le chemin absolu attend dans l'invite,
**non soumise**. On complète la consigne dans le terminal de la node et on valide. `<image>` se lit
depuis le dossier courant.

```text
$ pdo ext canvas send Infra ./tasks.png
Dropped /home/ada/.pdo/extensions/canvas/sends/tasks-1a2b3c4d5e6f.png into the prompt of "Infra", not submitted
Node: 9b1e…
```

Une node non démarrée ou terminée, ou d'un Canvas à la Corbeille, refuse (code 4) ; un Terminal,
un fichier qui n'est pas une image ou de plus de 32 Mo aussi (code 2) ; le core refuse d'écrire dans la session de qui n'en a pas le Droit (code 3,
rien n'est déposé). `--json` : `{path, node}`.

## Codes de sortie

| Code | Sens |
|---|---|
| 0 | succès |
| 1 | erreur interne (le core rend aussi 1 quand le démon est injoignable) |
| 2 | commande, argument ou valeur invalide ; nom ambigu |
| 3 | l'Hôte a refusé l'Opération (Droits) : rien n'a été écrit ; stderr dit `canvas: <phrase> (<cause>)`, la phrase du refus pour une personne, puis sa cause technique entre parenthèses |
| 4 | introuvable, ou en conflit avec l'état (un Canvas déjà à la Corbeille, une node qui tourne déjà, un Cap de sessions plein) |

## Geste de l'UI -> commande

| Geste | Commande |
|---|---|
| La barre latérale, groupée par Projet | `list` (`--project`, `--no-project`) |
| « + », New canvas | `create <name> [--project <id>]` |
| ⋯ › Rename | `rename <canvas> <name>` |
| ⋯ › Project | `attach <canvas> <project-id>`, `attach <canvas> --none` |
| ⋯ › Copy link | `--json` de n'importe quelle commande : `link` |
| ⋯ › Move to trash (ses nodes actives listées, puis terminées) | `delete <canvas>` |
| Corbeille | `list --trash` |
| Corbeille › Restore | `restore <canvas>` |
| Corbeille › Delete forever | `purge <canvas>` |
| Menu › Export, Save as image | `export <canvas> --format excalidraw\|png\|svg` |
| Outil Agent ou Terminal, puis un clic | `node create <canvas> [--kind terminal]` |
| Formulaire de la node › Start | `node start <node>` (ou `node create … --start`) |
| Header › Terminate | `node terminate <node>` |
| Header › Relaunch | `node relaunch <node>` |
| Header › double-clic sur le nom | `node configure <node> --name <name>` |
| Clic droit › Send to node… | `send <node> <image>` |

Dessiner reste un geste de l'UI, comme copier-coller ou dupliquer une node (`POST
/v1/nodes/{id}/copy`, voir `api-v1.md`) et supprimer son Élément : la CLI ne modifie pas la scène
(une node posée par la CLI n'a pas d'Élément tant qu'aucun navigateur ne l'a placée). Ouvrir un
`.excalidraw` aussi (Menu › Open).

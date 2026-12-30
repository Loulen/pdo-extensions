# Canvas : une Node de canvas est une Session hébergée par le core, hors de tout Run

> Statut : remplacé par ADR-0014 (la node est un Run de session, le Terminal disparaît) ; accepted du
> 2026-10-28 au 2026-12-30.

Une Node de canvas est un agent (ou un shell) qu'on pose sur un Canvas et qui vit tant qu'on ne
l'arrête pas : pas de start ni d'end, pas d'entrée ni de sortie, un dossier de travail qui peut
être hors de tout dépôt, et rien dans la liste des Runs. Le Run du core est l'exécution d'un
Pipeline entre un start et un end, dans les worktrees d'au moins un dépôt. Nous avons décidé
qu'une Node de canvas **n'est pas un Node de Run** : c'est une **Session hébergée**, un seam
générique du core par lequel une extension fait ouvrir, tenir, relancer et arrêter une session
d'agent ou un shell, hors Run, dans un dossier donné, avec les Droits de qui l'a démarrée
(ADR-0009). Le core tient déjà une session hors Run, l'Assistant de bibliothèque ; le seam
généralise ce cas.

Le terminal partagé et les briques du détail de session (en-tête, gestes, configuration, Zoom
du terminal, Artefacts live) viennent du core, exportés par `@pdo/extension-ui` (ADR-0091 du
core) ; l'extension compose leur mise en page. Elle ne les recode pas : le protocole du terminal partagé (Poste, Pilote, Prise de main) évolue avec le
core, et une copie hors contrat casse à chaque montée.

### Amendement (2026-12-18) : une node qui demande `canvas/machine` est ouverte gardée

Avec les Droits de qui l'a démarrée, une session se pilote par l'adresse de son terminal
(`/sessions/<id>/pty`) sous les seules Opérations `session` du core, qu'un Developer tient : il
pilotait le Terminal d'un Maintainer qu'il n'a pas le droit d'ouvrir. Canvas ouvre donc chaque
Terminal, et chaque node dans un dossier choisi, avec pour Garde de pilotage du core l'action
nommée de `canvas/machine` que sa pose demande (`open_terminal`, `choose_folder`), dans les Projets
du Canvas ; le core la demande aussi pour terminer la session. Canvas demande la même garde à ses
propres gestes sur la node, son nom, l'effacement de son Élément et l'ajout d'un autre compris : une node de Maintainer
est à qui peut l'ouvrir. Un core qui perd la garde est
refusé (la session ouverte est terminée, 503), et une session ouverte sans garde avant est rouverte
gardée à sa relance (`docs/api-v1.md`, « La Garde de pilotage »). La garde est figée à l'ouverture :
un Canvas déplacé vers un autre Projet garde les Projets d'avant jusqu'à la prochaine ouverture.

## Alternatives écartées

- **Un Run par Node de canvas** (pipeline à un seul node interactif, `Host::create_run`) : dans
  le contrat, mais il exige un dépôt, un start et un end, et remplit la liste des Runs ; masquer
  ces Runs ou les créer sans dépôt sont autant d'exceptions au Run.
- **Un « Run de Canvas »** (un Run par Canvas, des nodes à la demande ajoutées à chaud) : quatre
  exceptions au modèle du Run (sans dépôt, pipeline sans start ni end, dossier propre à chaque
  node, masqué de la liste), chacune touchant tout ce qui lit un Run (Stats, coût, Review),
  et un worktree partagé entre des nodes sans rapport.

## Conséquences

- Les Nodes de canvas ne comptent ni dans les Stats ni dans le coût des Runs, et n'ont ni
  worktree, ni outputs, ni Tâches citées ; elles n'ont pas de skills (le core n'écrit jamais
  dans leur dossier), et le Cap de sessions concurrentes les compte.

# Canvas : une Node de canvas est un Run de session, et le Terminal disparaît

> Statut : draft (grilling du 2026-12-30, CORE-702). Remplace ADR-0010 sur la nature de la node. S'appuie
> sur l'ADR draft-une-session-hors-pipeline-est-un-run du core.

ADR-0010 plaçait une Node de canvas hors de tout Run : le Run exigeait un dépôt, un start et un end, et
remplissait la liste des Runs. Le prix : un agent posé sur un Canvas tourne toujours sur la machine de
PDO, même quand l'instance a des Runners, sans isolement et sans être mis de côté quand il attend. Le
core fait maintenant de ces sessions des Runs, cachés de la liste par défaut.

Nous décidons que :

1. **Une Node de canvas est un Run de session.** Canvas l'ouvre, la relance et la termine toujours par
   l'API des sessions de l'Hôte ; elle s'affecte à un Runner, attend une place et est mise de côté
   comme un Run. Une node mise de côté le dit et se reprend, sur le Canvas, à la réponse ou par
   « Resume ».
2. **Où elle travaille dépend de l'instance, et l'Hôte le dit.** Quand le dossier d'une machine ne se
   choisit pas, la pose demande un dépôt du Projet (le principal présélectionné) et une branche de
   départ ; sans Projet ou sans dépôt, l'agent a un dossier vide à lui. Sinon rien ne change : le
   dossier du Projet par défaut, un autre au choix.
3. **Le Terminal disparaît**, et les Terminaux déjà posés sont retirés des dessins à la mise à jour.
4. **Ce qui passait par le disque partagé passe par PDO** : l'image d'une sélection envoyée à la node,
   la vue et l'export du Canvas arrivent là où l'agent travaille.

## Conséquences

- Les agents ouverts s'arrêtent à la mise à jour. Relancés, ils gardent leur nom et leur prompt et
  commencent une nouvelle conversation.
- L'agent travaille sur une copie : ce qu'il produit se lit par sa branche ou ses Artefacts live, plus
  dans le dossier de la personne.
- Un agent sans dépôt repris sur un autre Runner retrouve sa conversation, pas ses fichiers ; il est
  prévenu dès son lancement que ce qui compte va dans ses Artefacts live.

## Options écartées

- **Garder le Terminal sur la seule machine de PDO**, ou l'ouvrir sur un Runner : un shell n'est pas le
  travail d'un agent, et qui administre la machine y accède sans Canvas.
- **Laisser les Terminaux posés, inertes** : un objet mort sur chaque dessin.

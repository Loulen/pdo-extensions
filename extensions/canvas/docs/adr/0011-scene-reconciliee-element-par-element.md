# Canvas : la scène se réconcilie Élément par Élément, et c'est le navigateur qui la rend

> Statut : accepted (2026-10-28). Précisé par ADR-0013 : le Trait en cours reste local jusqu'au lever.

Un éditeur de texte à plusieurs repose sur un CRDT. Un Canvas n'a pas de
texte partagé : sa scène est une liste d'Éléments Excalidraw, chacun avec une version et un
nonce. Nous avons décidé que :

- le démon tient la scène de référence et la **réconcilie Élément par Élément**, comme
  Excalidraw (la version la plus haute gagne, à égalité le nonce le plus bas), puis relaie aux
  autres navigateurs ; la présence (curseurs, sélections) est relayée sans être persistée ;
- l'**image** d'un Canvas (`view` de la CLI) vient du **SVG que le navigateur exporte** à chaque
  nouvelle version de scène, que le démon rastérise et recadre : seuls des navigateurs modifient
  une scène, il y en a donc toujours un pour la rendre.

## Alternatives écartées

- **Yjs** : il faudrait projeter chaque Élément dans un document Yjs et en sortir à
  chaque changement, alors qu'Excalidraw sait déjà réconcilier ses Éléments ; deux modèles de
  fusion pour un même état.
- **Rendre la scène dans le démon** : réécrire le moteur de rendu d'Excalidraw en Rust, ou
  embarquer un navigateur headless ou Node dans le démon, pour un besoin qu'un navigateur couvre
  déjà au moment où la scène change.

## Conséquence

L'image d'un Canvas montre une Node de canvas comme un cadre à son nom, sans le contenu de son
terminal.

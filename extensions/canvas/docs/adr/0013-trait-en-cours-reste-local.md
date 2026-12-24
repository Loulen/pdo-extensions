# Canvas : le Trait en cours ne quitte pas le navigateur avant le lever

> Statut : accepted (2026-12-09). Précise ADR-0011.

ADR-0011 sauvegarde la scène au fil de l'eau (au plus toutes les 150 ms) et applique ce que les
autres sauvegardent dès réception. Pendant un trait à main levée, ce travail (comparer la scène,
sérialiser le trait qui s'allonge, réconcilier les Éléments reçus, exporter l'image SVG) tourne sur
le fil qui reçoit le stylet : chaque image où il est occupé fait perdre des échantillons et retarde
l'encre, d'autant plus sur une tablette. Nous avons décidé que **le Trait en cours reste local** :
tant qu'un trait à main levée est posé, rien n'est sauvegardé et les Éléments reçus attendent ; au
lever, le trait part entier, puis ce qui attendait est appliqué. Le pointeur et la présence
continuent d'être relayés. Un trait posé plus de 10 s est sauvegardé quand même, pour qu'un onglet
fermé en plein trait ne le perde pas. L'image d'un Canvas n'est calculée qu'au repos (quelques
secondes sans trait) ou quand on quitte le Canvas.

## Alternatives écartées

- **Espacer les sauvegardes pendant le trait** : réduit le coût sans le retirer du fil du stylet.
- **Diffuser le trait en direct, calculé dans un worker** : les Éléments vivent dans Excalidraw, sur
  le fil principal ; les en sortir à chaque point coûte ce qu'on veut économiser.

## Conséquences

Les autres voient un trait apparaître entier au lever, plus se dessiner. Une image demandée par
`view` pendant qu'on écrit peut retarder de quelques secondes sur la scène.

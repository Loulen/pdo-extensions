# Canvas

Des tableaux Excalidraw infinis, rangés par Projet PDO, où l'on dessine, écrit à la main et pose des
Nodes de canvas. Principe : **l'encre d'abord**, ce qu'on trace s'affiche sans attendre le réseau ni
le travail de fond.

## Language

**Trait en cours**:
Un trait à main levée (Élément `freedraw`) entre l'appui et le lever du stylet, du doigt ou de la
souris ; il reste dans le navigateur jusqu'au lever (ADR-0013).
_Avoid_: stroke actif, dessin en cours

**Interface tablette**:
L'interface mobile d'Excalidraw (barre d'outils en bas, panneaux réduits) imposée quelle que soit la
taille de l'écran ; réglage **par navigateur**, libellé « Tablet interface » dans le menu ☰ (ADR-0012).
_Avoid_: mode mobile, mode compact

**Encre basse latence**:
Le Trait en cours dessiné dans un canvas désynchronisé du compositeur, gardé d'un trait à l'autre,
avec l'Encre prédite à sa pointe ; réglage par navigateur, libellé « Low-latency ink », actif par
défaut dès qu'un stylet est détecté (ADR-0012).
_Avoid_: mode stylet (c'est le « pen mode » d'Excalidraw, qui ignore le doigt)

**Encre prédite**:
Les points que le navigateur prédit au-delà du dernier échantillon du stylet, dessinés à la pointe
du Trait en cours pour que l'encre soit où va le stylet ; retirés avant les échantillons suivants
et au lever, jamais enregistrés.
_Avoid_: lissage, anticipation

**Mesures de latence**:
Les chiffres d'un Trait en cours, pris à son lever : échantillons reçus et gardés, délai de
l'appui à la première encre (« 1st ink »), délai de l'entrée à l'image (médiane, p95), tâches longues ; montrés par le panneau « Latency measures » (par
navigateur) et produits par le banc de latence.
_Avoid_: stats, métriques de perf

**Node de canvas**:
Un agent posé sur un Canvas : un Élément qui affiche le terminal vivant d'un Run de session (terme du
core) et ses gestes. Selon l'instance, il travaille dans un dossier de la machine, dans la copie d'un
dépôt du Projet, ou dans un dossier vide à lui (ADR-0014).
_Avoid_: Terminal (le shell, retiré), session de canvas, fenêtre

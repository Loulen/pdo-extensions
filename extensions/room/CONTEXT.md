# PDO extensions

Le vocabulaire des extensions de ce dépôt. Les termes du core (Session hébergée, Projet, Prise de
main) sont définis dans le `CONTEXT.md` de PDO.

## Room

L'extension « Room » fait parler des personnes et une session Claude Code, à voix haute, depuis le
navigateur. Elle transporte le son de l'appel vocal de Claude Code ; elle n'est pas un agent vocal.

### Language

**Room** :
Une Session hébergée d'agent (terme du core) ouverte par cette extension dans un Projet, où l'on
parle à Claude. Terminer la session ferme la Room, la relancer la rouvre avec sa conversation.
_Éviter_ : salon, réunion, canal

**Appel** :
Le temps pendant lequel au moins un Participant parle avec Claude dans une Room. Une Room a au plus
un Appel à la fois ; il commence avec le premier Participant et finit avec le dernier.
_Éviter_ : conversation (celle de la session, qui survit à l'Appel), visio

**Participant** :
Une personne dans l'Appel : elle entend Claude et les autres, et tous l'entendent. Il lui faut le
droit de prendre la main sur la session, car ses paroles valent des demandes à Claude.
_Éviter_ : auditeur (personne n'écoute sans pouvoir parler), spectateur (rôle d'un terminal)

**Mélange** :
Ce qu'un destinataire entend : la somme des voix de l'Appel, sans la sienne.
_Éviter_ : flux, mix

**Pause Claude** :
L'état, commun à toute la Room, où Claude n'entend plus personne pendant que les Participants
continuent de s'entendre. À distinguer du micro coupé, que chaque Participant règle pour lui.
_Éviter_ : mute (ambigu entre les deux)

**Micro virtuel**, **Haut-parleur virtuel** :
Les deux périphériques de son propres à une Room, sans matériel : Claude entend le premier et parle
dans le second. Ils vivent aussi longtemps que la session.
_Éviter_ : micro tout court (celui d'un Participant, dans son navigateur), carte son

**Harnais vocal** :
Le harnais `claude-voice`, déclaré sur l'instance pour les seules Rooms : Claude Code avec l'appel
vocal disponible et les approbations demandées à l'écran.
_Éviter_ : harnais claude (celui des Nodes, sans appel vocal)

**Écran partagé** :
Le contenu unique que Claude montre au centre d'une Room, le même pour tous ceux qui l'ont ouverte :
une page qu'il écrit, un écran de PDO ou un site distant. Montrer autre chose remplace le précédent.
_Éviter_ : canvas (l'extension Canvas), board, tableau, partage d'écran (personne ne diffuse le sien)

### Intention

- Une approbation se donne à l'écran, jamais à la voix.
- Room n'active jamais elle-même, en silence, un réglage qui laisse la voix donner des ordres.

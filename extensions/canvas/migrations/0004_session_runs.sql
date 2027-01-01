-- A node is the Run of a session (ACD-723, ADR-0014). It works in a copy of a
-- repository of the Canvas's Projet (`repository` NULL: its primary one), on a
-- branch started from `branch` (NULL: the repository's default one), or in an
-- empty folder (`no_repository`); `folder` stays the one chosen on the
-- daemon's machine, where the Host allows it. `stopped_by_update`: its session
-- was ended because it came from before.
ALTER TABLE nodes ADD COLUMN repository TEXT;
ALTER TABLE nodes ADD COLUMN branch TEXT;
ALTER TABLE nodes ADD COLUMN no_repository INTEGER NOT NULL DEFAULT 0;
ALTER TABLE nodes ADD COLUMN stopped_by_update INTEGER NOT NULL DEFAULT 0;

-- The Terminals go. Their ids are kept: an Element that shows one again (a
-- browser's old copy, an undo, a paste) stays deleted.
CREATE TABLE removed_terminals (
    id TEXT PRIMARY KEY
);
INSERT INTO removed_terminals (id) SELECT id FROM nodes WHERE kind = 'terminal';

-- Their Elements leave the scene of every Canvas, the Trash included, as a
-- deletion saved by a browser would: one version above, the rest of the
-- drawing and of its history untouched.
CREATE TEMPORARY TABLE terminal_elements AS
    SELECT e.canvas_id, e.id
    FROM elements e
    WHERE e.deleted = 0
      AND json_extract(e.data, '$.type') = 'embeddable'
      AND json_extract(e.data, '$.link') IN
          (SELECT 'pdo-canvas-node:' || id FROM removed_terminals);

UPDATE canvases SET scene_version = scene_version + 1
WHERE id IN (SELECT canvas_id FROM terminal_elements);

UPDATE elements
SET version = MIN(version + 1, 9007199254740991),
    deleted = 1,
    data = json_set(data,
                    '$.version', MIN(version + 1, 9007199254740991),
                    '$.isDeleted', json('true'))
WHERE (canvas_id, id) IN (SELECT canvas_id, id FROM terminal_elements);

DROP TABLE terminal_elements;

DELETE FROM nodes WHERE kind = 'terminal';

//! The store of `canvas`: one SQLite database in the extension's data folder
//! (`~/.pdo/extensions/canvas/canvas.db`), and its migrations. An image's
//! bytes live in the database too, once per Canvas.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use pdo_extension_kit::serde_json;
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::application::{SaveOutcome, Store, StoreError};
use crate::domain::image::{Rect, Render};
use crate::domain::{Canvas, CopyChoice, Element, FileMeta, Node, NodeConfig};

/// The database file, in the data folder.
pub const FILE: &str = "canvas.db";

/// The migrations, in order: the schema's version is their count
/// (`PRAGMA user_version`). One adds to them, never changes one.
const MIGRATIONS: &[&str] = &[
    include_str!("../../migrations/0001_canvases.sql"),
    include_str!("../../migrations/0002_renders.sql"),
    include_str!("../../migrations/0003_nodes.sql"),
    include_str!("../../migrations/0004_session_runs.sql"),
];

pub struct SqliteStore {
    connection: Mutex<Connection>,
}

impl SqliteStore {
    /// Opens (or creates) `canvas.db` in `folder`, and migrates it.
    pub fn open(folder: &Path) -> Result<Self, StoreError> {
        std::fs::create_dir_all(folder)
            .map_err(|e| StoreError::Storage(format!("cannot create {}: {e}", folder.display())))?;
        let connection = Connection::open(folder.join(FILE)).map_err(storage)?;
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
            )
            .map_err(storage)?;
        migrate(&connection)?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn connection(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Applies the missing migrations, each in its transaction.
fn migrate(connection: &Connection) -> Result<(), StoreError> {
    let version: usize = connection
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(storage)?;
    if version > MIGRATIONS.len() {
        return Err(StoreError::Storage(format!(
            "the canvas database is at schema {version}, newer than this version's ({}): \
             update PDO",
            MIGRATIONS.len()
        )));
    }
    for (index, migration) in MIGRATIONS.iter().enumerate().skip(version) {
        let script = format!(
            "BEGIN; {migration}\nPRAGMA user_version = {}; COMMIT;",
            index + 1
        );
        connection.execute_batch(&script).map_err(|e| {
            let _ = connection.execute_batch("ROLLBACK;");
            StoreError::Storage(format!("canvas migration {}: {e}", index + 1))
        })?;
    }
    Ok(())
}

fn storage(error: rusqlite::Error) -> StoreError {
    match &error {
        rusqlite::Error::SqliteFailure(e, _)
            if e.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            StoreError::Conflict(error.to_string())
        }
        _ => StoreError::Storage(error.to_string()),
    }
}

const CANVAS_COLUMNS: &str = "id, name, project_id, background, scene_version, created_at, \
     created_by, updated_at, trashed_at, trashed_by";

fn canvas(row: &Row<'_>) -> rusqlite::Result<Canvas> {
    Ok(Canvas {
        id: row.get(0)?,
        name: row.get(1)?,
        project_id: row.get(2)?,
        background: row.get(3)?,
        scene_version: row.get(4)?,
        created_at: row.get(5)?,
        created_by: row.get(6)?,
        updated_at: row.get(7)?,
        trashed_at: row.get(8)?,
        trashed_by: row.get(9)?,
    })
}

/// The columns of a node. `kind` stays in its table, always `agent`.
const NODE_COLUMNS: &str = "id, canvas_id, name, folder, harness, model, effort, prompt, \
     created_at, created_by, updated_at, repository, branch, no_repository, stopped_by_update";

fn node(row: &Row<'_>) -> rusqlite::Result<Node> {
    Ok(Node {
        id: row.get(0)?,
        canvas_id: row.get(1)?,
        name: row.get(2)?,
        folder: row.get(3)?,
        config: NodeConfig {
            harness: row.get(4)?,
            model: row.get(5)?,
            effort: row.get(6)?,
            prompt: row.get(7)?,
        },
        created_at: row.get(8)?,
        created_by: row.get(9)?,
        updated_at: row.get(10)?,
        copy: CopyChoice {
            repository: row.get(11)?,
            branch: row.get(12)?,
            no_repository: row.get(13)?,
        },
        stopped_by_update: row.get(14)?,
    })
}

/// A stored Element: its JSON is the source of truth, read back as is.
fn element(row: &Row<'_>) -> rusqlite::Result<Element> {
    let data: String = row.get(0)?;
    let data = serde_json::from_str(&data).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Element::from_json(data).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(e.0)),
        )
    })
}

impl Store for SqliteStore {
    fn canvases(&self) -> Result<Vec<Canvas>, StoreError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(&format!(
                "SELECT {CANVAS_COLUMNS} FROM canvases ORDER BY created_at, rowid"
            ))
            .map_err(storage)?;
        let rows = statement.query_map([], canvas).map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }

    fn canvas(&self, id: &str) -> Result<Option<Canvas>, StoreError> {
        self.connection()
            .query_row(
                &format!("SELECT {CANVAS_COLUMNS} FROM canvases WHERE id = ?1"),
                [id],
                canvas,
            )
            .optional()
            .map_err(storage)
    }

    fn insert(&self, c: &Canvas) -> Result<(), StoreError> {
        self.connection()
            .execute(
                &format!(
                    "INSERT INTO canvases ({CANVAS_COLUMNS}) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)"
                ),
                params![
                    c.id,
                    c.name,
                    c.project_id,
                    c.background,
                    c.scene_version,
                    c.created_at,
                    c.created_by,
                    c.updated_at,
                    c.trashed_at,
                    c.trashed_by
                ],
            )
            .map(|_| ())
            .map_err(storage)
    }

    fn update(&self, c: &Canvas) -> Result<(), StoreError> {
        self.connection()
            .execute(
                "UPDATE canvases SET name = ?2, project_id = ?3, background = ?4, \
                 updated_at = ?5, trashed_at = ?6, trashed_by = ?7 WHERE id = ?1",
                params![
                    c.id,
                    c.name,
                    c.project_id,
                    c.background,
                    c.updated_at,
                    c.trashed_at,
                    c.trashed_by
                ],
            )
            .map(|_| ())
            .map_err(storage)
    }

    fn purge(&self, id: &str) -> Result<(), StoreError> {
        // The Elements and files go with it (ON DELETE CASCADE).
        self.connection()
            .execute("DELETE FROM canvases WHERE id = ?1", [id])
            .map(|_| ())
            .map_err(storage)
    }

    fn elements(&self, canvas_id: &str, include_deleted: bool) -> Result<Vec<Element>, StoreError> {
        let connection = self.connection();
        // Bottom first: Excalidraw's fractional indices compare as strings;
        // an Element without one keeps its order of arrival.
        let mut statement = connection
            .prepare(
                "SELECT data FROM elements WHERE canvas_id = ?1 AND (?2 OR deleted = 0) \
                 ORDER BY fractional_index IS NULL, fractional_index, position",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map(params![canvas_id, include_deleted], element)
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }

    fn save_scene(
        &self,
        canvas_id: &str,
        incoming: Vec<Element>,
        background: Option<String>,
        at: &str,
    ) -> Result<SaveOutcome, StoreError> {
        let mut connection = self.connection();
        let transaction = connection.transaction().map_err(storage)?;
        let (version, current_background): (i64, Option<String>) = transaction
            .query_row(
                "SELECT scene_version, background FROM canvases WHERE id = ?1",
                [canvas_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(storage)?;
        let mut position: i64 = transaction
            .query_row(
                "SELECT COALESCE(MAX(position), 0) FROM elements WHERE canvas_id = ?1",
                [canvas_id],
                |r| r.get(0),
            )
            .map_err(storage)?;
        let mut applied = Vec::new();
        let mut stale = Vec::new();
        for incoming in incoming {
            let stored = transaction
                .query_row(
                    "SELECT data FROM elements WHERE canvas_id = ?1 AND id = ?2",
                    params![canvas_id, incoming.id],
                    element,
                )
                .optional()
                .map_err(storage)?;
            if !incoming.wins_over(stored.as_ref()) {
                // The sender already holds a copy equal to the stored one.
                if let Some(stored) = stored {
                    if (stored.version, stored.version_nonce)
                        != (incoming.version, incoming.version_nonce)
                        && !stale.iter().any(|s: &Element| s.id == stored.id)
                    {
                        stale.push(stored);
                    }
                }
                continue;
            }
            position += 1;
            let data = serde_json::to_string(&incoming.data)
                .map_err(|e| StoreError::Storage(e.to_string()))?;
            // An Element replaced keeps its place of arrival.
            transaction
                .execute(
                    "INSERT INTO elements \
                     (canvas_id, id, version, version_nonce, fractional_index, deleted, data, position) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                     ON CONFLICT (canvas_id, id) DO UPDATE SET version = excluded.version, \
                     version_nonce = excluded.version_nonce, \
                     fractional_index = excluded.fractional_index, deleted = excluded.deleted, \
                     data = excluded.data",
                    params![
                        canvas_id,
                        incoming.id,
                        incoming.version,
                        incoming.version_nonce,
                        incoming.index,
                        incoming.deleted,
                        data,
                        position
                    ],
                )
                .map_err(storage)?;
            applied.push(incoming);
        }
        // A copy that won later in the same save is not stale.
        stale.retain(|s| !applied.iter().any(|a: &Element| a.id == s.id));
        let new_background = background.filter(|b| Some(b) != current_background.as_ref());
        let changed = !applied.is_empty() || new_background.is_some();
        let scene_version = if changed { version + 1 } else { version };
        if changed {
            transaction
                .execute(
                    "UPDATE canvases SET scene_version = ?2, updated_at = ?3, \
                     background = COALESCE(?4, background) WHERE id = ?1",
                    params![canvas_id, scene_version, at, &new_background],
                )
                .map_err(storage)?;
        }
        transaction.commit().map_err(storage)?;
        Ok(SaveOutcome {
            applied,
            stale,
            background: new_background,
            scene_version,
            changed,
        })
    }

    fn files(&self, canvas_id: &str) -> Result<Vec<FileMeta>, StoreError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(
                "SELECT id, mime_type, created FROM files WHERE canvas_id = ?1 ORDER BY created, id",
            )
            .map_err(storage)?;
        let rows = statement
            .query_map([canvas_id], |r| {
                Ok(FileMeta {
                    id: r.get(0)?,
                    mime_type: r.get(1)?,
                    created: r.get(2)?,
                })
            })
            .map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }

    fn file(&self, canvas_id: &str, id: &str) -> Result<Option<(FileMeta, Vec<u8>)>, StoreError> {
        self.connection()
            .query_row(
                "SELECT id, mime_type, created, bytes FROM files WHERE canvas_id = ?1 AND id = ?2",
                params![canvas_id, id],
                |r| {
                    Ok((
                        FileMeta {
                            id: r.get(0)?,
                            mime_type: r.get(1)?,
                            created: r.get(2)?,
                        },
                        r.get(3)?,
                    ))
                },
            )
            .optional()
            .map_err(storage)
    }

    fn put_file(&self, canvas_id: &str, meta: &FileMeta, bytes: &[u8]) -> Result<bool, StoreError> {
        self.connection()
            .execute(
                "INSERT OR IGNORE INTO files (canvas_id, id, mime_type, created, bytes) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![canvas_id, meta.id, meta.mime_type, meta.created, bytes],
            )
            .map(|inserted| inserted > 0)
            .map_err(storage)
    }

    fn render(&self, canvas_id: &str) -> Result<Option<Render>, StoreError> {
        self.connection()
            .query_row(
                "SELECT scene_version, x, y, width, height, svg, rendered_at, rendered_by \
                 FROM renders WHERE canvas_id = ?1",
                [canvas_id],
                |r| {
                    Ok(Render {
                        scene_version: r.get(0)?,
                        bounds: Rect {
                            x: r.get(1)?,
                            y: r.get(2)?,
                            width: r.get(3)?,
                            height: r.get(4)?,
                        },
                        svg: r.get(5)?,
                        rendered_at: r.get(6)?,
                        rendered_by: r.get(7)?,
                    })
                },
            )
            .optional()
            .map_err(storage)
    }

    fn render_version(&self, canvas_id: &str) -> Result<Option<i64>, StoreError> {
        self.connection()
            .query_row(
                "SELECT scene_version FROM renders WHERE canvas_id = ?1",
                [canvas_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage)
    }

    fn put_render(&self, canvas_id: &str, render: &Render) -> Result<bool, StoreError> {
        // One statement: two browsers that send at once keep the later version.
        self.connection()
            .execute(
                "INSERT INTO renders \
                 (canvas_id, scene_version, x, y, width, height, svg, rendered_at, rendered_by) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
                 ON CONFLICT (canvas_id) DO UPDATE SET scene_version = excluded.scene_version, \
                 x = excluded.x, y = excluded.y, width = excluded.width, height = excluded.height, \
                 svg = excluded.svg, rendered_at = excluded.rendered_at, \
                 rendered_by = excluded.rendered_by \
                 WHERE excluded.scene_version >= renders.scene_version",
                params![
                    canvas_id,
                    render.scene_version,
                    render.bounds.x,
                    render.bounds.y,
                    render.bounds.width,
                    render.bounds.height,
                    render.svg,
                    render.rendered_at,
                    render.rendered_by
                ],
            )
            .map(|changed| changed > 0)
            .map_err(storage)
    }

    fn nodes(&self, canvas_id: Option<&str>) -> Result<Vec<Node>, StoreError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare(&format!(
                "SELECT {NODE_COLUMNS} FROM nodes WHERE ?1 IS NULL OR canvas_id = ?1 \
                 ORDER BY created_at, rowid"
            ))
            .map_err(storage)?;
        let rows = statement.query_map([canvas_id], node).map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }

    fn node(&self, id: &str) -> Result<Option<Node>, StoreError> {
        self.connection()
            .query_row(
                &format!("SELECT {NODE_COLUMNS} FROM nodes WHERE id = ?1"),
                [id],
                node,
            )
            .optional()
            .map_err(storage)
    }

    fn insert_node(&self, n: &Node) -> Result<(), StoreError> {
        self.connection()
            .execute(
                &format!(
                    "INSERT INTO nodes ({NODE_COLUMNS}, kind) VALUES \
                     (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 'agent')"
                ),
                params![
                    n.id,
                    n.canvas_id,
                    n.name,
                    n.folder,
                    n.config.harness,
                    n.config.model,
                    n.config.effort,
                    n.config.prompt,
                    n.created_at,
                    n.created_by,
                    n.updated_at,
                    n.copy.repository,
                    n.copy.branch,
                    n.copy.no_repository,
                    n.stopped_by_update
                ],
            )
            .map(|_| ())
            .map_err(storage)
    }

    fn update_node(&self, n: &Node) -> Result<(), StoreError> {
        self.connection()
            .execute(
                "UPDATE nodes SET name = ?2, folder = ?3, harness = ?4, model = ?5, effort = ?6, \
                 prompt = ?7, updated_at = ?8, repository = ?9, branch = ?10, \
                 no_repository = ?11, stopped_by_update = ?12 WHERE id = ?1",
                params![
                    n.id,
                    n.name,
                    n.folder,
                    n.config.harness,
                    n.config.model,
                    n.config.effort,
                    n.config.prompt,
                    n.updated_at,
                    n.copy.repository,
                    n.copy.branch,
                    n.copy.no_repository,
                    n.stopped_by_update
                ],
            )
            .map(|_| ())
            .map_err(storage)
    }

    fn removed_terminals(&self) -> Result<HashSet<String>, StoreError> {
        let connection = self.connection();
        let mut statement = connection
            .prepare("SELECT id FROM removed_terminals")
            .map_err(storage)?;
        let rows = statement.query_map([], |r| r.get(0)).map_err(storage)?;
        rows.collect::<Result<_, _>>().map_err(storage)
    }
}

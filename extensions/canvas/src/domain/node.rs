//! A Node de canvas (ADR-0014): an Agent posed on a Canvas, the Run of a
//! session the core holds as a Session hébergée, under the node's id. Shown
//! in the scene by an `embeddable` Element whose link is [`link`] of its id.

use pdo_extension_kit::serde_json::Value;
use serde::{Deserialize, Serialize};

use super::Invalid;

/// The longest name a node takes, in characters.
pub const NAME_MAX: usize = 120;

/// The longest initial prompt a node takes, in bytes.
pub const PROMPT_MAX: usize = 64 * 1024;

/// The longest harness, model or effort, in characters.
const SETTING_MAX: usize = 100;

/// The scheme of the link of a node's Element: `pdo-canvas-node:<id>`.
pub const LINK_SCHEME: &str = "pdo-canvas-node:";

/// The longest name of a branch, in characters.
const BRANCH_MAX: usize = 250;

/// What a node runs: an agent, the only kind left since the Terminal went
/// (ADR-0014). The API still says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    /// An agent, on a harness.
    #[default]
    Agent,
}

impl NodeKind {
    pub fn parse(text: &str) -> Result<Self, Invalid> {
        match text.trim().to_ascii_lowercase().as_str() {
            "agent" => Ok(NodeKind::Agent),
            "terminal" | "shell" => Err(Invalid(
                "a canvas no longer opens a terminal: a node is an agent".into(),
            )),
            other => Err(Invalid(format!(
                "no node kind `{other}`: a node is an agent"
            ))),
        }
    }
}

/// Which copy of a repository a node works in, when it does not work in a
/// folder of the daemon's machine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CopyChoice {
    /// The repository, one of the Canvas's Projet, by its path as the core
    /// lists it; `None`: its primary one.
    pub repository: Option<String>,
    /// The branch its own starts from; `None`: the repository's default one.
    pub branch: Option<String>,
    /// No repository: an empty folder of its own.
    pub no_repository: bool,
}

impl CopyChoice {
    /// Whether it chooses anything over the default.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The choice, checked: trimmed, an empty field is the default; without
    /// repository, nothing else is kept.
    pub fn valid(self) -> Result<Self, Invalid> {
        let line = |value: Option<String>, what: &str| -> Result<Option<String>, Invalid> {
            let value = value
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            match value {
                Some(v) if v.chars().any(char::is_control) => {
                    Err(Invalid(format!("{what} is one line")))
                }
                other => Ok(other),
            }
        };
        let repository = line(self.repository, "a repository")?;
        let branch = line(self.branch, "a branch")?;
        if let Some(name) = &branch {
            if name.starts_with('-')
                || name.chars().count() > BRANCH_MAX
                || name.chars().any(char::is_whitespace)
            {
                return Err(Invalid(format!("`{name}` is no branch")));
            }
        }
        if self.no_repository {
            return Ok(Self {
                no_repository: true,
                ..Self::default()
            });
        }
        Ok(Self {
            repository,
            branch,
            no_repository: false,
        })
    }
}

/// How an Agent is launched: each field `None` takes the instance's default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeConfig {
    #[serde(default)]
    pub harness: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
}

impl NodeConfig {
    /// The configuration, checked: settings trimmed, an empty one is the
    /// default; the prompt kept as typed, an empty one is none.
    pub fn valid(self) -> Result<Self, Invalid> {
        let setting = |value: Option<String>, what: &str| -> Result<Option<String>, Invalid> {
            let value = value
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            match value {
                Some(v) if v.chars().count() > SETTING_MAX || v.chars().any(char::is_control) => {
                    Err(Invalid(format!("`{v}` is no {what}")))
                }
                other => Ok(other),
            }
        };
        let prompt = self.prompt.filter(|p| !p.trim().is_empty());
        if prompt.as_ref().is_some_and(|p| p.len() > PROMPT_MAX) {
            return Err(Invalid(format!(
                "an initial prompt holds at most {} KB",
                PROMPT_MAX / 1024
            )));
        }
        Ok(Self {
            harness: setting(self.harness, "harness")?,
            model: setting(self.model, "model")?,
            effort: setting(self.effort, "effort")?,
            prompt,
        })
    }
}

/// A node as stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub canvas_id: String,
    pub name: String,
    /// The folder of the daemon's machine it works in, chosen out of the
    /// default one; read only while the Host lets one be chosen.
    pub folder: Option<String>,
    /// The copy of a repository it works in otherwise.
    pub copy: CopyChoice,
    /// What its form says until it starts; the core holds it afterwards.
    pub config: NodeConfig,
    /// Canvas ended its session at the update that made it a Run; back to
    /// `false` at its next start.
    pub stopped_by_update: bool,
    pub created_at: String,
    pub created_by: String,
    pub updated_at: String,
}

/// The name a node takes: `name` trimmed, neither empty nor longer than
/// [`NAME_MAX`].
pub fn valid_name(name: &str) -> Result<String, Invalid> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Invalid("a node needs a name".into()));
    }
    if name.chars().count() > NAME_MAX {
        return Err(Invalid(format!(
            "a node name holds at most {NAME_MAX} characters"
        )));
    }
    if name.chars().any(char::is_control) {
        return Err(Invalid("a node name is one line".into()));
    }
    Ok(name.to_string())
}

/// The folder chosen for a node: an absolute path, trimmed; `None` (or
/// empty) for the default.
pub fn valid_folder(folder: Option<&str>) -> Result<Option<String>, Invalid> {
    let Some(folder) = folder.map(str::trim).filter(|f| !f.is_empty()) else {
        return Ok(None);
    };
    if !folder.starts_with('/') {
        return Err(Invalid(format!(
            "a node's folder is an absolute path, not `{folder}`"
        )));
    }
    Ok(Some(folder.to_string()))
}

/// The name a new node takes on a Canvas whose nodes are named `taken`:
/// « Agent 1 », « Agent 2 »… the first number above those in use.
pub fn default_name<'a>(taken: impl IntoIterator<Item = &'a str>) -> String {
    const PREFIX: &str = "Agent ";
    let highest = taken
        .into_iter()
        .filter_map(|name| name.strip_prefix(PREFIX)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{PREFIX}{}", highest + 1)
}

/// The link of the Element of the node `id`.
pub fn link(id: &str) -> String {
    format!("{LINK_SCHEME}{id}")
}

/// The node an Element of the scene shows: an `embeddable` whose link names
/// one.
pub fn shown_by(element: &Value) -> Option<&str> {
    if element.get("type").and_then(Value::as_str) != Some("embeddable") {
        return None;
    }
    element
        .get("link")
        .and_then(Value::as_str)?
        .strip_prefix(LINK_SCHEME)
        .filter(|id| !id.is_empty())
}

/// The name of a copy of the node `name`: « <name> (copy) », its end cut to
/// hold in [`NAME_MAX`].
pub fn copy_name(name: &str) -> String {
    const SUFFIX: &str = " (copy)";
    let room = NAME_MAX - SUFFIX.chars().count();
    let kept: String = name.chars().take(room).collect();
    format!("{}{SUFFIX}", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_node_is_numbered_after_the_others() {
        assert_eq!(default_name([]), "Agent 1");
        assert_eq!(
            default_name(["Agent 1", "Agent 3", "Desk 7", "Infra"]),
            "Agent 4"
        );
    }

    #[test]
    fn a_name_is_one_trimmed_line() {
        assert_eq!(valid_name("  Infra "), Ok("Infra".into()));
        assert!(valid_name(" ").is_err());
        assert!(valid_name("a\nb").is_err());
        assert!(valid_name(&"x".repeat(NAME_MAX + 1)).is_err());
    }

    #[test]
    fn a_folder_is_absolute_or_the_default() {
        assert_eq!(valid_folder(None), Ok(None));
        assert_eq!(valid_folder(Some("  ")), Ok(None));
        assert_eq!(
            valid_folder(Some(" /srv/app ")),
            Ok(Some("/srv/app".into()))
        );
        assert!(valid_folder(Some("code/app")).is_err());
    }

    #[test]
    fn a_copy_is_the_default_one_or_what_is_chosen() {
        let chosen = |repository: &str, branch: &str, no_repository| {
            CopyChoice {
                repository: Some(repository.into()),
                branch: Some(branch.into()),
                no_repository,
            }
            .valid()
        };
        assert!(chosen(" ", "", false).unwrap().is_default());
        let copy = chosen(" /srv/web ", " origin/main ", false).unwrap();
        assert_eq!(copy.repository.as_deref(), Some("/srv/web"));
        assert_eq!(copy.branch.as_deref(), Some("origin/main"));
        // Without repository, no branch to start from.
        let none = chosen("/srv/web", "main", true).unwrap();
        assert!(none.no_repository && none.repository.is_none() && none.branch.is_none());
        for refused in ["--upload-pack=x", "a b", "a\nb"] {
            assert!(chosen("/srv/web", refused, false).is_err(), "{refused}");
        }
    }

    #[test]
    fn an_empty_setting_is_the_default() {
        let config = NodeConfig {
            harness: Some(" claude ".into()),
            model: Some("".into()),
            effort: None,
            prompt: Some("  ".into()),
        }
        .valid()
        .unwrap();
        assert_eq!(config.harness.as_deref(), Some("claude"));
        assert_eq!(config.model, None);
        assert_eq!(config.prompt, None);
        let long = NodeConfig {
            prompt: Some("x".repeat(PROMPT_MAX + 1)),
            ..NodeConfig::default()
        };
        assert!(long.valid().is_err());
    }

    #[test]
    fn a_copy_is_named_after_its_node() {
        assert_eq!(copy_name("Infra"), "Infra (copy)");
        assert_eq!(copy_name("Infra (copy)"), "Infra (copy) (copy)");
        let long = copy_name(&"x".repeat(NAME_MAX));
        assert_eq!(long.chars().count(), NAME_MAX);
        assert!(long.ends_with("x (copy)"));
        assert_eq!(valid_name(&long), Ok(long.clone()));
    }

    #[test]
    fn an_embeddable_shows_the_node_its_link_names() {
        use pdo_extension_kit::serde_json::json;
        let node = json!({ "type": "embeddable", "link": "pdo-canvas-node:n1" });
        assert_eq!(shown_by(&node), Some("n1"));
        let web = json!({ "type": "embeddable", "link": "https://example.com" });
        assert_eq!(shown_by(&web), None);
        let shape = json!({ "type": "rectangle", "link": "pdo-canvas-node:n1" });
        assert_eq!(shown_by(&shape), None);
        assert_eq!(
            shown_by(&json!({ "type": "embeddable", "link": "pdo-canvas-node:" })),
            None
        );
    }

    #[test]
    fn a_kind_reads_its_names() {
        assert_eq!(NodeKind::parse("Agent"), Ok(NodeKind::Agent));
        for gone in ["terminal", "shell"] {
            let refused = NodeKind::parse(gone).unwrap_err();
            assert!(
                refused.0.contains("no longer opens a terminal"),
                "{refused}"
            );
        }
        assert!(NodeKind::parse("robot").is_err());
        assert_eq!(link("n1"), "pdo-canvas-node:n1");
    }
}

//! The CLI of `canvas`, `pdo ext canvas <command> …` (the core's `pdo ext`
//! seam): a relay of the API `/ext/canvas/v1`, called in the daemon on behalf
//! of the invocation's Actor (`agent:<run>/<node>` from a node session). Every
//! gesture of the UI's sidebar has its command (`docs/cli.md`).
//!
//! A command runs in the daemon: a path it writes or reads is one of the
//! daemon's machine. `view` writes the PNG of a Canvas in the extension's data
//! folder (`views/`), `export` in the caller's folder, `send` reads a file. A
//! caller on another machine (an agent on a Runner) takes the bytes on the
//! standard output (`--out -`, `image`) and gives them on the standard input
//! (`send <node> -`); a node that may be there is told so rather than given a
//! path it cannot read.
//!
//! Text output by default; `--json` gives the API's JSON (with `link`, the
//! Canvas's deep link). Exit codes: [`SUCCESS`], [`USAGE`], [`REFUSED`] (the
//! Host refused the Operation), [`NOT_FOUND`] (not found, or a conflict),
//! [`FAILURE`] (an internal error; also, on the core's side, a daemon out of
//! reach).

use std::path::{Path, PathBuf};

use pdo_extension_kit::axum::body::{to_bytes, Body};
use pdo_extension_kit::axum::http::{header, HeaderMap, Method, Request, StatusCode};
use pdo_extension_kit::axum::Router;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{Actor, CliInvocation, CliOutput, Denied};
use tower::ServiceExt;

use super::http::view_headers;
use crate::domain::send::SEND_MAX;

/// Success.
pub const SUCCESS: u8 = 0;
/// An internal error of `canvas` (the core also answers 1 for a daemon out of
/// reach).
pub const FAILURE: u8 = 1;
/// A command, argument or value that is not valid.
pub const USAGE: u8 = 2;
/// The Host refused the Operation: nothing was written.
pub const REFUSED: u8 = 3;
/// Not found, or the request contradicts the state (a conflict).
pub const NOT_FOUND: u8 = 4;

/// The help of `pdo ext canvas`.
pub const HELP: &str = "\
pdo ext canvas: the Canvases of PDO (Excalidraw), by project

Usage:
  pdo ext canvas list [--trash] [--project <project-id> | --no-project] [--json]
  pdo ext canvas create <name> [--project <project-id>] [--json]
  pdo ext canvas rename <canvas> <new name> [--json]
  pdo ext canvas attach <canvas> (<project-id> | --none) [--json]
  pdo ext canvas delete <canvas> [--json]     move to the trash (its active
                                              nodes are terminated)
  pdo ext canvas restore <canvas> [--json]    bring back from the trash
  pdo ext canvas purge <canvas> [--json]      delete a trashed canvas for good
  pdo ext canvas view [<canvas>] [--zone x,y,w,h] [--out <file.png> | --out -] [--json]
  pdo ext canvas export <canvas> --format png|svg|excalidraw [--out <path> | --out -] [--json]
  pdo ext canvas node list [<canvas>] [--json]
  pdo ext canvas node create <canvas> [--name <name>]
        [--repository <path>] [--branch <branch>] [--no-repository] [--folder <path>]
        [--harness <h>] [--model <m>] [--effort <e>]
        [--prompt <text> | --prompt -] [--start] [--json]
  pdo ext canvas node start <node> [--canvas <canvas>] [--json]
  pdo ext canvas node terminate <node> [--canvas <canvas>] [--json]
  pdo ext canvas node relaunch <node> [--canvas <canvas>] [--json]
  pdo ext canvas node resume <node> [--answer <text> | --answer -]
        [--canvas <canvas>] [--json]
  pdo ext canvas node configure <node> [--canvas <canvas>] [--name <name>]
        [--harness <h>] [--model <m>] [--effort <e>] [--prompt <text> | --prompt -] [--json]
  pdo ext canvas send <node> (<image> | - [--name <name>]) [--canvas <canvas>] [--json]
  pdo ext canvas image <file> [--node <node>] [--canvas <canvas>]
  pdo ext canvas help

<canvas> is a canvas id, or its exact name (`delete`, `rename`, `attach`, `view`
and `export` look among the active canvases, `restore` and `purge` in the trash).
A canvas is in at most one project; without one, the instance role decides its
rights.

`view` writes a PNG of the whole canvas (in PDO's data folder unless --out) and
gives its bounds, in canvas coordinates; `--zone x,y,w,h` (within those bounds)
zooms on a zone. The image is the one the browser drew at its last save of the
scene. `export` writes the file in the current folder unless --out (a folder or
a file).

The files named here are on PDO's machine. From another one (an agent on a
Runner), use the standard output and input:
  pdo ext canvas view --out - > canvas.png      its bounds on the standard error
  pdo ext canvas export <canvas> --format svg --out - > canvas.svg
  pdo ext canvas send <node> - < shot.png

`view` without a canvas, from a canvas node, shows that node's canvas.

A node is an agent posed on a canvas: `node create` poses one, not started
(`--start` starts it at once, as the browser's Start does). Where the instance
allows a folder of PDO's machine, it works in the canvas's default one (its
project's primary repository, else the home) unless --folder, which takes the
rights of `canvas/machine`. Elsewhere, or with --repository or --branch, it
works in its own copy of a repository of the project (the primary one unless
--repository), on a new branch started from --branch (its default one); with
--no-repository, or without a repository, in an empty folder. <node> is a node
id, or its exact name (--canvas narrows the search to one canvas). A node
started while every place is taken waits for one. `relaunch` resumes its
conversation when its harness can; `configure` applies at the next relaunch.
`resume` brings back a node set aside while it waited, with its answer if any.

`send` drops an image (PNG, JPEG, GIF or WebP) into the prompt of a running
node, as the browser's « Send to node… » does: the image is copied in PDO's
data folder and a line that gives it waits in the agent's prompt, not
submitted. Complete the instruction there and press Enter. The line is the
absolute path of the image for a node in a folder of PDO's machine; elsewhere,
the command that writes it where the agent is, `image <file>`, on the standard
output.

Exit codes: 0 success, 1 internal error, 2 usage, 3 refused (rights),
4 not found or conflict.
";

/// The states of a node that hold a session.
const ACTIVE_STATES: [&str; 3] = ["starting", "running", "awaiting_user"];

/// Why a command did nothing.
#[derive(Debug)]
struct Failure {
    code: u8,
    message: String,
}

impl Failure {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            code: USAGE,
            message: message.into(),
        }
    }

    /// The failure of an error answer of the API: 403 -> [`REFUSED`], 404 and
    /// 409 -> [`NOT_FOUND`], 400 -> [`USAGE`], the rest -> [`FAILURE`].
    fn from_api(status: StatusCode, body: &Value) -> Self {
        let code = match status {
            StatusCode::FORBIDDEN => REFUSED,
            StatusCode::NOT_FOUND | StatusCode::CONFLICT => NOT_FOUND,
            StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE => USAGE,
            _ => FAILURE,
        };
        // A refusal, as the core's `pdo` says it: the sentence, then the
        // technical cause in parentheses.
        let message = match Denied::from_body(body) {
            Some(denied) => denied.for_an_agent(),
            None => body["message"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("the canvas API answered {status}")),
        };
        Self { code, message }
    }
}

/// What a command gives: its JSON (`--json`) and its text; or bytes, written
/// as they are on the standard output (`--out -`), what it says then going to
/// the standard error.
struct Output {
    json: Value,
    text: String,
    bytes: Option<Vec<u8>>,
}

/// The arguments of one command: its positionals and its flags.
struct Arguments {
    positionals: Vec<String>,
    json: bool,
    trash: bool,
    none: bool,
    project: Option<String>,
    zone: Option<String>,
    format: Option<String>,
    out: Option<String>,
    canvas: Option<String>,
    kind: Option<String>,
    name: Option<String>,
    node: Option<String>,
    repository: Option<String>,
    branch: Option<String>,
    no_repository: bool,
    answer: Option<String>,
    folder: Option<String>,
    harness: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    prompt: Option<String>,
    start: bool,
}

impl Arguments {
    fn parse(args: &[String]) -> Result<Self, Failure> {
        let mut parsed = Self {
            positionals: Vec::new(),
            json: false,
            trash: false,
            none: false,
            project: None,
            zone: None,
            format: None,
            out: None,
            canvas: None,
            kind: None,
            name: None,
            node: None,
            repository: None,
            branch: None,
            no_repository: false,
            answer: None,
            folder: None,
            harness: None,
            model: None,
            effort: None,
            prompt: None,
            start: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
                _ => (arg.as_str(), None),
            };
            let slot = match flag {
                "--project" => Some((&mut parsed.project, "a project id")),
                "--zone" => Some((&mut parsed.zone, "x,y,w,h")),
                "--format" => Some((&mut parsed.format, "png, svg or excalidraw")),
                "--out" => Some((&mut parsed.out, "a path")),
                "--canvas" => Some((&mut parsed.canvas, "a canvas")),
                "--kind" => Some((&mut parsed.kind, "agent")),
                "--node" => Some((&mut parsed.node, "a node")),
                "--repository" => Some((&mut parsed.repository, "a repository of the project")),
                "--branch" => Some((&mut parsed.branch, "a branch")),
                "--answer" => Some((&mut parsed.answer, "a text, or - for the standard input")),
                "--name" => Some((&mut parsed.name, "a name")),
                "--folder" => Some((&mut parsed.folder, "an absolute path")),
                "--harness" => Some((&mut parsed.harness, "a harness")),
                "--model" => Some((&mut parsed.model, "a model")),
                "--effort" => Some((&mut parsed.effort, "an effort")),
                "--prompt" => Some((&mut parsed.prompt, "a text, or - for the standard input")),
                _ => None,
            };
            if let Some((slot, what)) = slot {
                let value = match inline {
                    Some(value) => value,
                    None => args
                        .next()
                        .cloned()
                        .ok_or_else(|| Failure::usage(format!("{flag} needs {what}")))?,
                };
                *slot = Some(value);
                continue;
            }
            match arg.as_str() {
                "--json" => parsed.json = true,
                "--trash" => parsed.trash = true,
                "--none" | "--no-project" => parsed.none = true,
                "--start" => parsed.start = true,
                "--no-repository" => parsed.no_repository = true,
                flag if flag.starts_with("--") => {
                    return Err(Failure::usage(format!("unknown option `{flag}`")))
                }
                _ => parsed.positionals.push(arg.clone()),
            }
        }
        Ok(parsed)
    }

    /// Exactly `count` positionals, named `names` in the usage message.
    fn exactly(&self, names: &str, count: usize) -> Result<&[String], Failure> {
        if self.positionals.len() != count {
            return Err(Failure::usage(format!(
                "expected {names}; see `pdo ext canvas help`"
            )));
        }
        Ok(&self.positionals)
    }
}

/// The relay to the router, for one invocation.
struct Client<'a> {
    router: Router,
    actor: Actor,
    /// The caller's working directory.
    cwd: Option<&'a Path>,
    /// Where `view` writes its images.
    views: &'a Path,
    /// The caller's standard input (`--prompt -`, `--answer -`, `send <node> -`).
    stdin: &'a [u8],
}

/// An answer of the API, as is.
struct Raw {
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Raw {
    fn header(&self, name: &str) -> String {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string()
    }
}

impl Client<'_> {
    fn call(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value, Failure> {
        let raw = self.raw(method, path, body)?;
        Ok(serde_json::from_slice(&raw.bytes).unwrap_or(Value::Null))
    }

    /// `path`, resolved from the caller's working directory (without its
    /// `.`).
    fn path(&self, path: &str) -> PathBuf {
        let path = PathBuf::from(path);
        let path = match self.cwd {
            Some(cwd) if path.is_relative() => cwd.join(path),
            _ => path,
        };
        path.components().collect()
    }

    fn raw(&self, method: Method, path: &str, body: Option<Value>) -> Result<Raw, Failure> {
        let body = body.map(|b| ("application/json", b.to_string().into_bytes()));
        self.request(method, path, body)
    }

    /// A request whose body, if any, is `(content type, bytes)`.
    fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<(&str, Vec<u8>)>,
    ) -> Result<Raw, Failure> {
        let mut request = Request::builder().method(method).uri(format!("/v1{path}"));
        if let Some((content_type, _)) = &body {
            request = request.header(header::CONTENT_TYPE, *content_type);
        }
        let mut request = request
            .body(body.map_or_else(Body::empty, |(_, bytes)| Body::from(bytes)))
            .map_err(|e| Failure::usage(format!("invalid request: {e}")))?;
        request.extensions_mut().insert(self.actor.clone());
        let router = self.router.clone();
        // `run_cli` runs on a blocking thread of the daemon's runtime.
        let (status, headers, bytes) = tokio::runtime::Handle::current().block_on(async move {
            let response = match router.oneshot(request).await {
                Ok(response) => response,
                Err(infallible) => match infallible {},
            };
            let status = response.status();
            let headers = response.headers().clone();
            let bytes = to_bytes(response.into_body(), usize::MAX)
                .await
                .map(|b| b.to_vec())
                .unwrap_or_default();
            (status, headers, bytes)
        });
        if status.is_success() {
            Ok(Raw { headers, bytes })
        } else {
            let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
            Err(Failure::from_api(status, &value))
        }
    }

    /// The node the command is run from, by its Actor or its folder.
    fn caller_node(&self) -> Result<Value, Failure> {
        let from = self
            .cwd
            .map(|cwd| format!("?cwd={}", encode(&cwd.to_string_lossy())))
            .unwrap_or_default();
        self.call(Method::GET, &format!("/caller/node{from}"), None)
    }

    /// Refuses a path for a caller that may not read it: a node that does not
    /// work in a folder of the daemon's machine; `instead`: what it runs.
    fn on_this_machine(&self, instead: &str) -> Result<(), Failure> {
        match self.caller_node() {
            Ok(node) if node["place"]["kind"] != "folder" => Err(Failure::usage(format!(
                "files are on PDO's machine, which may not be yours: {instead}"
            ))),
            // No node, or one on the machine.
            _ => Ok(()),
        }
    }

    /// The Canvas `reference` names: an id, or an exact name among the active
    /// Canvases (`trash`: among the Trash).
    fn find(&self, reference: &str, trash: bool) -> Result<Value, Failure> {
        let list = self.call(
            Method::GET,
            if trash { "/trash" } else { "/canvases" },
            None,
        )?;
        let canvases = list.as_array().cloned().unwrap_or_default();
        if let Some(found) = canvases.iter().find(|c| c["id"] == reference) {
            return Ok(found.clone());
        }
        let named: Vec<&Value> = canvases.iter().filter(|c| c["name"] == reference).collect();
        match named.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(Failure {
                code: NOT_FOUND,
                message: format!(
                    "no canvas `{reference}`{}",
                    if trash { " in the trash" } else { "" }
                ),
            }),
            several => Err(Failure::usage(format!(
                "{} canvases are named `{reference}`: give its id ({})",
                several.len(),
                several
                    .iter()
                    .filter_map(|c| c["id"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_string()
}

/// `in pdo-extensions`, `in no project`.
fn place(canvas: &Value) -> String {
    match (
        canvas["project_name"].as_str(),
        canvas["project_id"].as_str(),
    ) {
        (Some(name), _) => format!("in {name}"),
        (None, Some(id)) => format!("in project {id}"),
        (None, None) => "in no project".to_string(),
    }
}

/// The Projet column of a list.
fn project_column(canvas: &Value) -> String {
    canvas["project_name"]
        .as_str()
        .or_else(|| canvas["project_id"].as_str())
        .unwrap_or("No project")
        .to_string()
}

/// The lines of a list: name, Projet and id in columns.
fn table(canvases: &[Value], trash: bool) -> String {
    if canvases.is_empty() {
        return if trash {
            "The trash is empty.\n".into()
        } else {
            "No canvas yet.\n".into()
        };
    }
    let name_width = canvases
        .iter()
        .map(|c| text(c, "name").chars().count())
        .max()
        .unwrap_or(0);
    let project_width = canvases
        .iter()
        .map(|c| project_column(c).chars().count())
        .max()
        .unwrap_or(0);
    let mut out = String::new();
    for canvas in canvases {
        out.push_str(&format!(
            "{:<name_width$}  {:<project_width$}  {}",
            text(canvas, "name"),
            project_column(canvas),
            text(canvas, "id"),
        ));
        if trash {
            out.push_str(&format!(
                "  deleted {} by {}",
                text(canvas, "trashed_at"),
                text(canvas, "trashed_by")
            ));
        }
        out.push('\n');
    }
    out
}

/// `x,y,w,h` (a header of `view`) as `{x, y, width, height}`.
fn rect(text: &str) -> Value {
    let n: Vec<f64> = text
        .split(',')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match n.as_slice() {
        [x, y, width, height] => json!({ "x": x, "y": y, "width": width, "height": height }),
        _ => Value::Null,
    }
}

/// A rectangle as the text output writes it: `x,y,w,h`, to the hundredth.
fn rect_text(rect: &Value) -> String {
    ["x", "y", "width", "height"]
        .iter()
        .map(|k| {
            let n = rect[*k].as_f64().unwrap_or_default();
            format!("{}", (n * 100.0).round() / 100.0)
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder).map_err(|e| Failure {
            code: FAILURE,
            message: format!("cannot create {}: {e}", folder.display()),
        })?;
    }
    std::fs::write(path, bytes).map_err(|e| Failure {
        code: FAILURE,
        message: format!("cannot write {}: {e}", path.display()),
    })
}

/// `view`: the PNG of a Canvas, written, and what it shows.
fn view(client: &Client, arguments: &Arguments) -> Result<Output, Failure> {
    let on_stdout = arguments.out.as_deref() == Some("-");
    if !on_stdout {
        client.on_this_machine("`pdo ext canvas view --out - > <file.png>`")?;
    }
    let found = match arguments.positionals.as_slice() {
        [reference] => client.find(reference, false)?,
        // From a node: its own Canvas.
        [] => {
            let node = client.caller_node().map_err(|f| Failure {
                message: format!(
                    "{}: `pdo ext canvas view <canvas>` (`pdo ext canvas list` lists them)",
                    f.message
                ),
                ..f
            })?;
            client.call(
                Method::GET,
                &format!("/canvases/{}", text(&node, "canvas_id")),
                None,
            )?
        }
        _ => {
            return Err(Failure::usage(
                "expected [<canvas>]; see `pdo ext canvas help`",
            ))
        }
    };
    let id = text(&found, "id");
    let mut path = format!("/canvases/{id}/view");
    if let Some(zone) = &arguments.zone {
        path.push_str(&format!("?zone={}", encode(zone)));
    }
    let raw = client.raw(Method::GET, &path, None)?;
    // One file per Canvas and zone: a new view replaces the last one.
    let name = match &arguments.zone {
        Some(zone) => format!("{id}-zone-{}.png", zone.replace([',', ' '], "_")),
        None => format!("{id}.png"),
    };
    let file = match arguments.out.as_deref() {
        Some(out) if out.ends_with(std::path::is_separator) || client.path(out).is_dir() => {
            client.path(out).join(name)
        }
        Some(out) => client.path(out),
        None => client.views.join(name),
    };
    if !on_stdout {
        write_file(&file, &raw.bytes)?;
    }
    let bounds = rect(&raw.header(view_headers::BOUNDS));
    let area = rect(&raw.header(view_headers::AREA));
    let scale: f64 = raw.header(view_headers::SCALE).parse().unwrap_or(1.0);
    let scene_version: i64 = raw.header(view_headers::SCENE_VERSION).parse().unwrap_or(0);
    let current: i64 = raw
        .header(view_headers::CURRENT_VERSION)
        .parse()
        .unwrap_or(scene_version);
    let pixels: Vec<u32> = raw
        .header(view_headers::PIXELS)
        .split(',')
        .filter_map(|n| n.parse().ok())
        .collect();
    let (width, height) = match pixels.as_slice() {
        [width, height] => (*width, *height),
        _ => (0, 0),
    };
    let written = match on_stdout {
        true => "on the standard output".to_string(),
        false => file.display().to_string(),
    };
    let mut out = format!(
        "Image: {written} ({width}x{height} px)\nCanvas \"{}\", bounds {} (x,y,w,h in canvas coordinates)\n",
        text(&found, "name"),
        rect_text(&bounds),
    );
    if arguments.zone.is_some() {
        out.push_str(&format!(
            "Zone {}, enlarged {}x\n",
            rect_text(&area),
            (scale * 100.0).round() / 100.0
        ));
    }
    if scene_version < current {
        out.push_str(&format!(
            "Note: the image shows version {scene_version} of the scene, which is at {current}: \
             a browser draws it when it saves the scene.\n"
        ));
    }
    Ok(Output {
        bytes: on_stdout.then_some(raw.bytes),
        json: json!({
            "path": (!on_stdout).then(|| file.to_string_lossy()),
            "canvas_id": id,
            "name": found["name"],
            "bounds": bounds,
            "area": area,
            "zone": arguments.zone.is_some(),
            "scale": scale,
            "width": width,
            "height": height,
            "scene_version": scene_version,
            "canvas_scene_version": current,
            "stale": scene_version < current,
        }),
        text: out,
    })
}

/// `export`: a Canvas as a PNG, an SVG or a `.excalidraw` file.
fn export(client: &Client, arguments: &Arguments) -> Result<Output, Failure> {
    let [reference] = arguments.exactly("<canvas>", 1)? else {
        unreachable!()
    };
    let format = arguments
        .format
        .as_deref()
        .ok_or_else(|| Failure::usage("export needs --format png, svg or excalidraw"))?;
    if arguments.out.as_deref() != Some("-") {
        client.on_this_machine(
            "`pdo ext canvas export <canvas> --format <format> --out - > <file>`",
        )?;
    }
    let found = client.find(reference, false)?;
    let id = text(&found, "id");
    let raw = client.raw(
        Method::GET,
        &format!("/canvases/{id}/export?format={}", encode(format)),
        None,
    )?;
    let out = arguments.out.as_deref().unwrap_or(".");
    if out == "-" {
        return Ok(Output {
            bytes: Some(raw.bytes),
            json: Value::Null,
            text: String::new(),
        });
    }
    let name = crate::application::ExportFormat::parse(format)
        .map(|f| crate::application::file_name(&text(&found, "name"), f))
        .map_err(|e| Failure::usage(e.to_string()))?;
    let mut file = client.path(out);
    if out.ends_with(std::path::is_separator) || file.is_dir() {
        file = file.join(name);
    }
    write_file(&file, &raw.bytes)?;
    Ok(Output {
        bytes: None,
        json: json!({
            "path": file.to_string_lossy(),
            "canvas_id": id,
            "name": found["name"],
            "format": format.to_ascii_lowercase(),
            "size": raw.bytes.len(),
        }),
        text: format!(
            "Exported \"{}\" to {} ({} bytes)\n",
            text(&found, "name"),
            file.display(),
            raw.bytes.len()
        ),
    })
}

/// Where a node stands, in words: what it waits for when it does.
fn standing(node: &Value) -> String {
    let session = &node["session"];
    let set_aside = &session["set_aside"];
    if set_aside.is_object() {
        return match set_aside["phase"].as_str() {
            Some("waiting") => "set aside, waiting for a place to resume",
            Some("resuming") => "resuming",
            _ => "set aside",
        }
        .to_string();
    }
    if session["waiting"].is_object() {
        return "waiting for a place".to_string();
    }
    text(node, "state").replace('_', " ")
}

/// A node's line: its name, state and id.
fn node_line(node: &Value) -> String {
    format!(
        "{}  {}  {}",
        text(node, "name"),
        standing(node),
        text(node, "id")
    )
}

/// Where a node works, as a line; empty when nothing says more than « a
/// folder ».
fn place_line(node: &Value) -> String {
    let place = &node["place"];
    match place["kind"].as_str() {
        Some("copy") => format!(
            "Copy of: {}{}\n",
            place["repository"]
                .as_str()
                .unwrap_or("the project's primary repository"),
            place["branch"]
                .as_str()
                .map(|branch| format!(", from {branch}"))
                .unwrap_or_default()
        ),
        Some("empty") => "Folder: an empty one of its own\n".to_string(),
        _ => place["path"]
            .as_str()
            .map(|path| format!("Folder: {path}\n"))
            .unwrap_or_default(),
    }
}

/// What a node is now, in a sentence.
fn node_text(verb: &str, node: &Value) -> String {
    let mut out = format!(
        "{verb} agent \"{}\": {}\n{}",
        text(node, "name"),
        standing(node),
        place_line(node)
    );
    for (said, value) in [
        ("Why", &node["session"]["waiting"]["reason"]),
        ("Remedy", &node["session"]["waiting"]["remedy"]),
        ("Refused", &node["session"]["set_aside"]["refusal"]),
    ] {
        if let Some(value) = value.as_str() {
            out.push_str(&format!("{said}: {value}\n"));
        }
    }
    out.push_str(&format!("Node: {}\n", text(node, "id")));
    out
}

impl Client<'_> {
    /// The nodes of `canvas_id`, or of every Canvas the caller may read.
    fn nodes(&self, canvas_id: Option<&str>) -> Result<Vec<Value>, Failure> {
        let canvases = match canvas_id {
            Some(id) => vec![id.to_string()],
            None => self
                .call(Method::GET, "/canvases", None)?
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|c| text(c, "id"))
                .collect(),
        };
        let mut nodes = Vec::new();
        for id in canvases {
            let list = self.call(Method::GET, &format!("/canvases/{id}/nodes"), None)?;
            nodes.extend(list.as_array().cloned().unwrap_or_default());
        }
        Ok(nodes)
    }

    /// The node `reference` names: an id, or an exact name (in the Canvas
    /// `canvas` names, if given).
    fn find_node(&self, reference: &str, canvas: Option<&str>) -> Result<Value, Failure> {
        if canvas.is_none() {
            if let Ok(node) = self.call(Method::GET, &format!("/nodes/{}", encode(reference)), None)
            {
                return Ok(node);
            }
        }
        let canvas_id = canvas
            .map(|c| self.find(c, false).map(|c| text(&c, "id")))
            .transpose()?;
        let nodes = self.nodes(canvas_id.as_deref())?;
        if let Some(found) = nodes.iter().find(|n| n["id"] == reference) {
            return Ok(found.clone());
        }
        let named: Vec<&Value> = nodes.iter().filter(|n| n["name"] == reference).collect();
        match named.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err(Failure {
                code: NOT_FOUND,
                message: format!("no node `{reference}`"),
            }),
            several => Err(Failure::usage(format!(
                "{} nodes are named `{reference}`: give its id, or --canvas ({})",
                several.len(),
                several
                    .iter()
                    .filter_map(|n| n["id"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }
}

/// A text given: as is, or the standard input for `-`.
fn given(text: &Option<String>, stdin: &[u8]) -> Option<String> {
    text.as_ref().map(|text| match text.as_str() {
        "-" => String::from_utf8_lossy(stdin).into_owned(),
        _ => text.clone(),
    })
}

impl Arguments {
    /// The form of a node the flags give: only what they say.
    fn node_form(&self, stdin: &[u8]) -> Value {
        let mut form = serde_json::Map::new();
        for (key, value) in [
            ("kind", &self.kind),
            ("name", &self.name),
            ("folder", &self.folder),
            ("repository", &self.repository),
            ("branch", &self.branch),
            ("harness", &self.harness),
            ("model", &self.model),
            ("effort", &self.effort),
        ] {
            if let Some(value) = value {
                form.insert(key.into(), json!(value));
            }
        }
        if self.no_repository {
            form.insert("no_repository".into(), json!(true));
        }
        if let Some(prompt) = given(&self.prompt, stdin) {
            form.insert("prompt".into(), json!(prompt));
        }
        Value::Object(form)
    }
}

/// `node …`: the nodes of a Canvas, and their gestures.
fn node(client: &Client, arguments: &Arguments) -> Result<Output, Failure> {
    let Some((verb, rest)) = arguments.positionals.split_first() else {
        return Err(Failure::usage(
            "expected node list|create|start|terminate|relaunch|resume|configure; see `pdo ext canvas help`",
        ));
    };
    let one = |names: &str| -> Result<&String, Failure> {
        match rest {
            [one] => Ok(one),
            _ => Err(Failure::usage(format!(
                "expected node {verb} {names}; see `pdo ext canvas help`"
            ))),
        }
    };
    let gesture = |path: &str, body: Option<Value>, done: &str| -> Result<Output, Failure> {
        let found = client.find_node(one("<node>")?, arguments.canvas.as_deref())?;
        let node = client.call(
            if path.is_empty() {
                Method::PATCH
            } else {
                Method::POST
            },
            &format!("/nodes/{}{path}", text(&found, "id")),
            body,
        )?;
        Ok(Output {
            bytes: None,
            text: node_text(done, &node),
            json: node,
        })
    };
    match verb.as_str() {
        "list" => {
            let canvas_id = match rest {
                [] => None,
                [reference] => Some(text(&client.find(reference, false)?, "id")),
                _ => return Err(Failure::usage("expected node list [<canvas>]")),
            };
            let nodes = client.nodes(canvas_id.as_deref())?;
            let text = if nodes.is_empty() {
                "No node yet.\n".to_string()
            } else {
                nodes.iter().map(|n| node_line(n) + "\n").collect()
            };
            Ok(Output {
                bytes: None,
                text,
                json: Value::Array(nodes),
            })
        }
        "create" => {
            let found = client.find(one("<canvas>")?, false)?;
            let id = text(&found, "id");
            let mut node = client.call(
                Method::POST,
                &format!("/canvases/{id}/nodes"),
                Some(arguments.node_form(client.stdin)),
            )?;
            let mut done = "Posed";
            if arguments.start {
                node = client.call(
                    Method::POST,
                    &format!("/nodes/{}/start", text(&node, "id")),
                    None,
                )?;
                done = "Started";
            }
            Ok(Output {
                bytes: None,
                text: format!(
                    "{}Canvas: \"{}\"\n",
                    node_text(done, &node),
                    text(&found, "name")
                ),
                json: node,
            })
        }
        "start" => gesture("/start", None, "Started"),
        "terminate" => gesture("/terminate", None, "Terminated"),
        "relaunch" => gesture("/relaunch", None, "Relaunched"),
        "resume" => {
            let answer = given(&arguments.answer, client.stdin);
            gesture("/resume", Some(json!({ "answer": answer })), "Resumed")
        }
        "configure" => {
            let mut form = arguments.node_form(client.stdin);
            if let Value::Object(map) = &mut form {
                for fixed in ["kind", "folder", "repository", "branch", "no_repository"] {
                    map.remove(fixed);
                }
            }
            if form.as_object().is_some_and(|m| m.is_empty()) {
                return Err(Failure::usage(
                    "node configure needs --name, --harness, --model, --effort or --prompt",
                ));
            }
            gesture("", Some(form), "Configured")
        }
        other => Err(Failure::usage(format!(
            "unknown command `node {other}`; see `pdo ext canvas help`"
        ))),
    }
}

/// The image `send` takes, and the name of its file: read from the standard
/// input for `-`, else from a file of the daemon's machine.
fn image_to_send(
    client: &Client,
    arguments: &Arguments,
    image: &str,
) -> Result<(Vec<u8>, String), Failure> {
    let too_large = |what: &str| {
        Failure::usage(format!(
            "{what} is larger than {} MB",
            SEND_MAX / 1024 / 1024
        ))
    };
    if image == "-" {
        if client.stdin.is_empty() {
            return Err(Failure::usage("the standard input holds no image"));
        }
        if client.stdin.len() > SEND_MAX {
            return Err(too_large("the standard input"));
        }
        return Ok((
            client.stdin.to_vec(),
            arguments.name.clone().unwrap_or_default(),
        ));
    }
    client.on_this_machine("`pdo ext canvas send <node> - < <image>`")?;
    let file = client.path(image);
    let unreadable =
        |e: std::io::Error| Failure::usage(format!("cannot read {}: {e}", file.display()));
    if std::fs::metadata(&file).map_err(unreadable)?.len() > SEND_MAX as u64 {
        return Err(too_large(&file.display().to_string()));
    }
    let bytes = std::fs::read(&file).map_err(unreadable)?;
    let name = arguments.name.clone().unwrap_or_else(|| {
        file.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    Ok((bytes, name))
}

/// `send`: an image of the caller's into the prompt of a node.
fn send(client: &Client, arguments: &Arguments) -> Result<Output, Failure> {
    let [reference, image] = arguments.exactly("<node> <image>", 2)? else {
        unreachable!()
    };
    let found = client.find_node(reference, arguments.canvas.as_deref())?;
    let (bytes, name) = image_to_send(client, arguments, image)?;
    let raw = client.request(
        Method::POST,
        &format!("/nodes/{}/send?name={}", text(&found, "id"), encode(&name)),
        Some(("application/octet-stream", bytes)),
    )?;
    let sent: Value = serde_json::from_slice(&raw.bytes).unwrap_or(Value::Null);
    let dropped = sent["path"]
        .as_str()
        .or_else(|| sent["file"].as_str())
        .unwrap_or_default();
    Ok(Output {
        bytes: None,
        text: format!(
            "Dropped {dropped} into the prompt of \"{}\", not submitted\nNode: {}\n",
            text(&sent["node"], "name"),
            text(&sent["node"], "id"),
        ),
        json: sent,
    })
}

/// `image`: an image sent to a node, the caller's by default, on the standard
/// output.
fn image(client: &Client, arguments: &Arguments) -> Result<Output, Failure> {
    let [file] = arguments.exactly("<file>", 1)? else {
        unreachable!()
    };
    let node = match &arguments.node {
        Some(reference) => client.find_node(reference, arguments.canvas.as_deref())?,
        None => client.caller_node().map_err(|f| Failure {
            message: "this call does not come from a canvas node: name the one the image was \
                          sent to, `pdo ext canvas image <file> --node <node>`"
                .to_string(),
            ..f
        })?,
    };
    let raw = client.raw(
        Method::GET,
        &format!("/nodes/{}/images/{}", text(&node, "id"), encode(file)),
        None,
    )?;
    Ok(Output {
        bytes: Some(raw.bytes),
        json: Value::Null,
        text: String::new(),
    })
}

fn run(client: &Client, args: &[String]) -> Result<Output, Failure> {
    let Some((command, rest)) = args.split_first() else {
        return Ok(Output {
            bytes: None,
            json: json!({ "help": HELP }),
            text: HELP.to_string(),
        });
    };
    let arguments = Arguments::parse(rest)?;
    match command.as_str() {
        "help" | "--help" | "-h" => Ok(Output {
            bytes: None,
            json: json!({ "help": HELP }),
            text: HELP.to_string(),
        }),
        "list" => {
            arguments.exactly("no argument", 0)?;
            let mut path = if arguments.trash {
                "/trash"
            } else {
                "/canvases"
            }
            .to_string();
            if arguments.none {
                path.push_str("?project=none");
            } else if let Some(project) = &arguments.project {
                path.push_str(&format!("?project={}", encode(project)));
            }
            let list = client.call(Method::GET, &path, None)?;
            let canvases = list.as_array().cloned().unwrap_or_default();
            Ok(Output {
                bytes: None,
                text: table(&canvases, arguments.trash),
                json: list,
            })
        }
        "create" => {
            let [name] = arguments.exactly("<name>", 1)? else {
                unreachable!()
            };
            let canvas = client.call(
                Method::POST,
                "/canvases",
                Some(json!({ "name": name, "project_id": arguments.project })),
            )?;
            Ok(Output {
                bytes: None,
                text: format!(
                    "Created canvas \"{}\" {}: {}\nLink: {}\n",
                    text(&canvas, "name"),
                    place(&canvas),
                    text(&canvas, "id"),
                    text(&canvas, "link")
                ),
                json: canvas,
            })
        }
        "rename" => {
            let [reference, name] = arguments.exactly("<canvas> <new name>", 2)? else {
                unreachable!()
            };
            let found = client.find(reference, false)?;
            let canvas = client.call(
                Method::PATCH,
                &format!("/canvases/{}", text(&found, "id")),
                Some(json!({ "name": name })),
            )?;
            Ok(Output {
                bytes: None,
                text: format!(
                    "Renamed \"{}\" to \"{}\"\n",
                    text(&found, "name"),
                    text(&canvas, "name")
                ),
                json: canvas,
            })
        }
        "attach" => {
            let project = match (arguments.none, arguments.positionals.as_slice()) {
                (true, [_]) => None,
                (false, [_, project]) => Some(project.clone()),
                _ => {
                    return Err(Failure::usage(
                        "expected <canvas> <project-id>, or <canvas> --none",
                    ))
                }
            };
            let found = client.find(&arguments.positionals[0], false)?;
            let canvas = client.call(
                Method::PUT,
                &format!("/canvases/{}/project", text(&found, "id")),
                Some(json!({ "project_id": project })),
            )?;
            Ok(Output {
                bytes: None,
                text: format!(
                    "Canvas \"{}\" is now {}\n",
                    text(&canvas, "name"),
                    place(&canvas)
                ),
                json: canvas,
            })
        }
        "delete" => {
            let [reference] = arguments.exactly("<canvas>", 1)? else {
                unreachable!()
            };
            let found = client.find(reference, false)?;
            let id = text(&found, "id");
            // Its active nodes are terminated with it: said by name.
            let nodes = client.call(Method::GET, &format!("/canvases/{id}/nodes"), None)?;
            let active: Vec<String> = nodes
                .as_array()
                .into_iter()
                .flatten()
                .filter(|n| ACTIVE_STATES.contains(&n["state"].as_str().unwrap_or_default()))
                .map(|n| text(n, "name"))
                .collect();
            let canvas = client.call(Method::POST, &format!("/canvases/{id}/trash"), None)?;
            let ended = if active.is_empty() {
                String::new()
            } else {
                format!("Terminated its active nodes: {}\n", active.join(", "))
            };
            Ok(Output {
                bytes: None,
                text: format!(
                    "Moved \"{}\" to the trash (bring it back: pdo ext canvas restore {id})\n{ended}",
                    text(&canvas, "name")
                ),
                json: canvas,
            })
        }
        "restore" => {
            let [reference] = arguments.exactly("<canvas>", 1)? else {
                unreachable!()
            };
            let found = client.find(reference, true)?;
            let canvas = client.call(
                Method::POST,
                &format!("/canvases/{}/restore", text(&found, "id")),
                None,
            )?;
            Ok(Output {
                bytes: None,
                text: format!(
                    "Restored \"{}\" {}\n",
                    text(&canvas, "name"),
                    place(&canvas)
                ),
                json: canvas,
            })
        }
        "purge" => {
            let [reference] = arguments.exactly("<canvas>", 1)? else {
                unreachable!()
            };
            let found = client.find(reference, true)?;
            let id = text(&found, "id");
            client.call(Method::DELETE, &format!("/canvases/{id}"), None)?;
            Ok(Output {
                bytes: None,
                text: format!("Deleted \"{}\" for good\n", text(&found, "name")),
                json: json!({ "id": id, "name": found["name"], "purged": true }),
            })
        }
        "view" => view(client, &arguments),
        "node" => node(client, &arguments),
        "send" => send(client, &arguments),
        "image" => image(client, &arguments),
        "export" => export(client, &arguments),
        other => Err(Failure::usage(format!(
            "unknown command `{other}`; see `pdo ext canvas help`"
        ))),
    }
}

/// `value` as a query parameter.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Runs one invocation on `router` (the router of `canvas`, not nested);
/// `view` writes its images in `views`.
pub fn execute(router: Router, invocation: &CliInvocation, views: &Path) -> CliOutput {
    let json = invocation.args.iter().any(|a| a == "--json");
    let client = Client {
        router,
        actor: invocation.actor.clone(),
        cwd: invocation.cwd.as_deref(),
        views,
        stdin: &invocation.stdin,
    };
    match run(&client, &invocation.args) {
        Ok(Output {
            bytes: Some(bytes),
            json: said,
            text,
        }) => {
            let mut output = CliOutput::success(bytes);
            output.stderr = match json && !said.is_null() {
                true => format!("{said}\n"),
                false => text,
            }
            .into_bytes();
            output
        }
        Ok(output) if json => CliOutput::success(format!(
            "{}\n",
            serde_json::to_string_pretty(&output.json).unwrap_or_default()
        )),
        Ok(output) => CliOutput::success(output.text),
        Err(failure) => CliOutput::failure(failure.code, format!("canvas: {}\n", failure.message)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_id_is_escaped_in_a_query() {
        assert_eq!(encode("prj-1"), "prj-1");
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }

    #[test]
    fn flags_are_read_wherever_they_are() {
        let args: Vec<String> = ["Sketch", "--project", "p1", "--json"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let parsed = Arguments::parse(&args).unwrap();
        assert_eq!(parsed.positionals, vec!["Sketch"]);
        assert_eq!(parsed.project.as_deref(), Some("p1"));
        assert!(parsed.json);
        assert!(Arguments::parse(&["--nope".to_string()]).is_err());
    }
}

//! The CLI of `canvas` (`pdo ext canvas …`) at the seam the core calls:
//! `run_cli` with argv and the caller's Actor, on a temporary database and
//! the fake Host. One command per gesture of the sidebar; the output (text,
//! `--json`), the exit code and the state read back through the API.

mod common;

use std::sync::Arc;

use common::{start, user, Client, FakeHost, Role};
use pdo_ext_canvas::Canvas;
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{Actor, CliInvocation, Extension};

struct Cli {
    canvas: Arc<Canvas>,
    host: Arc<FakeHost>,
    api: Client,
}

struct Output {
    code: u8,
    stdout: String,
    /// The standard output as written (`export --out -`).
    bytes: Vec<u8>,
    stderr: String,
}

impl Output {
    fn ok(self) -> Self {
        assert_eq!(
            self.code, 0,
            "stdout {:?}, stderr {:?}",
            self.stdout, self.stderr
        );
        self
    }

    fn json(&self) -> Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("stdout is no JSON ({e}): {:?}", self.stdout))
    }
}

impl Cli {
    fn new(folder: &std::path::Path) -> Self {
        let host = Arc::new(FakeHost::default());
        let (canvas, router) = start(folder, host.clone());
        Self {
            canvas,
            host,
            api: Client::new(router),
        }
    }

    async fn run_as(&self, actor: Actor, args: &[&str]) -> Output {
        let invocation =
            CliInvocation::new(args.iter().map(|a| a.to_string()).collect(), "", actor);
        self.invoke(invocation).await
    }

    /// `args`, run from the folder `cwd`.
    async fn run_in(&self, cwd: &std::path::Path, args: &[&str]) -> Output {
        let invocation = CliInvocation::new(
            args.iter().map(|a| a.to_string()).collect(),
            "",
            Actor::LocalOperator,
        )
        .with_cwd(cwd);
        self.invoke(invocation).await
    }

    async fn invoke(&self, invocation: CliInvocation) -> Output {
        let canvas = self.canvas.clone();
        // The core calls `run_cli` on a blocking thread of its runtime.
        let output = tokio::task::spawn_blocking(move || canvas.run_cli(&invocation))
            .await
            .unwrap();
        Output {
            code: output.code,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            bytes: output.stdout,
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }

    async fn run(&self, args: &[&str]) -> Output {
        self.run_as(
            Actor::Agent {
                run_id: "r1".into(),
                node_id: "coder".into(),
            },
            args,
        )
        .await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_gesture_of_the_sidebar_has_its_command() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.host.project("prj-1", "pdo-extensions");

    let empty = cli.run(&["list"]).await.ok();
    assert_eq!(empty.stdout, "No canvas yet.\n");

    let created = cli
        .run(&["create", "Agent cockpit", "--project", "prj-1", "--json"])
        .await
        .ok()
        .json();
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["created_by"], "agent:r1/coder");
    assert_eq!(created["link"], format!("#/ext/canvas/topbar/end/{id}"));
    let text = cli.run(&["create", "Scratchpad"]).await.ok().stdout;
    assert!(
        text.starts_with("Created canvas \"Scratchpad\" in no project: "),
        "{text}"
    );

    // `list` shows each Canvas with its Projet.
    let list = cli.run(&["list"]).await.ok().stdout;
    let lines: Vec<&str> = list.lines().collect();
    assert_eq!(lines.len(), 2, "{list}");
    assert!(
        lines[0].starts_with("Agent cockpit  pdo-extensions"),
        "{list}"
    );
    assert!(lines[0].ends_with(&id), "{list}");
    assert!(lines[1].starts_with("Scratchpad     No project"), "{list}");
    let json = cli
        .run(&["list", "--project", "prj-1", "--json"])
        .await
        .ok()
        .json();
    assert_eq!(json.as_array().unwrap().len(), 1);
    assert_eq!(json[0]["project_name"], "pdo-extensions");
    let none = cli
        .run(&["list", "--no-project", "--json"])
        .await
        .ok()
        .json();
    assert_eq!(none[0]["name"], "Scratchpad");

    // A Canvas by its name or its id.
    let renamed = cli
        .run(&["rename", "Scratchpad", "Sketches", "--json"])
        .await
        .ok()
        .json();
    assert_eq!(renamed["name"], "Sketches");
    let attached = cli.run(&["attach", "Sketches", "prj-1"]).await.ok().stdout;
    assert_eq!(attached, "Canvas \"Sketches\" is now in pdo-extensions\n");
    let detached = cli
        .run(&["attach", &id, "--none", "--json"])
        .await
        .ok()
        .json();
    assert_eq!(detached["project_id"], Value::Null);

    // The Trash.
    let deleted = cli.run(&["delete", "Sketches"]).await.ok().stdout;
    assert!(
        deleted.starts_with("Moved \"Sketches\" to the trash"),
        "{deleted}"
    );
    let trash = cli.run(&["list", "--trash"]).await.ok().stdout;
    assert!(trash.starts_with("Sketches"), "{trash}");
    assert!(trash.contains("by agent:r1/coder"), "{trash}");
    let missing = cli.run(&["rename", "Sketches", "x"]).await;
    assert_eq!(missing.code, 4, "not among the active canvases");
    let restored = cli.run(&["restore", "Sketches"]).await.ok().stdout;
    assert_eq!(restored, "Restored \"Sketches\" in pdo-extensions\n");
    cli.run(&["delete", "Sketches"]).await.ok();
    let purged = cli.run(&["purge", "Sketches", "--json"]).await.ok().json();
    assert_eq!(purged["purged"], true);
    assert_eq!(
        cli.run(&["list", "--trash"]).await.ok().stdout,
        "The trash is empty.\n"
    );
    assert_eq!(
        cli.api.names("/ext/canvas/v1/canvases").await,
        vec!["Agent cockpit"]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refusal_a_typo_and_an_ambiguity_have_their_exit_code() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.run(&["create", "Twin", "--project", "prj-1"])
        .await
        .ok();
    cli.run(&["create", "Twin"]).await.ok();

    let ambiguous = cli.run(&["rename", "Twin", "x"]).await;
    assert_eq!(ambiguous.code, 2);
    assert!(
        ambiguous.stderr.contains("2 canvases are named `Twin`"),
        "{}",
        ambiguous.stderr
    );
    assert_eq!(cli.run(&["frobnicate"]).await.code, 2);
    assert_eq!(cli.run(&["create"]).await.code, 2);
    assert_eq!(cli.run(&["list", "--bogus"]).await.code, 2);
    assert_eq!(cli.run(&["delete", "Nope"]).await.code, 4);
    assert!(cli
        .run(&["help"])
        .await
        .ok()
        .stdout
        .contains("pdo ext canvas list"));

    let dev = user("dev");
    cli.host.member(&dev, "prj-1", Role::Developer);
    let twin = cli
        .run_as(dev.clone(), &["list", "--json"])
        .await
        .ok()
        .json();
    assert_eq!(twin.as_array().unwrap().len(), 1, "only its project's");
    let id = twin[0]["id"].as_str().unwrap().to_string();
    cli.run_as(dev.clone(), &["delete", &id]).await.ok();
    let refused = cli.run_as(dev, &["purge", &id]).await;
    assert_eq!(refused.code, 3, "{}", refused.stderr);
    assert!(
        refused.stderr.starts_with(&format!(
            "canvas: {} (missing right in prj-1)",
            common::refused_in("prj-1")
        )),
        "{}",
        refused.stderr
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn view_writes_the_png_of_a_canvas_and_gives_its_bounds() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    let id = cli.api.canvas("Funnel", None).await;

    // No browser drew it yet.
    let none = cli.run(&["view", "Funnel"]).await;
    assert_eq!(none.code, 4, "{}", none.stderr);
    assert!(none.stderr.contains("has no image yet"), "{}", none.stderr);

    common::draw(&cli.api, &id).await;
    let view = cli.run(&["view", "Funnel", "--json"]).await.ok().json();
    let path = folder.path().join("views").join(format!("{id}.png"));
    assert_eq!(view["path"], path.to_string_lossy().as_ref());
    assert_eq!(
        view["bounds"],
        json!({ "x": -100.0, "y": 50.0, "width": 420.0, "height": 180.0 })
    );
    assert_eq!(
        (view["width"].as_f64(), view["height"].as_f64()),
        (Some(840.0), Some(360.0))
    );
    assert_eq!(view["stale"], false);
    let png = std::fs::read(&path).unwrap();
    assert!(png.starts_with(b"\x89PNG"));

    let text = cli.run(&["view", &id]).await.ok().stdout;
    assert_eq!(
        text,
        format!(
            "Image: {} (840x360 px)\nCanvas \"Funnel\", bounds -100,50,420,180 \
             (x,y,w,h in canvas coordinates)\n",
            path.display()
        )
    );

    // A zone around the text, enlarged.
    let zone = cli
        .run(&["view", "Funnel", "--zone", "-70,100,220,40"])
        .await
        .ok()
        .stdout;
    let zone_path = folder
        .path()
        .join("views")
        .join(format!("{id}-zone--70_100_220_40.png"));
    assert!(
        zone.starts_with(&format!("Image: {} (1760x320 px)\n", zone_path.display())),
        "{zone}"
    );
    assert!(
        zone.contains("Zone -70,100,220,40, enlarged 8x\n"),
        "{zone}"
    );
    assert!(zone_path.exists());

    let off = cli.run(&["view", "Funnel", "--zone=5000,0,10,10"]).await;
    assert_eq!(off.code, 2);
    assert_eq!(
        off.stderr,
        "canvas: the zone 5000,0,10,10 is outside the canvas, whose bounds are \
         -100,50,420,180 (x,y,w,h)\n"
    );

    // `--out`, from where the caller is.
    let here = tempfile::tempdir().unwrap();
    cli.run_in(here.path(), &["view", "Funnel", "--out", "shot.png"])
        .await
        .ok();
    assert!(here.path().join("shot.png").exists());
    cli.run_in(here.path(), &["view", "Funnel", "--out", "."])
        .await
        .ok();
    assert!(here.path().join(format!("{id}.png")).exists(), "a folder");

    // The scene changed since: said.
    cli.api
        .post(
            &format!("/ext/canvas/v1/canvases/{id}/scene"),
            json!({ "elements": [common::element("r9", "ellipse", 1, 1, "a5")] }),
        )
        .await;
    let stale = cli.run(&["view", "Funnel"]).await.ok().stdout;
    assert!(
        stale.contains("Note: the image shows version 1 of the scene, which is at 2"),
        "{stale}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn export_writes_png_svg_and_excalidraw_files() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    let id = cli.api.canvas("Funnel", None).await;
    common::draw(&cli.api, &id).await;
    let here = tempfile::tempdir().unwrap();

    let png = cli
        .run_in(here.path(), &["export", "Funnel", "--format", "png"])
        .await
        .ok()
        .stdout;
    let png_path = here.path().join("Funnel.png");
    assert!(
        png.starts_with(&format!("Exported \"Funnel\" to {} (", png_path.display())),
        "{png}"
    );
    assert!(std::fs::read(&png_path).unwrap().starts_with(b"\x89PNG"));

    std::fs::create_dir(here.path().join("out")).unwrap();
    let svg = cli
        .run_in(
            here.path(),
            &[
                "export", "Funnel", "--format", "svg", "--out", "out", "--json",
            ],
        )
        .await
        .ok()
        .json();
    assert_eq!(
        svg["path"],
        here.path()
            .join("out/Funnel.svg")
            .to_string_lossy()
            .as_ref()
    );
    let written = std::fs::read_to_string(here.path().join("out/Funnel.svg")).unwrap();
    assert!(
        written.starts_with("<svg") && written.contains("@font-face"),
        "{written:.200}"
    );

    cli.run_in(
        here.path(),
        &[
            "export",
            "Funnel",
            "--format=excalidraw",
            "--out",
            "copy.excalidraw",
        ],
    )
    .await
    .ok();
    let file: Value =
        serde_json::from_slice(&std::fs::read(here.path().join("copy.excalidraw")).unwrap())
            .unwrap();
    assert_eq!(file["type"], "excalidraw");
    assert_eq!(file["elements"][0]["id"], "r1");

    // On the standard output, as is.
    let piped = cli
        .run(&["export", "Funnel", "--format", "png", "--out", "-"])
        .await
        .ok();
    assert!(piped.bytes.starts_with(b"\x89PNG"));

    let usage = cli.run(&["export", "Funnel"]).await;
    assert_eq!(usage.code, 2);
    assert!(usage.stderr.contains("--format"), "{}", usage.stderr);
    let unknown = cli.run(&["export", "Funnel", "--format", "pdf"]).await;
    assert_eq!(unknown.code, 2, "{}", unknown.stderr);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_nodes_of_a_canvas_are_posed_started_and_ended_from_the_cli() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.host.repository("prj-1", "/code/app");
    cli.run(&["create", "Cockpit", "--project", "prj-1"])
        .await
        .ok();

    assert_eq!(
        cli.run(&["node", "list"]).await.ok().stdout,
        "No node yet.\n"
    );
    let posed = cli
        .run(&[
            "node", "create", "Cockpit", "--name", "Infra", "--model", "opus", "--json",
        ])
        .await
        .ok()
        .json();
    assert_eq!(posed["state"], "not_started");
    assert_eq!(posed["config"]["model"], "opus");
    let id = posed["id"].as_str().unwrap().to_string();

    let started = cli.run(&["node", "start", "Infra"]).await.ok().stdout;
    assert_eq!(
        started,
        format!("Started agent \"Infra\": running\nFolder: /code/app\nNode: {id}\n")
    );
    let list = cli.run(&["node", "list", "Cockpit"]).await.ok().stdout;
    assert_eq!(list, format!("Infra  running  {id}\n"));

    // The prompt from the standard input; applied at the next relaunch.
    let invocation = CliInvocation::new(
        [
            "node",
            "configure",
            &id,
            "--prompt",
            "-",
            "--effort",
            "low",
            "--json",
        ]
        .iter()
        .map(|a| a.to_string())
        .collect(),
        "Watch the CI",
        Actor::LocalOperator,
    );
    let configured = cli.invoke(invocation).await.ok().json();
    assert_eq!(configured["config"]["prompt"], "Watch the CI");
    assert_eq!(configured["config"]["effort"], "low");

    let ended = cli
        .run(&["node", "terminate", &id, "--json"])
        .await
        .ok()
        .json();
    assert_eq!(ended["state"], "ended");
    let relaunched = cli.run(&["node", "relaunch", "Infra"]).await.ok().stdout;
    assert!(
        relaunched.starts_with("Relaunched agent \"Infra\": running"),
        "{relaunched}"
    );

    // One started at once; a folder of one's choice is refused to a Developer.
    let second = cli
        .run(&["node", "create", "Cockpit", "--start", "--json"])
        .await
        .ok()
        .json();
    assert_eq!(second["name"], "Agent 1");
    assert_eq!(second["state"], "running");
    let dev = user("dana");
    cli.host.member(&dev, "prj-1", Role::Developer);
    let refused = cli
        .run_as(dev, &["node", "create", "Cockpit", "--folder", "/etc"])
        .await;
    assert_eq!(refused.code, 3, "{}", refused.stderr);
    let gone = cli
        .run(&["node", "create", "Cockpit", "--kind", "terminal"])
        .await;
    assert_eq!(gone.code, 2, "{}", gone.stderr);
    assert!(
        gone.stderr.contains("no longer opens a terminal"),
        "{}",
        gone.stderr
    );

    let usage = cli.run(&["node", "start"]).await;
    assert_eq!(usage.code, 2);
    let unknown = cli.run(&["node", "start", "Nobody"]).await;
    assert_eq!(unknown.code, 4);
    assert_eq!(cli.run(&["node", "dance"]).await.code, 2);

    // The canvas to the trash: its active nodes terminated, by name.
    let deleted = cli.run(&["delete", "Cockpit"]).await.ok().stdout;
    let (moved, ended) = deleted.split_once('\n').unwrap();
    assert!(
        moved.starts_with("Moved \"Cockpit\" to the trash"),
        "{deleted}"
    );
    assert_eq!(ended, "Terminated its active nodes: Infra, Agent 1\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn view_without_a_canvas_shows_the_canvas_of_the_node_it_comes_from() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    let canvas = cli.api.canvas("Cockpit", None).await;
    common::draw(&cli.api, &canvas).await;
    let node = cli
        .run(&["node", "create", "Cockpit", "--start", "--json"])
        .await
        .ok()
        .json();
    let session = node["session"]["id"].as_str().unwrap();

    let agent = Actor::Identified {
        namespace: "iam".into(),
        id: format!("u-1@{session}"),
    };
    let view = cli.run_as(agent, &["view", "--json"]).await.ok().json();
    assert_eq!(view["canvas_id"], canvas);
    assert!(std::path::Path::new(view["path"].as_str().unwrap()).exists());

    // From anywhere else: name the canvas.
    let elsewhere = cli.run(&["view"]).await;
    assert_eq!(elsewhere.code, 4);
    assert!(
        elsewhere.stderr.contains("pdo ext canvas view <canvas>"),
        "{}",
        elsewhere.stderr
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn send_drops_an_image_into_the_prompt_of_an_agent() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.run(&["create", "Cockpit", "--project", "prj-1"])
        .await
        .ok();
    let node = cli
        .run(&[
            "node", "create", "Cockpit", "--name", "Infra", "--start", "--json",
        ])
        .await
        .ok()
        .json();
    let id = node["id"].as_str().unwrap().to_string();
    let shots = tempfile::tempdir().unwrap();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-tasks";
    std::fs::write(shots.path().join("tasks.png"), png).unwrap();

    // The image named from the caller's folder, the node by its name.
    let sent = cli
        .run_in(shots.path(), &["send", "Infra", "tasks.png"])
        .await
        .ok();
    let typed = cli.host.typed(&id);
    assert_eq!(typed.len(), 1);
    let path = typed[0].1.trim_end().to_string();
    assert!(
        path.starts_with(folder.path().join("sends").to_str().unwrap()),
        "{path}"
    );
    assert!(path.contains("/tasks-"), "{path}");
    assert_eq!(std::fs::read(&path).unwrap(), png);
    assert_eq!(
        sent.stdout,
        format!("Dropped {path} into the prompt of \"Infra\", not submitted\nNode: {id}\n")
    );

    let json = cli
        .run(&[
            "send",
            &id,
            shots.path().join("tasks.png").to_str().unwrap(),
            "--json",
        ])
        .await
        .ok()
        .json();
    assert_eq!(json["node"]["name"], "Infra");
    assert!(json["path"].as_str().unwrap().ends_with(".png"));

    // A refusal of the core, a file that is no image, one missing, a typo.
    cli.host.member(&user("rae"), "prj-1", Role::Reader);
    let refused = cli
        .run_as(
            user("rae"),
            &[
                "send",
                &id,
                shots.path().join("tasks.png").to_str().unwrap(),
            ],
        )
        .await;
    assert_eq!(refused.code, 3, "{}", refused.stderr);
    std::fs::write(shots.path().join("notes.txt"), "todo").unwrap();
    let text = cli
        .run_in(shots.path(), &["send", "Infra", "notes.txt"])
        .await;
    assert_eq!(text.code, 2, "{}", text.stderr);
    let missing = cli
        .run_in(shots.path(), &["send", "Infra", "nope.png"])
        .await;
    assert_eq!(missing.code, 2, "{}", missing.stderr);
    assert!(missing.stderr.contains("nope.png"), "{}", missing.stderr);
    assert_eq!(cli.run(&["send", "Infra"]).await.code, 2);
    assert_eq!(cli.run(&["send", "Nobody", "x.png"]).await.code, 4);
    assert_eq!(cli.host.typed(&id).len(), 2);
}

/// The agent of the session of `node`, as the core names it.
fn agent_of(node: &Value) -> Actor {
    Actor::Agent {
        run_id: node["session"]["run_id"].as_str().unwrap().into(),
        node_id: "__session__".into(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn away_from_the_machine_an_agent_reads_and_sends_through_the_standard_streams() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.host.refuse_paths(true);
    cli.host.repository("prj-1", "/code/app");
    let canvas = cli.api.canvas("Cockpit", Some("prj-1")).await;
    common::draw(&cli.api, &canvas).await;
    let node = cli
        .run(&["node", "create", "Cockpit", "--start", "--json"])
        .await
        .ok()
        .json();
    let agent = agent_of(&node);

    // The canvas seen: the PNG on the standard output, its bounds beside it.
    let seen = cli
        .run_as(agent.clone(), &["view", "--out", "-"])
        .await
        .ok();
    assert!(seen.bytes.starts_with(b"\x89PNG"), "{:?}", seen.stdout);
    assert!(
        seen.stderr.contains("bounds -100,50,420,180"),
        "{}",
        seen.stderr
    );
    let zone = cli
        .run_as(
            agent.clone(),
            &["view", "--zone", "-90,60,50,50", "--out", "-"],
        )
        .await
        .ok();
    assert!(zone.bytes.starts_with(b"\x89PNG"));
    assert!(zone.stderr.contains("enlarged"), "{}", zone.stderr);

    // Exported the same way.
    let svg = cli
        .run_as(
            agent.clone(),
            &["export", "Cockpit", "--format", "svg", "--out", "-"],
        )
        .await
        .ok();
    assert!(svg.stdout.contains("<svg"));

    // An image sent to it, read by the command laid in its prompt; then one it
    // sends, on the standard input.
    let id = node["id"].as_str().unwrap();
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-sketch".to_vec();
    let mut send = CliInvocation::new(
        ["send", id, "-", "--name", "sketch.png", "--json"]
            .iter()
            .map(|a| a.to_string())
            .collect(),
        "",
        agent.clone(),
    );
    send.stdin = png.clone();
    let sent = cli.invoke(send).await.ok().json();
    let file = sent["file"].as_str().unwrap();
    assert!(file.starts_with("sketch-"), "{file}");
    assert_eq!(
        cli.host.typed(id)[0].1,
        format!("[image: `pdo ext canvas image {file} --node {id} > /tmp/{file}`] ")
    );
    let read = cli.run_as(agent.clone(), &["image", file]).await.ok();
    assert_eq!(read.bytes, png);
    let named = cli.run(&["image", file, "--node", id]).await.ok();
    assert_eq!(named.bytes, png);
    let whose = cli.run(&["image", file]).await;
    assert_eq!(whose.code, 4);
    assert!(whose.stderr.contains("--node <node>"), "{}", whose.stderr);

    // A path would be one of PDO's machine: refused, saying what to run.
    for (args, instead) in [
        (vec!["view"], "view --out - > <file.png>"),
        (vec!["view", "--out", "shot.png"], "view --out - >"),
        (
            vec!["export", "Cockpit", "--format", "png"],
            "--out - > <file>",
        ),
        (vec!["send", id, "shot.png"], "send <node> - < <image>"),
    ] {
        let refused = cli.run_as(agent.clone(), &args).await;
        assert_eq!(refused.code, 2, "{args:?}");
        assert!(refused.stderr.contains(instead), "{}", refused.stderr);
    }
}

/// Without an extension that names the agents, the core gives the local operator
/// for the one of a node: the folder of the call tells its node.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_no_extension_names_is_known_by_its_folder() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.host.refuse_paths(true);
    cli.host.repository("prj-1", "/code/app");
    for (name, project) in [("Cockpit", Some("prj-1")), ("Scratch", None)] {
        let canvas = cli.api.canvas(name, project).await;
        common::draw(&cli.api, &canvas).await;
        let node = cli
            .run(&["node", "create", name, "--start", "--json"])
            .await
            .ok()
            .json();
        let id = node["id"].as_str().unwrap();
        let run = node["session"]["run_id"].as_str().unwrap();
        // Where its Runner has it, a path the daemon does not know.
        let copy = format!("/srv/runner one/{run}/.pdo/runs/{run}/worktree/src");
        let copy = std::path::Path::new(&copy);

        let seen = cli.run_in(copy, &["view", "--out", "-"]).await.ok();
        assert!(seen.bytes.starts_with(b"\x89PNG"), "{:?}", seen.stdout);
        assert!(seen.stderr.contains(name), "{}", seen.stderr);
        for (args, instead) in [
            (vec!["view"], "view --out - > <file.png>"),
            (vec!["view", name, "--out", "shot.png"], "view --out - >"),
            (vec!["export", name, "--format", "png"], "--out - > <file>"),
            (vec!["send", id, "shot.png"], "send <node> - < <image>"),
        ] {
            let refused = cli.run_in(copy, &args).await;
            assert_eq!(refused.code, 2, "{args:?}: {}", refused.stderr);
            assert!(refused.stderr.contains(instead), "{}", refused.stderr);
        }

        // The command laid in its prompt, as it is, from anywhere.
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR-sketch".to_vec();
        let mut send = CliInvocation::new(
            vec!["send".into(), id.into(), "-".into()],
            "",
            Actor::LocalOperator,
        );
        send.stdin = png.clone();
        cli.invoke(send).await.ok();
        let line = cli.host.typed(id)[0].1.clone();
        let command = line
            .strip_prefix("[image: `pdo ext canvas ")
            .and_then(|rest| rest.split_once(" > /tmp/"))
            .unwrap_or_else(|| panic!("{line}"))
            .0;
        let args: Vec<&str> = command.split(' ').collect();
        for cwd in [copy, std::path::Path::new("/tmp")] {
            assert_eq!(cli.run_in(cwd, &args).await.ok().bytes, png, "{line}");
        }
    }
    // Any other folder is no node's.
    let elsewhere = cli.run_in(folder.path(), &["view"]).await;
    assert_eq!(elsewhere.code, 4, "{}", elsewhere.stderr);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_in_a_copy_waits_and_is_resumed_from_the_cli() {
    let folder = tempfile::tempdir().unwrap();
    let cli = Cli::new(folder.path());
    cli.host.refuse_paths(true);
    cli.host.repository("prj-1", "/code/app");
    cli.api.canvas("Cockpit", Some("prj-1")).await;
    cli.host.cap(1);

    let text = cli
        .run(&[
            "node",
            "create",
            "Cockpit",
            "--repository",
            "/code/app",
            "--branch",
            "release",
            "--start",
        ])
        .await
        .ok()
        .stdout;
    assert!(
        text.starts_with("Started agent \"Agent 1\": running\nCopy of: /code/app, from release\n"),
        "{text}"
    );
    let waiting = cli
        .run(&["node", "create", "Cockpit", "--no-repository", "--start"])
        .await
        .ok()
        .stdout;
    assert!(
        waiting.starts_with(
            "Started agent \"Agent 2\": waiting for a place\nFolder: an empty one of its own\n\
             Why: Every Runner that can carry it is full\nRemedy: Add a Runner\n"
        ),
        "{waiting}"
    );

    let list = cli
        .run(&["node", "list", "Cockpit", "--json"])
        .await
        .ok()
        .json();
    let first = list[0]["id"].as_str().unwrap().to_string();
    let not_aside = cli.run(&["node", "resume", "Agent 1"]).await;
    assert_eq!(not_aside.code, 4, "{}", not_aside.stderr);
    cli.host.cap(9);
    cli.host.set_aside(&first, "Which branch?");
    let listed = cli.run(&["node", "list", "Cockpit"]).await.ok().stdout;
    assert!(
        listed.starts_with(&format!("Agent 1  set aside  {first}\n")),
        "{listed}"
    );
    let resumed = cli
        .run(&["node", "resume", "Agent 1", "--answer", "main"])
        .await
        .ok()
        .stdout;
    assert!(
        resumed.starts_with("Resumed agent \"Agent 1\": running"),
        "{resumed}"
    );
    let answers: Vec<_> = cli.host.resumed(&first).into_iter().map(|r| r.1).collect();
    assert_eq!(answers, [Some("main".to_string())]);
}

//! The Écran partagé: `pdo ext room show`, and what the page reads of it.

mod common;

use std::time::Duration;

use common::{action, bare, ready, user, Pdo, REFUSED};
use pdo_ext_room::Room;
use pdo_extension_kit::axum::body::to_bytes;
use pdo_extension_kit::axum::http::{Method, StatusCode};
use pdo_extension_kit::serde_json::Value;
use pdo_extension_kit::{
    Actor, CliInvocation, CliOutput, Extension, Host, HostedSessionForgotten, HostedState,
    ResourceKind, Verb,
};

const MAP: &str = "<!doctype html><title>What is left</title><h1>Map</h1>";

/// `pdo ext room show --room <name> <what>`, with `stdin`.
fn show(pdo: &Pdo, actor: &Actor, room: &str, what: &[&str], stdin: &str) -> CliOutput {
    let mut args = vec!["show", "--room", room];
    args.extend(what);
    pdo.cli(actor, &args, stdin)
}

/// What `show` answered when it refused, on its standard error.
fn refused(output: CliOutput) -> String {
    let text = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.code, 1, "{text}");
    assert!(text.contains("The shared screen did not change."), "{text}");
    text
}

fn shown(output: CliOutput) {
    assert_eq!(
        (output.code, String::from_utf8_lossy(&output.stderr)),
        (0, "".into())
    );
    assert_eq!(output.stdout, b"Shown to everyone in the room.\n");
}

/// What `actor` reads of the Écran partagé of the only Room.
async fn screen(pdo: &Pdo, actor: &Actor) -> Value {
    let (_, rooms) = pdo.get(actor, "/v1/rooms").await;
    rooms[0]["screen"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_shows_to_everyone_and_each_replaces_the_one_before() {
    let pdo = ready();
    let (ana, bob) = (user("ana"), user("bob"));
    let (_, room) = pdo.open(&ana, "Canvas bugs", "p1").await;
    assert_eq!(room["screen"], Value::Null);

    shown(show(&pdo, &ana, "Canvas bugs", &["-"], MAP));
    let first = screen(&pdo, &bob).await;
    assert_eq!(first["kind"], "page");
    assert_eq!(first["title"], "What is left");
    let id = room["id"].as_str().unwrap();
    let href = format!("/ext/room/v1/rooms/{id}/page?v={}", first["revision"]);
    assert_eq!(first["href"], href);

    // Corrected: another revision of the same document. The name of the Room is
    // found in any case.
    let smaller = MAP.replace("h1", "h3");
    shown(show(&pdo, &ana, " canvas  BUGS", &["-"], &smaller));
    let second = screen(&pdo, &bob).await;
    assert!(second["revision"].as_u64() > first["revision"].as_u64());
    assert_eq!(second["document"], first["document"]);

    std::fs::write(pdo.folder().join("plan.html"), "<h1>The plan</h1>").unwrap();
    shown(show(
        &pdo,
        &ana,
        "Canvas bugs",
        &["--file", "plan.html"],
        "",
    ));
    assert_eq!(screen(&pdo, &bob).await["title"], "The plan");

    let cleared = show(&pdo, &ana, "Canvas bugs", &["--clear"], "");
    assert_eq!(cleared.stdout, b"The shared screen is empty.\n");
    assert_eq!(screen(&pdo, &bob).await, Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_is_served_isolated_from_pdo_and_from_the_network() {
    let pdo = ready();
    let ana = user("ana");
    let (_, room) = pdo.open(&ana, "Canvas bugs", "p1").await;
    let path = format!("/v1/rooms/{}/page", room["id"].as_str().unwrap());
    let (status, error) = pdo.get(&ana, &path).await;
    assert_eq!(
        (status, &error["error"]),
        (StatusCode::NOT_FOUND, &"no_page".into())
    );

    show(&pdo, &ana, "Canvas bugs", &["-"], MAP);
    let answer = pdo.raw(&ana, &path).await;
    assert_eq!(answer.status(), StatusCode::OK);
    let headers = answer.headers();
    let policy = headers["content-security-policy"].to_str().unwrap();
    assert!(
        policy.starts_with("sandbox allow-scripts; default-src 'none';"),
        "{policy}"
    );
    assert!(!policy.contains("allow-same-origin"));
    assert_eq!(headers["content-type"], "text/html; charset=utf-8");
    let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains(r#"sandbox="allow-scripts" srcdoc=""#));
    assert!(body.contains("&lt;h1>Map&lt;/h1>"));

    // Whoever may not read the session reads nothing of it.
    let bob = user("bob");
    pdo.host
        .forbid(&bob, ResourceKind::Session, Verb::Read, None);
    assert_eq!(pdo.get(&bob, &path).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_of_pdo_shows_by_its_link_but_a_room_does_not() {
    let pdo = ready();
    let ana = user("ana");
    pdo.open(&ana, "Canvas bugs", "p1").await;
    let link = "#/ext/pm/topbar/end/tache/ROOM-7";
    for address in [link.to_string(), format!("http://pdo.example:5272/{link}")] {
        shown(show(&pdo, &ana, "Canvas bugs", &[&address], ""));
        let screen = screen(&pdo, &ana).await;
        assert_eq!(screen["kind"], "pdo");
        assert_eq!(screen["title"], "ROOM-7");
        assert_eq!(screen["href"], format!("/{link}"));
        show(&pdo, &ana, "Canvas bugs", &["--clear"], "");
    }
    let room = "#/ext/room/topbar/end/pdo-hosted-1";
    let why = refused(show(&pdo, &ana, "Canvas bugs", &[room], ""));
    assert!(
        why.contains("A room cannot be shown inside a room."),
        "{why}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_shows_unless_it_refuses_and_then_the_screen_does_not_change() {
    let pdo = ready();
    let ana = user("ana");
    pdo.open(&ana, "Canvas bugs", "p1").await;
    pdo.site(
        "https://fr.wikipedia.org/",
        301,
        &[("location", "/wiki/Accueil")],
    );
    pdo.site("https://fr.wikipedia.org/wiki/Accueil", 200, &[]);
    pdo.site("https://github.com/", 200, &[("x-frame-options", "deny")]);
    pdo.site(
        "https://moved.example/",
        302,
        &[("location", "https://github.com/")],
    );
    pdo.site(
        "https://home.example/",
        302,
        &[("location", "http://localhost:3000/")],
    );
    pdo.site("https://loop.example/", 302, &[("location", "/")]);
    pdo.site("https://gone.example/", 404, &[]);

    shown(show(
        &pdo,
        &ana,
        "Canvas bugs",
        &["https://fr.wikipedia.org"],
        "",
    ));
    let wikipedia = screen(&pdo, &ana).await;
    assert_eq!(wikipedia["kind"], "site");
    assert_eq!(wikipedia["title"], "fr.wikipedia.org");
    assert_eq!(wikipedia["href"], "https://fr.wikipedia.org/");

    for (site, why) in [
        (
            "https://github.com",
            "github.com refuses to be shown inside another page (X-Frame-Options: deny)",
        ),
        ("https://github.com", "a screenshot of it"),
        ("https://moved.example", "github.com refuses"),
        ("https://home.example", "pdo page mount"),
        ("https://loop.example", "redirects too many times"),
        ("https://gone.example", "the error 404"),
        (
            "https://nowhere.example",
            "could not be reached: no site has this name",
        ),
        ("http://localhost:3000", "pdo page mount"),
        ("localhost:3000", "pdo page mount"),
        ("ROOM-7", "neither a link of PDO"),
    ] {
        let text = refused(show(&pdo, &ana, "Canvas bugs", &[site], ""));
        assert!(text.contains(why), "{site}: {text}");
    }
    assert_eq!(screen(&pdo, &ana).await, wikipedia);

    pdo.site("http://plain.example/", 200, &[]);
    pdo.host.served_at("https://pdo.example");
    let text = refused(show(
        &pdo,
        &ana,
        "Canvas bugs",
        &["http://plain.example"],
        "",
    ));
    assert!(text.contains("not in HTTPS"), "{text}");
    pdo.host.served_at("http://pdo.example:5272");
    shown(show(
        &pdo,
        &ana,
        "Canvas bugs",
        &["http://plain.example"],
        "",
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn showing_takes_the_right_to_write_in_the_session_of_the_room() {
    let pdo = ready();
    let (ana, bob, eve) = (user("ana"), user("bob"), user("eve"));
    pdo.open(&ana, "Canvas bugs", "p1").await;
    pdo.host
        .forbid(&bob, ResourceKind::Session, action("type"), None);
    for what in [["-"], ["--clear"], ["https://not-even-asked.example"]] {
        let why = refused(show(&pdo, &bob, "Canvas bugs", &what, MAP));
        assert!(why.contains(REFUSED), "{why}");
    }
    // A Room one may not read does not exist.
    pdo.host
        .forbid(&eve, ResourceKind::Session, Verb::Read, None);
    let why = refused(show(&pdo, &eve, "Canvas bugs", &["-"], MAP));
    assert!(why.contains("there is no room “Canvas bugs”."), "{why}");
    let why = refused(show(&pdo, &ana, "Canvas bug", &["-"], MAP));
    assert!(why.contains("The rooms: “Canvas bugs”."), "{why}");
    assert_eq!(screen(&pdo, &ana).await, Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_shows_survives_a_restart_and_goes_with_the_room() {
    let pdo = ready();
    let ana = user("ana");
    let (_, room) = pdo.open(&ana, "Canvas bugs", "p1").await;
    show(&pdo, &ana, "Canvas bugs", &["-"], MAP);
    let before = screen(&pdo, &ana).await;
    let pdo = pdo.restart(bare());
    assert_eq!(screen(&pdo, &ana).await, before);

    // Terminated, it keeps its screen, where nothing more shows.
    pdo.host.set_state("Canvas bugs", HostedState::Ended);
    let why = refused(show(&pdo, &ana, "Canvas bugs", &["-"], MAP));
    assert!(why.contains("is terminated"), "{why}");
    assert_eq!(screen(&pdo, &ana).await, before);

    let kept = || {
        let folder = pdo.folder().join(".pdo/extensions/room/screens");
        std::fs::read_dir(folder).unwrap().count()
    };
    // Where its prompt has Claude write: a folder the harness allows.
    let prompt = pdo
        .host
        .hosted_session("Canvas bugs")
        .unwrap()
        .config
        .prompt;
    let prompt = prompt.unwrap();
    let pages = pdo.folder().join(".pdo/extensions/room/pages");
    let (_, after) = prompt.split_once("--file \"").unwrap();
    let draft = std::path::PathBuf::from(after.split('"').next().unwrap());
    assert!(draft.starts_with(&pages), "{draft:?}");
    std::fs::create_dir_all(draft.parent().unwrap()).unwrap();
    std::fs::write(&draft, MAP).unwrap();
    assert_eq!(kept(), 1);
    let path = format!("/v1/rooms/{}", room["id"].as_str().unwrap());
    pdo.call(&ana, Method::DELETE, &path, None).await;
    assert_eq!(kept(), 0);
    assert!(!draft.exists());

    // Deleted without the page of Room: the core tells it.
    pdo.open(&ana, "Another", "p1").await;
    show(&pdo, &ana, "Another", &["-"], MAP);
    assert_eq!(kept(), 1);
    let session = pdo.host.hosted_session("Another").unwrap();
    pdo.room
        .on_event(&HostedSessionForgotten::new(session).to_event());
    assert_eq!(kept(), 0);
}

/// The sound lives as long as the session, what shows as long as the Room.
#[tokio::test(flavor = "multi_thread")]
async fn a_room_keeps_what_it_shows_and_its_sound_each_for_its_own_time() {
    let pdo = ready();
    let ana = user("ana");
    let (_, room) = pdo.open(&ana, "Canvas bugs", "p1").await;
    let id = room["id"].as_str().unwrap();
    let path = format!("/v1/rooms/{id}");
    show(&pdo, &ana, "Canvas bugs", &["-"], MAP);
    let shown = screen(&pdo, &ana).await;
    assert_eq!(shown["kind"], "page");
    assert!(pdo.sound_folder(id).is_dir());

    let pdo = pdo.restart(bare());
    assert_eq!(screen(&pdo, &ana).await, shown);
    let (_, checked) = pdo.post(&ana, &format!("{path}/sound")).await;
    assert_eq!(checked["sound"]["state"], "missing", "{checked}");
    assert_eq!(checked["screen"], shown);

    let sound_goes = async || {
        for _ in 0..200 {
            if !pdo.sound_folder(id).exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the sound is still there");
    };
    let ended = pdo.host.set_state("Canvas bugs", HostedState::Ended);
    pdo.room.on_event(&ended);
    sound_goes().await;
    let (_, rooms) = pdo.get(&ana, "/v1/rooms").await;
    assert_eq!(rooms[0]["sound"], Value::Null);
    assert_eq!(rooms[0]["screen"], shown);

    let (_, again) = pdo.post(&ana, &format!("{path}/relaunch")).await;
    assert_eq!(again["id"], id);
    assert_eq!(again["screen"], shown);
    assert!(pdo.sound_folder(id).is_dir());

    // Deleted elsewhere: the one event of the core takes both away.
    pdo.host.set_state("Canvas bugs", HostedState::Ended);
    let session = pdo.host.hosted_session("Canvas bugs").unwrap();
    pdo.room
        .on_event(&HostedSessionForgotten::new(session).to_event());
    sound_goes().await;
    assert_eq!(screen(&pdo, &ana).await, Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_cannot_be_read_says_why() {
    let pdo = ready();
    let ana = user("ana");
    pdo.open(&ana, "One", "p1").await;
    std::fs::write(pdo.folder().join("shot.png"), [0x89, b'P', 0xff]).unwrap();
    for (what, stdin, why) in [
        (vec!["-"], " \n", "the standard input is empty."),
        (
            vec!["--file", "nowhere.html"],
            "",
            "nowhere.html cannot be read",
        ),
        (vec!["--file", "."], "", "it is not a file"),
        (
            vec!["--file", "shot.png"],
            "",
            "is not an HTML page in UTF-8",
        ),
    ] {
        let text = refused(show(&pdo, &ana, "One", &what, stdin));
        assert!(text.contains(why), "{what:?}: {text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_command_line_explains_itself() {
    let pdo = ready();
    let ana = user("ana");
    for args in [vec![], vec!["--help"], vec!["show", "--help"]] {
        let help = pdo.cli(&ana, &args, "");
        assert_eq!(help.code, 0);
        assert!(String::from_utf8(help.stdout)
            .unwrap()
            .contains("--room <name>"));
    }
    for args in [
        vec!["show"],
        vec!["hide"],
        vec!["show", "--room", "a", "-", "--clear"],
    ] {
        assert_eq!(pdo.cli(&ana, &args, "").code, 2, "{args:?}");
    }
    let early = Room::default().run_cli(&CliInvocation::new(
        vec!["show".into(), "--room=a".into(), "-".into()],
        MAP,
        ana,
    ));
    assert!(String::from_utf8(early.stderr)
        .unwrap()
        .contains("Room is starting."));
}

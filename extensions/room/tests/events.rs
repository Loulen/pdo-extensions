//! The page's event socket: a real WebSocket on the router served on a local
//! port. The core says who calls; here, the header `x-actor` does.

mod common;

use std::time::Duration;

use common::{action, ready, user, Pdo};
use futures_util::{SinkExt, StreamExt};
use pdo_extension_kit::axum::extract::Request;
use pdo_extension_kit::axum::middleware::{self, Next};
use pdo_extension_kit::serde_json::{self, json, Value};
use pdo_extension_kit::{
    Extension, HostedKind, HostedSession, HostedSessionChanged, HostedSessionForgotten,
    HostedState, ResourceKind, Verb,
};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Serves `pdo` and connects each of `names` to its events.
async fn connect<const N: usize>(pdo: &Pdo, names: [&str; N]) -> [Socket; N] {
    let router =
        pdo.router
            .clone()
            .layer(middleware::from_fn(|mut request: Request, next: Next| {
                let name = request.headers()["x-actor"].to_str().unwrap().to_string();
                request.extensions_mut().insert(user(&name));
                next.run(request)
            }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { pdo_extension_kit::axum::serve(listener, router).await });
    let mut sockets = Vec::new();
    for name in names {
        let mut request = format!("ws://{address}/ext/room/v1/events")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("x-actor", name.parse().unwrap());
        let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        sockets.push(socket);
    }
    // The upgrade answers before the daemon listens to the changes.
    tokio::time::sleep(Duration::from_millis(100)).await;
    sockets.try_into().unwrap()
}

async fn next(socket: &mut Socket) -> Value {
    let message = tokio::time::timeout(Duration::from_secs(5), socket.next()).await;
    match message.expect("a message").unwrap().unwrap() {
        Message::Text(text) => serde_json::from_str(&text).unwrap(),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_hears_of_the_rooms_it_may_read_and_of_the_harness() {
    let pdo = ready();
    let ana = user("ana");
    pdo.host
        .forbid(&user("bob"), ResourceKind::Session, Verb::Read, None);
    pdo.host
        .forbid(&user("bob"), ResourceKind::Session, action("open"), None);
    pdo.open(&ana, "One", "p1").await;
    let [mut her, mut his] = connect(&pdo, ["ana", "bob"]).await;

    // Another extension's session is not a Room.
    let other = HostedSession::new("s", "canvas", "k", HostedKind::Agent, "/");
    pdo.room
        .on_event(&HostedSessionChanged::new(other).to_event());

    let waiting = pdo.host.set_state("One", HostedState::AwaitingUser);
    pdo.room.on_event(&waiting);
    assert_eq!(next(&mut her).await, json!({ "type": "rooms" }));

    let session = serde_json::from_value(waiting["session"].clone()).unwrap();
    pdo.room
        .on_event(&HostedSessionForgotten::new(session).to_event());
    assert_eq!(next(&mut her).await, json!({ "type": "rooms" }));

    // What Claude shows, for whoever follows it from anywhere in PDO.
    for (args, stdin) in [
        (["show", "--room", "One", "-"], "<h1>Map</h1>"),
        (["show", "--room", "One", "--clear"], ""),
    ] {
        assert_eq!(pdo.cli(&ana, &args, stdin).code, 0);
        let (_, rooms) = pdo.get(&ana, "/v1/rooms").await;
        let screen = next(&mut her).await;
        assert_eq!(screen["type"], "screen");
        assert_eq!(screen["room"], rooms[0]["id"]);
        assert_eq!(screen["revision"], rooms[0]["screen"]["revision"]);
    }

    std::fs::remove_file(pdo.harness_file()).unwrap();
    pdo.post(&ana, "/v1/harness").await;
    assert_eq!(next(&mut her).await, json!({ "type": "harness" }));
    // Bob may not read the session: the harness is all he hears of.
    assert_eq!(next(&mut his).await, json!({ "type": "harness" }));

    // The Close is answered: the browser counts no failure.
    her.send(Message::Close(None)).await.unwrap();
    let answer = tokio::time::timeout(Duration::from_secs(5), her.next()).await;
    assert!(matches!(answer.unwrap(), Some(Ok(Message::Close(_)))));
}

#[tokio::test]
async fn a_page_hears_when_the_sound_of_a_room_is_known() {
    let pdo = ready();
    let [mut her] = connect(&pdo, ["ana"]).await;
    // This core publishes nothing by itself: what she hears is the sound.
    pdo.open(&user("ana"), "One", "p1").await;
    assert_eq!(next(&mut her).await, json!({ "type": "rooms" }));
    let (_, rooms) = pdo.get(&user("ana"), "/v1/rooms").await;
    assert_eq!(rooms[0]["sound"]["state"], "missing");
}

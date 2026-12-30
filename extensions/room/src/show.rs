//! `pdo ext room show`: how Claude puts something on the Écran partagé. The
//! command does not know which session it comes from: the prompt of the Room
//! gives Claude the name to pass in `--room`.

use std::path::Path;

use pdo_extension_kit::{CliInvocation, CliOutput};
use url::Url;

use crate::error::RoomError;
use crate::page;
use crate::screen::Content;
use crate::session::Rooms;
use crate::site;

/// The largest page shown, in bytes.
const PAGE_MAX: usize = 10 * 1024 * 1024;

/// The exit code of a command that is not written as it should be.
const EXIT_USAGE: u8 = 2;

pub const USAGE: &str = "\
Show something on the shared screen of a room, to everyone in it. It replaces
what was there.

  pdo ext room show --room <name> -            an HTML page, on the standard input
  pdo ext room show --room <name> --file <f>   an HTML page, from a file
  pdo ext room show --room <name> <link>       a screen of PDO: '#/ext/…', '#/runs/…', '#/pages/…'
  pdo ext room show --room <name> <https://…>  a remote site
  pdo ext room show --room <name> --clear      nothing any more

A page runs its scripts but has no network: styles, scripts, fonts and images
(data: URLs) go in the page itself.
";

/// What a command shows.
#[derive(Debug, PartialEq, Eq)]
enum Source {
    Stdin,
    File(String),
    /// A link of PDO or the address of a site.
    Address(String),
    Clear,
}

#[derive(Debug, PartialEq, Eq)]
struct Show {
    room: String,
    source: Source,
}

/// Runs one `pdo ext room …`; `None` before the extension started.
pub fn run(rooms: Option<&Rooms>, call: &CliInvocation) -> CliOutput {
    let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
    let show = match args.as_slice() {
        [] | ["help" | "--help" | "-h", ..] => return CliOutput::success(USAGE),
        ["show", rest @ ..] if rest.iter().any(|a| ["--help", "-h"].contains(a)) => {
            return CliOutput::success(USAGE)
        }
        ["show", rest @ ..] => parse(rest),
        [other, ..] => Err(format!("`{other}` is not a command of Room.")),
    };
    let show = match show {
        Ok(show) => show,
        Err(why) => return CliOutput::failure(EXIT_USAGE, format!("Error: {why}\n\n{USAGE}")),
    };
    match rooms.ok_or(RoomError::Unavailable) {
        Ok(rooms) => match answer(rooms, call, show) {
            Ok(done) => CliOutput::success(format!("{done}\n")),
            Err(e) => failure(&e),
        },
        Err(e) => failure(&e),
    }
}

fn failure(error: &RoomError) -> CliOutput {
    CliOutput::failure(
        1,
        format!(
            "Error: {}\nThe shared screen did not change.\n",
            error.for_an_agent()
        ),
    )
}

fn parse(args: &[&str]) -> Result<Show, String> {
    let (mut room, mut sources) = (None, Vec::new());
    let mut args = args.iter();
    while let Some(&arg) = args.next() {
        let (name, given) = match arg.split_once('=') {
            Some((name @ ("--room" | "--file"), value)) => (name, Some(value)),
            _ => (arg, None),
        };
        let mut value = || {
            given
                .or_else(|| args.next().copied())
                .ok_or(format!("{name} needs a value."))
        };
        match name {
            "--room" => room = Some(value()?.to_string()),
            "--file" => sources.push(Source::File(value()?.to_string())),
            "--clear" => sources.push(Source::Clear),
            "-" => sources.push(Source::Stdin),
            option if option.starts_with('-') => {
                return Err(format!("`{option}` is not an option of show."))
            }
            address => sources.push(Source::Address(address.to_string())),
        }
    }
    let room = room.ok_or("--room <name> says in which room.")?;
    let source = sources.pop().ok_or("say what to show.")?;
    if !sources.is_empty() {
        return Err("show one thing at a time.".into());
    }
    Ok(Show { room, source })
}

fn answer(rooms: &Rooms, call: &CliInvocation, show: Show) -> Result<&'static str, RoomError> {
    // The right first: nothing is read nor asked for someone who has it not.
    let session = rooms.to_show_in(&call.actor, &show.room)?;
    let (title, content) = match show.source {
        Source::Clear => {
            rooms.clear_screen(&session)?;
            return Ok("The shared screen is empty.");
        }
        Source::Stdin => a_page(call.stdin.clone(), "the standard input")?,
        Source::File(file) => {
            let path = call.cwd.as_deref().unwrap_or(Path::new("")).join(&file);
            a_page(read(&path, &file)?, &file)?
        }
        Source::Address(address) => at(rooms, &address)?,
    };
    rooms.show(&session, title, content)?;
    Ok("Shown to everyone in the room.")
}

fn read(path: &Path, name: &str) -> Result<Vec<u8>, RoomError> {
    let unread = |why: String| RoomError::Invalid(format!("{name} cannot be read: {why}."));
    let file = std::fs::metadata(path).map_err(|e| unread(e.to_string()))?;
    if !file.is_file() {
        return Err(unread("it is not a file".into()));
    }
    if file.len() > PAGE_MAX as u64 {
        return Err(too_large());
    }
    std::fs::read(path).map_err(|e| unread(e.to_string()))
}

fn too_large() -> RoomError {
    let max = PAGE_MAX / (1024 * 1024);
    RoomError::Invalid(format!("the page is larger than {max} MB."))
}

fn a_page(bytes: Vec<u8>, from: &str) -> Result<(String, Content), RoomError> {
    if bytes.len() > PAGE_MAX {
        return Err(too_large());
    }
    let html = String::from_utf8(bytes)
        .map_err(|_| RoomError::Invalid(format!("{from} is not an HTML page in UTF-8.")))?;
    if html.trim().is_empty() {
        return Err(RoomError::Invalid(format!("{from} is empty.")));
    }
    Ok((page::title(&html), Content::Page { html }))
}

fn at(rooms: &Rooms, address: &str) -> Result<(String, Content), RoomError> {
    let pdo = rooms.public_url();
    if let Some(link) = link_of(address, &pdo) {
        let title = pdo_screen(&link).map_err(RoomError::Invalid)?;
        return Ok((title, Content::Pdo { link }));
    }
    let Some(site) = site::address(address) else {
        return Err(RoomError::Invalid(format!(
            "“{address}” is neither a link of PDO (#/ext/…, #/runs/…, #/pages/…) nor the https:// \
             address of a site."
        )));
    };
    site::check(&site, &pdo, rooms.sites()).map_err(RoomError::Invalid)?;
    let title = format!(
        "{}{}",
        site.host_str().unwrap_or_default(),
        decoded(site.path().trim_end_matches('/'))
    );
    let url = site.to_string();
    Ok((title, Content::Site { url }))
}

/// The link of PDO `address` is, alone (`#/…`) or after its public address.
fn link_of(address: &str, pdo: &Url) -> Option<String> {
    if address.starts_with('#') {
        return Some(address.to_string());
    }
    let url = Url::parse(address).ok()?;
    let link = url.fragment().filter(|link| link.starts_with('/'))?;
    (url.origin() == pdo.origin() && url.path() == "/").then(|| format!("#{link}"))
}

/// The title of the screen `link` opens, or why it is not shown.
fn pdo_screen(link: &str) -> Result<String, String> {
    let path = link.trim_start_matches("#/").split(['?', '#']).next();
    let segments: Vec<String> = path
        .unwrap_or_default()
        .split('/')
        .map(decoded)
        .filter(|segment| !segment.is_empty())
        .collect();
    let segments: Vec<&str> = segments.iter().map(String::as_str).collect();
    let known = link.starts_with("#/") && !link.chars().any(|c| c.is_control() || c == ' ');
    match segments.as_slice() {
        ["ext", id, ..] if id.eq_ignore_ascii_case(crate::ID) => {
            Err("A room cannot be shown inside a room.".into())
        }
        ["runs", run] if known => Ok(format!("Run {run}")),
        ["runs", run, "nodes", node, ..] if known => Ok(format!("Run {run} › {node}")),
        // The first screen of an extension, which nothing else names.
        ["ext", id] | ["ext", id, _] | ["ext", id, _, _] if known => {
            let mut letters = id.chars();
            let first = letters.next().map(|c| c.to_ascii_uppercase());
            Ok(first.into_iter().chain(letters).collect())
        }
        ["ext" | "runs" | "pages", _, ..] if known => {
            let last = segments.last().copied().unwrap_or_default();
            Ok(if is_uuid(last) { "PDO" } else { last }.to_string())
        }
        _ => Err(format!(
            "“{link}” is not a screen a room can show: its link starts with #/ext/, #/runs/ or \
             #/pages/."
        )),
    }
}

/// An id nobody reads as a title.
fn is_uuid(text: &str) -> bool {
    text.len() == 36 && text.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// `text` without its percent-encoding, when that gives a text.
fn decoded(text: &str) -> String {
    percent_encoding::percent_decode_str(text)
        .decode_utf8()
        .map_or_else(|_| text.to_string(), |text| text.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_names_a_room_and_one_thing() {
        let show = |source| Show {
            room: "Canvas bugs".into(),
            source,
        };
        let link = "#/runs/1";
        for (args, expected) in [
            (vec!["--room", "Canvas bugs", "-"], Source::Stdin),
            (vec!["-", "--room=Canvas bugs"], Source::Stdin),
            (
                vec!["--room", "Canvas bugs", "--file", "a=b.html"],
                Source::File("a=b.html".into()),
            ),
            (
                vec!["--room", "Canvas bugs", "--file=a.html"],
                Source::File("a.html".into()),
            ),
            (
                vec!["--room", "Canvas bugs", link],
                Source::Address(link.into()),
            ),
            (vec!["--room", "Canvas bugs", "--clear"], Source::Clear),
        ] {
            assert_eq!(parse(&args), Ok(show(expected)), "{args:?}");
        }
        for args in [
            vec!["-"],
            vec!["--room"],
            vec!["--room", "a"],
            vec!["--room", "a", "--file"],
            vec!["--room", "a", "-", "--clear"],
            vec!["--room", "a", "--title", "-"],
        ] {
            assert!(parse(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn a_screen_of_pdo_is_titled_by_its_link_and_a_room_is_none() {
        for (link, title) in [
            ("#/ext/pm/topbar/end/tache/ROOM-7", "ROOM-7"),
            (
                "#/ext/pm/topbar/end/page/29ef12a1-387e-4442-a5a9-72554756c70a",
                "PDO",
            ),
            ("#/ext/canvas/topbar/end", "Canvas"),
            ("#/runs/2026-1", "Run 2026-1"),
            ("#/runs/2026-1/nodes/build/iter/2", "Run 2026-1 › build"),
            ("#/pages/demo", "demo"),
        ] {
            assert_eq!(pdo_screen(link).as_deref(), Ok(title), "{link}");
        }
        for link in [
            "#/ext/room/topbar/end/pdo-hosted-1",
            "#/ext/%72oom/topbar/end/x",
            "#//ext/room",
            "#/",
            "#/ext",
            "#/settings/x",
            "#runs/1",
            "#/runs/a b",
        ] {
            assert!(pdo_screen(link).is_err(), "{link}");
        }
    }

    #[test]
    fn a_whole_address_of_pdo_is_its_link() {
        let pdo = Url::parse("http://pdo.example:5272").unwrap();
        let link = |address| link_of(address, &pdo);
        assert_eq!(
            link("http://pdo.example:5272/#/runs/1").as_deref(),
            Some("#/runs/1")
        );
        assert_eq!(link("#/runs/1").as_deref(), Some("#/runs/1"));
        assert_eq!(link("http://other.example/#/runs/1"), None);
        assert_eq!(link("http://pdo.example:5272/runs/1/review"), None);
    }
}

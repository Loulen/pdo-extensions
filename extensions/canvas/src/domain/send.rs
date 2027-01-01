//! « Send to node » (CAN-8), pure: what an image sent to a node is (its kind,
//! read from its bytes), the name of its file in the data folder, and the line
//! laid in the node's input, as a terminal writes a file dropped on it.

use super::Invalid;

/// The largest image a node takes, in bytes.
pub const SEND_MAX: usize = 32 * 1024 * 1024;

/// The longest stem of a file name, in characters.
const STEM_MAX: usize = 60;

/// The extension of the image `bytes` hold, read from their first bytes:
/// PNG, JPEG, GIF or WebP; anything else is refused.
pub fn image_extension(bytes: &[u8]) -> Result<&'static str, Invalid> {
    if bytes.is_empty() || bytes.len() > SEND_MAX {
        return Err(Invalid(format!(
            "an image sent to a node holds from 1 byte to {} MB",
            SEND_MAX / 1024 / 1024
        )));
    }
    let kinds: [(&[u8], &str); 4] = [
        (b"\x89PNG\r\n\x1a\n", "png"),
        (b"\xff\xd8\xff", "jpg"),
        (b"GIF8", "gif"),
        (b"RIFF", "webp"),
    ];
    kinds
        .iter()
        .find(|(magic, ext)| {
            bytes.starts_with(magic) && (*ext != "webp" || bytes.get(8..12) == Some(b"WEBP"))
        })
        .map(|(_, ext)| *ext)
        .ok_or_else(|| Invalid("a node takes an image: PNG, JPEG, GIF or WebP".into()))
}

/// The stem of the file of an image named `name` (`selection`, the name of
/// the file sent by the CLI): its letters, digits, `-` and `_`, the rest
/// dropped; `image` when nothing is left. Never a path.
pub fn file_stem(name: Option<&str>) -> String {
    let name = name.unwrap_or_default();
    // The file's own name, without its folders and its extension.
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem: String = name
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .take(STEM_MAX)
        .collect();
    let stem = stem.trim_matches(['-', '_']);
    if stem.is_empty() {
        "image".into()
    } else {
        stem.to_string()
    }
}

/// The line laid in the input of the node `id` when it does not work in a
/// folder of the daemon's machine, where no path of it is read: the command
/// that writes the image `file` where the agent is, and the file it writes,
/// then a space for what the person types next. No Enter. The command names
/// the node by its id: the daemon may not know which node a call comes from.
pub fn fetched_line(id: &str, file: &str) -> String {
    format!("[image: `pdo ext canvas image {file} --node {id} > /tmp/{file}`] ")
}

/// Whether `name` is the file of an image sent, as [`file_stem`] and
/// [`image_extension`] name one: never a path.
pub fn valid_file(name: &str) -> bool {
    let named = name
        .rsplit_once('.')
        .is_some_and(|(stem, ext)| !stem.is_empty() && !ext.is_empty() && !stem.contains('.'));
    named
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || "-_.".contains(c))
}

/// The line laid in a node's input for the file `path`: its path, quoted the
/// way a terminal quotes a file dropped on it when it holds more than plain
/// characters, then a space for what the person types next. No Enter.
pub fn typed_line(path: &str) -> String {
    let plain = path
        .chars()
        .all(|c| c.is_alphanumeric() || "/._-+,:@%~=".contains(c));
    if plain {
        format!("{path} ")
    } else {
        format!("'{}' ", path.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_known_by_its_first_bytes() {
        assert_eq!(image_extension(b"\x89PNG\r\n\x1a\n...").unwrap(), "png");
        assert_eq!(image_extension(b"\xff\xd8\xff\xe0").unwrap(), "jpg");
        assert_eq!(image_extension(b"GIF89a").unwrap(), "gif");
        assert_eq!(image_extension(b"RIFF\0\0\0\0WEBPVP8 ").unwrap(), "webp");
        assert!(image_extension(b"RIFF\0\0\0\0WAVEfmt ").is_err());
        assert!(image_extension(b"<svg/>").is_err());
        assert!(image_extension(b"").is_err());
    }

    #[test]
    fn a_stem_is_never_a_path() {
        assert_eq!(file_stem(Some("selection")), "selection");
        assert_eq!(file_stem(Some("../../etc/passwd")), "passwd");
        assert_eq!(file_stem(Some("C:\\shots\\Screen shot.png")), "Screen-shot");
        assert_eq!(file_stem(Some("..")), "image");
        assert_eq!(file_stem(None), "image");
    }

    #[test]
    fn an_image_to_fetch_is_laid_as_its_command() {
        assert_eq!(
            fetched_line("n1", "selection-1a2b.png"),
            "[image: `pdo ext canvas image selection-1a2b.png --node n1 > /tmp/selection-1a2b.png`] "
        );
    }

    #[test]
    fn the_file_of_an_image_is_never_a_path() {
        assert!(valid_file("selection-1a2b.png"));
        for path in [
            "", "..", "a", ".png", "a/b.png", "../b.png", "a..png", "a\\b.png",
        ] {
            assert!(!valid_file(path), "{path}");
        }
    }

    #[test]
    fn a_path_is_laid_as_a_terminal_drops_it() {
        assert_eq!(
            typed_line("/home/ada/.pdo/extensions/canvas/sends/selection-1a2b.png"),
            "/home/ada/.pdo/extensions/canvas/sends/selection-1a2b.png "
        );
        assert_eq!(typed_line("/a b/c.png"), "'/a b/c.png' ");
        assert_eq!(typed_line("/it's/c.png"), r"'/it'\''s/c.png' ");
    }
}

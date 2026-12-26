//! A page Claude wrote, as a browser gets it: isolated. It never runs at the
//! origin of PDO, in the frame of the Écran partagé and in a tab of its own
//! alike, since the isolation is in the answer itself:
//!
//! - `sandbox allow-scripts`, without `allow-same-origin`: its scripts run, at an
//!   origin of their own: no cookie, no storage, nothing of PDO to read;
//! - nothing of the network: no source is allowed but the page itself;
//! - no connection opened ahead (`CONNECTIONS`, in the browsers that know it),
//!   and no WebRTC, which `page.js` takes away from the page;
//! - the page is in a frame within the answer: `frame-src 'none'` there keeps
//!   its scripts from going to another address, which would tell it something.

/// What a page without a title nor a heading is called.
pub const UNTITLED: &str = "Page";

/// The longest title kept, in characters.
const TITLE_MAX: usize = 120;

/// The policy of the answer, which the page within inherits.
pub const POLICY: &str = "sandbox allow-scripts; default-src 'none'; \
    script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; \
    img-src data: blob:; font-src data:; media-src data: blob:; \
    frame-src 'none'; form-action 'none'; base-uri 'none'; \
    frame-ancestors 'self'";

/// The hosts the page may connect to: none. The policy above says nothing of the
/// connections opened ahead (`preconnect`, `dns-prefetch`) nor of WebRTC: the
/// recent versions of Chrome have this header for them. Firefox has nothing: a
/// page can have it open a connection, on which no request is sent; the name of
/// the host, which the page chooses, is still looked up.
pub const CONNECTIONS: &str = "()";

const SCRIPT: &str = include_str!("page.js");

/// The answer that shows `html`.
pub fn document(title: &str, html: &str) -> String {
    let title = escaped(title);
    // In a `srcdoc`, what comes before the doctype does not change the mode.
    let within = escaped(&format!("<script>{SCRIPT}</script>{html}"));
    format!(
        "<!doctype html><meta charset=\"utf-8\"><title>{title}</title>\
         <style>html,body{{height:100%;margin:0;background:#fff}}\
         iframe{{display:block;width:100%;height:100%;border:0}}</style>\
         <iframe title=\"{title}\" sandbox=\"allow-scripts\" srcdoc=\"{within}\"></iframe>"
    )
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// The title of `html`: its `<title>`, else its first heading.
pub fn title(html: &str) -> String {
    ["title", "h1"]
        .into_iter()
        .filter_map(|tag| text_of(html, tag))
        .find(|text| !text.is_empty())
        .unwrap_or_else(|| UNTITLED.into())
}

/// The text of the first element `tag`, on one line.
fn text_of(html: &str, tag: &str) -> Option<String> {
    // ASCII only: the positions are those of `html`.
    let lower = html.to_ascii_lowercase();
    let open = lower
        .match_indices(&format!("<{tag}"))
        .map(|(at, found)| at + found.len())
        .find(|&end| lower[end..].starts_with(|c: char| c == '>' || c.is_ascii_whitespace()))?;
    let start = open + lower[open..].find('>')? + 1;
    let end = start + lower[start..].find(&format!("</{tag}"))?;
    let mut text = String::new();
    let mut in_tag = false;
    for c in html[start..end].chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => {
                in_tag = false;
                text.push(' ');
            }
            _ if in_tag => {}
            c => text.push(c),
        }
    }
    let text = text
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(line.chars().take(TITLE_MAX).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_called_by_its_title_else_by_its_first_heading() {
        for (html, expected) in [
            (
                "<html><TITLE lang=en>What is\n left</TITLE><h1>No</h1>",
                "What is left",
            ),
            (
                "<title></title><h1 class=a>Plan <em>B</em> &amp; C</h1>",
                "Plan B & C",
            ),
            ("<titles>x</titles><h1>É</h1>", "É"),
            ("<title>never closed", UNTITLED),
            ("<p>Hello</p>", UNTITLED),
        ] {
            assert_eq!(title(html), expected, "{html}");
        }
        assert_eq!(
            title(&format!("<h1>{}</h1>", "é".repeat(500)))
                .chars()
                .count(),
            TITLE_MAX
        );
    }

    #[test]
    fn a_page_cannot_leave_its_frame_by_its_text() {
        let shown = document(
            r#"a"><script>"#,
            r#"<p title="x">&lt;</p></iframe><script>1</script>"#,
        );
        assert_eq!(shown.matches("<script").count(), 0, "{shown}");
        assert_eq!(shown.matches("</iframe>").count(), 1);
        assert!(shown.contains("&lt;p title=&quot;x&quot;>&amp;lt;&lt;/p>"));
        assert!(!SCRIPT.contains("</script"));
    }
}

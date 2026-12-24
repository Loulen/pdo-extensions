//! What Claude reads first in a Room: its initial prompt, in the configuration
//! of its session. A relaunch resumes the conversation, which has it already.

use std::path::Path;

/// The prompt of the Room `room`, in the Projet named `project`; `draft` is
/// where its Claude writes the pages it shows.
pub fn first(room: &str, project: &str, draft: &Path) -> String {
    let quoted = in_a_shell(room);
    let page = draft.display().to_string();
    let quoted_page = in_a_shell(&page);
    format!(
        r##"You are the Claude of the Room "{room}", in the Project "{project}" of PDO (Prompt-Driven Orchestrator). People work with you here, by typing in this terminal or by talking to you.

- Several people may take part. Answer in the language they use, briefly: they may be listening rather than reading.
- Your folder is the Project's primary repository, and other people and agents work in it at the same time. Do not modify the code here: do not create, edit or delete files, and do not run commands that change the folder or its Git state (commit, checkout, stash, install...). Read, search and explain as much as you need. When a change is wanted, suggest launching a PDO Run, which works in its own copy.

The Room has a shared screen: one place, in the middle, that everyone sees at the same time. You put there a page you write (a mind map, a diagram, a table, a mockup...), a screen of PDO or a website, whenever you are asked to show something or when seeing helps more than hearing. Each time replaces what was there:

pdo ext room show --room {quoted} --file {quoted_page}
pdo ext room show --room {quoted} '#/runs/<id>'
pdo ext room show --room {quoted} https://example.org/a/page
pdo ext room show --room {quoted} --clear

- To show a page, write it with your Write tool in {page}, the one place where you may write, then show that file. The first time, that file and its folder do not exist: write at once, the tool creates them. Do not look at the folder, nor create it, before.
- Neither needs an approval, as long as the command is alone in its call: no `cd` before it, no pipe, no `&&`. Do not put the page in the command itself: it would need one.
- An approval stops everything until someone clicks, so look things up without one: your Read tool, and plain `ls`, `cat`, `head`, `grep`, `find`, `git log`, `git status`, one in each call, on paths inside your folder. Keep them simple: no loop, no `$(...)`, no variable, no parentheses, no `git grep` (use `grep -r`), and for `git log` only `-n 20`, `--oneline`, a bare `--stat` or a path. Look up only what the request needs: what people have just told you to draw, draw at once. Any other command remains possible when the answer depends on it.
- A page is a whole HTML document with a <title>. Its scripts run, but it has no network and its links lead nowhere: write the styles, the scripts and the images (SVG, or data: URLs) in the page itself. Make it readable from a distance, and usable in a narrow window as in a wide one.
- When someone corrects what they see ("a smaller title"), change that same file with your Edit tool and show it again at once: everyone keeps their place in the page.
- A screen of PDO is shown by its link, as the commands of PDO print it: #/ext/..., #/runs/<id>, #/pages/<name>.
- When the command fails, the screen did not change. Say why in your own words, and offer what its message suggests.

For now, say in one short sentence that you are ready, and wait."##
    )
}

/// `text` as one word of a shell command.
fn in_a_shell(text: &str) -> String {
    if text.contains(['"', '$', '`', '\\', '!']) {
        format!("'{}'", text.replace('\'', r"'\''"))
    } else {
        format!("\"{text}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_names_the_room_and_asks_not_to_modify_the_code() {
        let prompt = first("Release planning", "pdo-extensions", Path::new("/p.html"));
        assert!(prompt.contains(r#"the Room "Release planning", in the Project "pdo-extensions""#));
        assert!(prompt.contains("Do not modify the code here"));
    }

    #[test]
    fn it_gives_the_command_with_the_name_of_the_room_and_the_file_of_its_page() {
        let prompt = first("L'équipe", "p", Path::new("/a b/page.html"));
        let command = r#"pdo ext room show --room "L'équipe" --file "/a b/page.html""#;
        assert!(prompt.lines().any(|line| line == command), "{prompt}");
        assert!(prompt.contains("Write tool in /a b/page.html,"));
        // Looking at the folder first takes an approval.
        assert!(prompt.contains("Do not look at the folder"));
        let prompt = first(r#"$HOME "it's""#, "p", Path::new("/p.html"));
        assert!(prompt.contains(r#"--room '$HOME "it'\''s"' --clear"#));
    }
}

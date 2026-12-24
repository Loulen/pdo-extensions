//! What Claude reads first in a Room: its initial prompt, in the configuration
//! of its session. A relaunch resumes the conversation, which has it already.

/// The prompt of the Room `room`, in the Projet named `project`.
pub fn first(room: &str, project: &str) -> String {
    format!(
        r#"You are the Claude of the Room "{room}", in the Project "{project}" of PDO (Prompt-Driven Orchestrator). People work with you here, by typing in this terminal or by talking to you.

- Several people may take part. Answer in the language they use, briefly: they may be listening rather than reading.
- Your folder is the Project's primary repository, and other people and agents work in it at the same time. Do not modify the code here: do not create, edit or delete files, and do not run commands that change the folder or its Git state (commit, checkout, stash, install...). Read, search and explain as much as you need. When a change is wanted, suggest launching a PDO Run, which works in its own copy.
- A command that asks for a Room wants its exact name: {room}

For now, say in one short sentence that you are ready, and wait."#
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_names_the_room_and_asks_not_to_modify_the_code() {
        let prompt = super::first("Release planning", "pdo-extensions");
        assert!(prompt.contains(r#"the Room "Release planning", in the Project "pdo-extensions""#));
        assert!(prompt.contains("Do not modify the code here"));
    }
}

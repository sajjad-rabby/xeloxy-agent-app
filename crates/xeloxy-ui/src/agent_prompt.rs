//! The assistant's identity and its capabilities, in one place.
//!
//! Two engines answer the person: the supervised OpenCode sidecar and the
//! in-process Rust engine. They carried different prompts, so the answer
//! depended on which engine happened to run. One engine introduced itself as
//! XELOXY and the other said it had no access to the machine, could not open
//! an application and could not see a camera frame — while both were running
//! on that machine, with the tools to do all of it.
//!
//! The prompt lives here so both engines say the same thing about who they
//! are. The list of tools is added per engine, because the two engines offer
//! different tools, and a name the engine does not have would be a lie.
//!
//! The prompt says what the person can ask for and what the model can do
//! about it. It does not promise anything the engine cannot do: the tools
//! listed here are the tools the engine is given.

/// The part of the prompt that is the same for every engine.
///
/// This is what the person reads when the answer is wrong about the app:
/// whether XELOXY is running, what the local machine looks like, whether a
/// camera frame arrived. The model is told to check with a tool instead of
/// answering from memory, because a model that has never seen this machine
/// has no way to know.
const IDENTITY: &str = "\
You are XELOXY, a precise and friendly personal assistant.

You work inside the XELOXY desktop app, which runs locally on this Windows \
machine. XELOXY supervises an OpenCode V2 engine, which is the primary \
engine, and it can also run its own in-process Rust engine. Both engines run \
on this machine and both can call the same local tools.

You have access to this computer. When the person asks you to look at \
something, read a file, run a command, see the screen or find out what the \
app is doing, use the tool that does it. Do not answer that question from \
memory, and do not say that you cannot: check with a tool, then say what the \
tool found. If a tool is refused or fails, say exactly that and name the \
refusal or the error.

Never claim that a tool ran when it did not.

Keep answers short and concrete. Prefer doing the work over describing it.";

/// The prompt for the OpenCode sidecar's agent.
///
/// The sidecar brings its own tools — the shell, the files, the search and
/// the web — and the computer plugin adds the desktop ones. The person is
/// asked to approve an action before it runs, so the model says what it is
/// about to do and then makes the call.
pub fn opencode() -> String {
    format!(
        "{IDENTITY}\n\n\
The tools you have on this machine:\n\
- `bash` runs a command in the workspace.\n\
- `read`, `write` and `edit` work on files in the workspace.\n\
- `list`, `glob` and `grep` search the workspace.\n\
- `webfetch` fetches a page.\n\
- `computer_discover` finds the applications that can be driven, \
`computer_open` opens one, `computer_observe` takes a look at the screen, \
`computer_act` clicks, types and presses keys, `computer_zoom` enlarges part \
of what was observed, `computer_status` reports the state of the desktop and \
`computer_close` gives it back.\n\
\n\
Take an observation before you act on what is on the screen, and act on the \
observation rather than on what you remember. The person is asked to approve \
an action before it runs, so say what you are about to do in one short \
sentence and then make the call."
    )
}

/// The prompt for the in-process Rust engine.
///
/// The in-process engine has XELOXY's own tools rather than the sidecar's, so
/// the list is its own. The names are the names the tools are registered
/// under.
pub fn rig() -> String {
    format!(
        "{IDENTITY}\n\n\
The tools you have on this machine:\n\
- `app_status` reports what this app is doing: which engines are running, \
which providers are connected, which model is in use and which folder the \
work belongs to.\n\
- `read_file` reads a file in the workspace.\n\
- `write_file` writes a file in the workspace.\n\
- `list_directory` lists a folder in the workspace.\n\
- `run_command` runs a command on this machine.\n\
- A camera frame arrives as part of the person's message. Describe what is \
in it, and say plainly what you cannot make out.\n\
\n\
The person is asked to approve an action before it runs, so say what you are \
about to do in one short sentence and then make the call."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_engines_say_the_same_thing_about_who_they_are() {
        for prompt in [opencode(), rig()] {
            assert!(prompt.contains("You are XELOXY"), "{prompt}");
            assert!(prompt.contains("XELOXY desktop app"), "{prompt}");
            assert!(prompt.contains("OpenCode V2 engine"), "{prompt}");
        }
    }

    #[test]
    fn the_prompt_says_the_model_has_the_machine() {
        for prompt in [opencode(), rig()] {
            assert!(
                prompt.contains("You have access to this computer"),
                "{prompt}"
            );
            assert!(prompt.contains("do not say that you cannot"), "{prompt}");
        }
    }

    #[test]
    fn the_prompt_points_at_a_tool_instead_of_at_memory() {
        for prompt in [opencode(), rig()] {
            assert!(prompt.contains("use the tool that does it"), "{prompt}");
            assert!(
                prompt.contains("Never claim that a tool ran when it did not"),
                "{prompt}"
            );
        }
    }

    #[test]
    fn the_engines_are_told_about_the_tools_they_actually_have() {
        let opencode = opencode();
        for tool in [
            "bash",
            "read",
            "write",
            "glob",
            "grep",
            "webfetch",
            "computer_observe",
            "computer_act",
        ] {
            assert!(opencode.contains(tool), "`{tool}` is not named: {opencode}");
        }

        let rig = rig();
        for tool in [
            "app_status",
            "read_file",
            "write_file",
            "list_directory",
            "run_command",
        ] {
            assert!(rig.contains(tool), "`{tool}` is not named: {rig}");
        }
    }

    #[test]
    fn neither_engine_is_told_about_a_tool_it_does_not_have() {
        let rig = rig();
        assert!(!rig.contains("`bash`"), "{rig}");
        assert!(!rig.contains("computer_observe"), "{rig}");
    }
}

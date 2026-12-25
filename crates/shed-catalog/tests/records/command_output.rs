use shed_proto::CommandOutput;

use super::record;

#[test]
fn claude_wraps_its_output_and_codex_sends_it_in_pieces() {
    let claude = record("claude").command_output.expect("a table");
    let failed = claude.unfenced("```\nExit code 2\nboom\n```");
    assert_eq!(claude.exit(failed), Some((2, "boom\n")));
    assert_eq!(claude.exit("Exit code 1"), Some((1, "")));
    for other in ["", "boom\nExit code 2", "Exit code many", "exit code 2"] {
        assert_eq!(claude.exit(other), None, "{other}");
    }
    let codex = record("codex").command_output.expect("a table");
    assert_eq!(codex.pieces, ["terminal_output_delta", "terminal_output"]);
    assert_eq!((codex.fenced, codex.exit("Exit code 2")), (false, None));
    assert_eq!(record("gemini").command_output, None);
}

#[test]
fn only_a_whole_fence_is_taken_off_and_only_where_the_record_says_so() {
    let fenced = CommandOutput {
        fenced: true,
        ..CommandOutput::default()
    };
    for (text, inner) in [
        ("```console\na\n```", "a\n"),
        ("````console\n```\na\n```\n````", "```\na\n```\n"),
        ("```\n```", ""),
        ("```console\na", "```console\na"),
        ("``\na\n``", "``\na\n``"),
        ("a\nb", "a\nb"),
        ("a", "a"),
        ("", ""),
    ] {
        assert_eq!(fenced.unfenced(text), inner, "{text}");
        assert_eq!(CommandOutput::default().unfenced(text), text);
    }
}

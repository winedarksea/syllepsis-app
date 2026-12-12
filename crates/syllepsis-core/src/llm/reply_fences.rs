//! Models often wrap a whole reply in a markdown code fence despite being told not to. Every
//! consumer that stores or parses a reply removes that one wrapper here, so a body, a merge draft
//! or a JSON array never carries the fence.

use crate::markdown::dialect::strip_comments;

const FENCE: &str = "```";
/// Info strings of fences that wrap a reply rather than mark code: a reply that is one ```sh
/// block is code, and removing its fence would silently turn it into prose.
const WRAPPER_INFO_STRINGS: [&str; 7] = ["", "markdown", "md", "text", "txt", "json", "yaml"];

/// The reply without one fence that wraps the whole of it, trimmed. Only a wrapper fence is
/// removed: no info string, or one of [`WRAPPER_INFO_STRINGS`]. A reply holding any other fence is returned trimmed but otherwise as is:
/// "```a``` text ```b```" starts and ends with a fence without being wrapped in one.
pub fn unwrap_whole_reply_fence(reply: &str) -> &str {
    let trimmed = reply.trim();
    let Some(after_opener) = trimmed.strip_prefix(FENCE) else {
        return trimmed;
    };
    let Some((info_string, rest)) = after_opener.split_once('\n') else {
        return trimmed;
    };
    if !WRAPPER_INFO_STRINGS.contains(&info_string.trim().to_ascii_lowercase().as_str()) {
        return trimmed;
    }
    match rest.trim_end().strip_suffix(FENCE) {
        Some(inner) if !inner.contains(FENCE) => inner.trim(),
        _ => trimmed,
    }
}

/// A reply that replaces a note body, without a fence wrapping the whole of it, unless the note's
/// own body (comments aside) is one whole fenced block, whatever its info string: a code-only note
/// keeps its fence even when the model answers with a bare ``` wrapper.
pub fn body_reply_without_wrapping_fence(reply: &str, parent_body: &str) -> String {
    if is_one_whole_fenced_block(&strip_comments(parent_body)) {
        reply.trim().to_string()
    } else {
        unwrap_whole_reply_fence(reply).to_string()
    }
}

/// True when the text is a single fenced block: it opens with a fence line, closes with a fence
/// and holds no other fence.
fn is_one_whole_fenced_block(text: &str) -> bool {
    let trimmed = text.trim();
    let Some(after_opener) = trimmed.strip_prefix(FENCE) else {
        return false;
    };
    let Some((_info_string, rest)) = after_opener.split_once('\n') else {
        return false;
    };
    matches!(rest.trim_end().strip_suffix(FENCE), Some(inner) if !inner.contains(FENCE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_one_wrapper_fence_with_a_prose_or_data_info_string() {
        assert_eq!(unwrap_whole_reply_fence("  plain \n"), "plain");
        assert_eq!(unwrap_whole_reply_fence("```\nbody\n```"), "body");
        assert_eq!(
            unwrap_whole_reply_fence("```markdown\n# H\ntext\n```\n"),
            "# H\ntext"
        );
        assert_eq!(
            unwrap_whole_reply_fence("```yaml\nassessment: X\nnotes: y\n```"),
            "assessment: X\nnotes: y"
        );
        assert_eq!(unwrap_whole_reply_fence("```json \n[1]\n```"), "[1]");
    }

    #[test]
    fn leaves_replies_holding_other_fences_alone() {
        let two_blocks = "```\na\n```\ntext\n```\nb\n```";
        assert_eq!(unwrap_whole_reply_fence(two_blocks), two_blocks);
        let inline_only = "```a``` text ```b```";
        assert_eq!(unwrap_whole_reply_fence(inline_only), inline_only);
        let unterminated = "```rust\nfn main() {}";
        assert_eq!(unwrap_whole_reply_fence(unterminated), unterminated);
        let shell_block = "```sh\npip install x\n```";
        assert_eq!(unwrap_whole_reply_fence(shell_block), shell_block);
        let prose_after = "```\ncode\n```\nThen run it.";
        assert_eq!(unwrap_whole_reply_fence(prose_after), prose_after);
    }

    #[test]
    fn body_reply_keeps_its_fence_when_the_note_is_one_fenced_block_of_any_language() {
        let shell_note = "```sh\npip install x\n```";
        let bare_fenced_reply = "```\npip install y\n```";
        assert_eq!(
            body_reply_without_wrapping_fence(bare_fenced_reply, shell_note),
            bare_fenced_reply
        );
        assert_eq!(
            body_reply_without_wrapping_fence(bare_fenced_reply, "Prose note."),
            "pip install y"
        );
        let commented_markdown_note = "%%keep%%\n```markdown\n# H\n```";
        assert_eq!(
            body_reply_without_wrapping_fence("```\n# H2\n```", commented_markdown_note),
            "```\n# H2\n```"
        );
    }
}

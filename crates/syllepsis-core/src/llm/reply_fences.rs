//! Models often wrap a whole reply in a markdown code fence despite being told not to. Every
//! consumer that stores or parses a reply removes that one wrapper here, so a body, a merge draft
//! or a JSON array never carries the fence.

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
}

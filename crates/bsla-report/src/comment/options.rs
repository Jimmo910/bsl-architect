//! Comment marker and settings shared by all renderers.

/// Marker for finding and updating the single MR comment.
pub const COMMENT_MARKER: &str = "<!-- bsl-architect:report -->";

/// Artifact links and Unicode character limit (minimum 4000).
pub struct CommentOptions {
    pub artifacts_url: Option<String>,
    pub max_chars: usize,
}

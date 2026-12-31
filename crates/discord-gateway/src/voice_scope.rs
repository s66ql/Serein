//! Scope routing for explicitly enabled parallel authenticated voice sessions.
//! This only filters foreign account updates; it does not claim service support.
pub(crate) fn foreign_scope(
	active_guild: Option<u64>,
	incoming_guild: Option<u64>,
	active_session: Option<&str>,
	incoming_session: Option<&str>,
) -> bool {
	active_guild != incoming_guild
		&& !matches!((active_session, incoming_session), (Some(a), Some(b)) if a == b)
}

#[cfg(test)]
mod tests {
	use super::foreign_scope;

	#[test]
	fn dm_and_guild_are_distinct() {
		assert!(foreign_scope(None, Some(10), Some("a"), Some("b")));
		assert!(foreign_scope(Some(10), None, Some("b"), Some("a")));
	}
	#[test]
	fn different_guilds_are_distinct() {
		assert!(foreign_scope(Some(10), Some(11), Some("a"), Some("b")));
	}
	#[test]
	fn same_scope_still_observes_takeover_or_departure() {
		assert!(!foreign_scope(Some(10), Some(10), Some("a"), Some("b")));
		assert!(!foreign_scope(None, None, Some("a"), None));
	}
	#[test]
	fn same_session_cross_scope_move_is_not_filtered() {
		assert!(!foreign_scope(Some(10), Some(11), Some("a"), Some("a")));
	}
	#[test]
	fn a_foreign_scope_leave_does_not_terminate_our_call() {
		assert!(foreign_scope(Some(10), None, Some("a"), None));
		assert!(foreign_scope(None, Some(10), Some("a"), None));
	}
}

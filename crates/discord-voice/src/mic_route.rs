//! A local transport fence for exclusive-microphone routing.
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub struct MicRoute(AtomicU64);

impl MicRoute {
	pub fn set_blocked(&self, blocked: bool) {
		let _ = self
			.0
			.fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
				if (current & 1 != 0) == blocked {
					None
				} else {
					current.checked_add(1)
				}
			});
	}
	pub fn revision(&self) -> u64 {
		self.0.load(Ordering::Acquire)
	}
	pub fn allows(&self, revision: u64) -> bool {
		revision & 1 == 0 && self.revision() == revision
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn a_close_and_reopen_invalidates_old_capture_permission() {
		let route = MicRoute::default();
		let before = route.revision();
		assert!(route.allows(before));
		route.set_blocked(true);
		assert!(!route.allows(before));
		assert!(!route.allows(route.revision()));
		route.set_blocked(false);
		assert!(!route.allows(before));
		assert!(route.allows(route.revision()));
	}
}

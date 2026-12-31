//! Fixed two-slot session ownership and local audio routing policy.
//!
//! This module does not open sockets, devices or load credentials. The desktop
//! must bind each slot to its own authenticated account runtime and enforce
//! routing revisions at the final media send boundary.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
	Primary,
	Secondary,
}

impl Slot {
	const fn index(self) -> usize {
		match self {
			Self::Primary => 0,
			Self::Secondary => 1,
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
	pub slot: Slot,
	pub account: u64,
	pub generation: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachError {
	Occupied,
	DuplicateAccount,
	GenerationExhausted,
}

pub struct Sessions<T> {
	entries: [Option<(Scope, T)>; 2],
	next_generation: u64,
}

impl<T> Default for Sessions<T> {
	fn default() -> Self {
		Self {
			entries: [None, None],
			next_generation: 0,
		}
	}
}

impl<T> Sessions<T> {
	/// The owner must explicitly authenticate each account before attaching it.
	pub fn attach(&mut self, slot: Slot, account: u64, runtime: T) -> Result<Scope, AttachError> {
		if self.entries[slot.index()].is_some() {
			return Err(AttachError::Occupied);
		}
		if self
			.entries
			.iter()
			.flatten()
			.any(|(scope, _)| scope.account == account)
		{
			return Err(AttachError::DuplicateAccount);
		}
		self.next_generation = self
			.next_generation
			.checked_add(1)
			.ok_or(AttachError::GenerationExhausted)?;
		let scope = Scope {
			slot,
			account,
			generation: self.next_generation,
		};
		self.entries[slot.index()] = Some((scope, runtime));
		Ok(scope)
	}

	pub fn get(&self, scope: Scope) -> Option<&T> {
		self.entries[scope.slot.index()]
			.as_ref()
			.filter(|(current, _)| *current == scope)
			.map(|(_, runtime)| runtime)
	}

	pub fn get_mut(&mut self, scope: Scope) -> Option<&mut T> {
		self.entries[scope.slot.index()]
			.as_mut()
			.filter(|(current, _)| *current == scope)
			.map(|(_, runtime)| runtime)
	}

	pub fn detach(&mut self, scope: Scope) -> Option<T> {
		self.get(scope)?;
		self.entries[scope.slot.index()]
			.take()
			.map(|(_, runtime)| runtime)
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
	#[default]
	VoiceActivity,
	PushToTalk,
	ListenOnly,
}

/// Runtime facts are supplied by the owning account's existing voice reducer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioState {
	pub mode: InputMode,
	pub connected: bool,
	pub secure: bool,
	pub microphone_ready: bool,
	pub voice_active: bool,
	/// Includes the existing effective PTT release delay.
	pub ptt_active: bool,
	pub muted: bool,
	pub deafened: bool,
	pub server_muted: bool,
	pub server_deafened: bool,
	pub speak_allowed: bool,
	pub push_to_mute: bool,
	pub volume: u16,
}

impl Default for AudioState {
	fn default() -> Self {
		Self {
			mode: InputMode::VoiceActivity,
			connected: false,
			secure: false,
			microphone_ready: false,
			voice_active: false,
			ptt_active: false,
			muted: true,
			deafened: false,
			server_muted: false,
			server_deafened: false,
			speak_allowed: false,
			push_to_mute: false,
			volume: 100,
		}
	}
}

impl AudioState {
	fn transmit(self) -> bool {
		self.connected
			&& self.secure
			&& self.microphone_ready
			&& self.speak_allowed
			&& !self.muted
			&& !self.deafened
			&& !self.server_muted
			&& !self.server_deafened
			&& !self.push_to_mute
			&& match self.mode {
				InputMode::VoiceActivity => self.voice_active,
				InputMode::PushToTalk => self.ptt_active,
				InputMode::ListenOnly => false,
			}
	}

	fn playback(self) -> u16 {
		if self.connected && self.secure && !self.deafened && !self.server_deafened {
			self.volume.min(200)
		} else {
			0
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
	pub exclusive_mic: bool,
	pub duck_playback: bool,
	pub duck_percent: u16,
}

impl Default for Policy {
	fn default() -> Self {
		Self {
			exclusive_mic: true,
			duck_playback: false,
			duck_percent: 25,
		}
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Routes {
	pub transmit: [bool; 2],
	pub volume: [u16; 2],
}

impl Policy {
	pub fn routes(self, primary: AudioState, secondary: AudioState) -> Routes {
		let secondary_ptt = secondary.mode == InputMode::PushToTalk && secondary.ptt_active;
		let secondary_tx = secondary.transmit();
		let mut primary_volume = primary.playback();
		if self.duck_playback && secondary_tx {
			primary_volume = primary_volume * self.duck_percent.min(100) / 100;
		}
		Routes {
			transmit: [
				primary.transmit() && !(self.exclusive_mic && secondary_ptt),
				secondary_tx,
			],
			volume: [primary_volume, secondary.playback()],
		}
	}
}

/// Tokens for captured frames; the sender must reject stale tokens immediately
/// before encoding/sending, and flush any buffered frames on a revision change.
/// Revisions belong to one router lifetime, not a reusable global identifier.
#[derive(Default)]
pub struct MicGate {
	routes: [bool; 2],
	revisions: [u64; 2],
}

impl MicGate {
	pub fn update(&mut self, routes: Routes) {
		for (index, enabled) in routes.transmit.into_iter().enumerate() {
			if self.routes[index] != enabled {
				if let Some(revision) = self.revisions[index].checked_add(1) {
					self.revisions[index] = revision;
					self.routes[index] = enabled;
				} else {
					self.routes[index] = false;
				}
			}
		}
	}

	pub fn token(&self, slot: Slot) -> Option<u64> {
		self.routes[slot.index()].then_some(self.revisions[slot.index()])
	}

	pub fn accepts(&self, slot: Slot, token: u64) -> bool {
		self.token(slot) == Some(token)
	}

	/// Call before attaching/replacing a transport, even when its route is unchanged.
	pub fn invalidate(&mut self, slot: Slot) {
		let index = slot.index();
		self.routes[index] = false;
		self.revisions[index] = self.revisions[index].saturating_add(1);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ready() -> AudioState {
		AudioState {
			connected: true,
			secure: true,
			microphone_ready: true,
			speak_allowed: true,
			muted: false,
			voice_active: true,
			..Default::default()
		}
	}

	#[test]
	fn replacing_one_account_cannot_accept_its_old_events_or_detach_the_other() {
		let mut sessions = Sessions::default();
		let primary = sessions.attach(Slot::Primary, 10, "primary").unwrap();
		assert_eq!(
			sessions.attach(Slot::Secondary, 10, "duplicate"),
			Err(AttachError::DuplicateAccount)
		);
		let secondary = sessions.attach(Slot::Secondary, 20, "secondary").unwrap();
		assert_eq!(sessions.detach(secondary), Some("secondary"));
		let replacement = sessions.attach(Slot::Secondary, 20, "replacement").unwrap();
		assert!(sessions.get_mut(secondary).is_none());
		assert_eq!(sessions.detach(secondary), None);
		assert_eq!(sessions.get(primary), Some(&"primary"));
		assert_eq!(sessions.get(replacement), Some(&"replacement"));
	}

	#[test]
	fn exclusive_ptt_rejects_pre_switch_frames_and_preserves_manual_mute() {
		let policy = Policy::default();
		let mut p = ready();
		let mut s = AudioState {
			mode: InputMode::PushToTalk,
			..ready()
		};
		let mut gate = MicGate::default();
		gate.update(policy.routes(p, s));
		let old = gate.token(Slot::Primary).unwrap();
		s.ptt_active = true;
		gate.update(policy.routes(p, s));
		assert!(!gate.accepts(Slot::Primary, old));
		let secondary_frame = gate.token(Slot::Secondary).unwrap();
		s.ptt_active = false;
		gate.update(policy.routes(p, s));
		assert!(!gate.accepts(Slot::Secondary, secondary_frame));
		assert!(!gate.accepts(Slot::Primary, old));
		assert!(gate.token(Slot::Primary).is_some());
		p.muted = true;
		assert_eq!(policy.routes(p, s).transmit, [false, false]);
	}

	#[test]
	fn blocked_secondary_ptt_fails_closed_and_deafen_is_independent() {
		let p = ready();
		let s = AudioState {
			mode: InputMode::PushToTalk,
			ptt_active: true,
			server_muted: true,
			server_deafened: true,
			..ready()
		};
		assert_eq!(
			Policy::default().routes(p, s),
			Routes {
				transmit: [false, false],
				volume: [100, 0]
			}
		);
		let no_exclusive = Policy {
			exclusive_mic: false,
			..Default::default()
		};
		assert_eq!(no_exclusive.routes(p, s).transmit, [true, false]);
	}

	#[test]
	fn playback_ducking_does_not_change_other_call_volume_or_override_deafen() {
		let policy = Policy {
			duck_playback: true,
			duck_percent: 25,
			..Default::default()
		};
		let p = AudioState {
			volume: 200,
			..ready()
		};
		let s = AudioState {
			mode: InputMode::PushToTalk,
			ptt_active: true,
			volume: 60,
			..ready()
		};
		assert_eq!(policy.routes(p, s).volume, [50, 60]);
		assert_eq!(
			policy
				.routes(
					AudioState {
						deafened: true,
						..p
					},
					s
				)
				.volume,
			[0, 60]
		);
	}

	#[test]
	fn replacing_transport_invalidates_old_audio_even_if_route_does_not_change() {
		let mut gate = MicGate::default();
		let routes = Policy::default().routes(ready(), AudioState::default());
		gate.update(routes);
		let old = gate.token(Slot::Primary).unwrap();
		gate.invalidate(Slot::Primary);
		gate.update(routes);
		assert!(!gate.accepts(Slot::Primary, old));
	}
}

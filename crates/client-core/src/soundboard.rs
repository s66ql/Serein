//! Account- and call-scoped soundboard selection. No audio or network I/O here.
use crate::auth::Failure;
use model::Id;

pub const MAX_SOUNDS: usize = 128;
pub const MAX_NAME_BYTES: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sound {
	pub id: Id,
	pub guild: Option<Id>,
	pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
	pub channel: Id,
	pub guild: Id,
	pub call: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
	Load,
	Play { id: Id, guild: Option<Id> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
	pub scope: Scope,
	pub action: Action,
}

pub struct Event {
	pub request: Request,
	pub result: Result<Vec<Sound>, Failure>,
}

impl Event {
	pub fn bytes(&self) -> usize {
		self.result.as_ref().map_or(0, |sounds| {
			sounds.capacity() * std::mem::size_of::<Sound>()
				+ sounds
					.iter()
					.map(|sound| sound.name.capacity())
					.sum::<usize>()
		})
	}
}

#[derive(Default)]
pub struct State {
	scope: Option<Scope>,
	pending: Option<Request>,
	sounds: Vec<Sound>,
	error: Option<Failure>,
}

impl State {
	pub fn sounds(&self, scope: Scope) -> &[Sound] {
		if self.scope == Some(scope) {
			&self.sounds
		} else {
			&[]
		}
	}

	pub fn pending(&self, scope: Scope) -> bool {
		self.pending.is_some_and(|request| request.scope == scope)
	}

	pub fn error(&self, scope: Scope) -> Option<Failure> {
		if self.scope == Some(scope) {
			self.error
		} else {
			None
		}
	}

	pub fn start(&mut self, scope: Scope, action: Action) -> Option<Request> {
		if self.scope != Some(scope) {
			*self = Self {
				scope: Some(scope),
				..Self::default()
			};
		}
		if self.pending.is_some() {
			return None;
		}
		if let Action::Play { id, guild } = action
			&& !self
				.sounds
				.iter()
				.any(|sound| sound.id == id && sound.guild == guild)
		{
			return None;
		}
		let request = Request { scope, action };
		self.pending = Some(request);
		self.error = None;
		Some(request)
	}

	pub fn apply(&mut self, current: Option<Scope>, event: Event) {
		if current != Some(event.request.scope) || self.pending != Some(event.request) {
			return;
		}
		self.pending = None;
		match event.result {
			Ok(sounds) => {
				if event.request.action == Action::Load {
					self.sounds = sounds
						.into_iter()
						.filter(|sound| {
							sound.name.len() <= MAX_NAME_BYTES
								&& !sound.name.is_empty()
								&& sound
									.guild
									.is_none_or(|guild| guild == event.request.scope.guild)
						})
						.take(MAX_SOUNDS)
						.collect();
				}
			}
			Err(error) => self.error = Some(error),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn scope(call: u64) -> Scope {
		Scope {
			channel: Id(1),
			guild: Id(2),
			call,
		}
	}

	#[test]
	fn old_call_catalog_cannot_authorize_a_sound_in_replacement_call() {
		let mut state = State::default();
		let first = state.start(scope(1), Action::Load).unwrap();
		let second = state.start(scope(2), Action::Load).unwrap();
		let sound = Sound {
			id: Id(3),
			guild: Some(Id(2)),
			name: "Test".into(),
		};
		state.apply(
			Some(scope(2)),
			Event {
				request: first,
				result: Ok(vec![sound.clone()]),
			},
		);
		assert!(state.sounds(scope(2)).is_empty());
		assert!(state.pending(scope(2)));
		state.apply(
			Some(scope(2)),
			Event {
				request: second,
				result: Ok(vec![sound]),
			},
		);
		assert!(
			state
				.start(
					scope(2),
					Action::Play {
						id: Id(3),
						guild: Some(Id(2))
					}
				)
				.is_some()
		);
		assert!(
			state
				.start(
					scope(2),
					Action::Play {
						id: Id(3),
						guild: Some(Id(2))
					}
				)
				.is_none()
		);
	}

	#[test]
	fn unknown_sound_and_other_guild_are_rejected() {
		let mut state = State::default();
		let request = state.start(scope(1), Action::Load).unwrap();
		state.apply(
			Some(scope(1)),
			Event {
				request,
				result: Ok(vec![
					Sound {
						id: Id(3),
						guild: Some(Id(9)),
						name: "Other".into(),
					},
					Sound {
						id: Id(4),
						guild: None,
						name: "Default".into(),
					},
				]),
			},
		);
		assert!(
			state
				.start(
					scope(1),
					Action::Play {
						id: Id(3),
						guild: Some(Id(9))
					}
				)
				.is_none()
		);
		assert!(
			state
				.start(
					scope(1),
					Action::Play {
						id: Id(4),
						guild: None
					}
				)
				.is_some()
		);
	}
}

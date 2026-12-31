//! A second explicitly selected Gateway session for the current saved account.
//! Never shares the foreground session's event or command queues.
use crate::{connection, voice};
use client_core::{
	Command, Event, State,
	auth::{AuthState, SessionSecret},
};
use eframe::egui;
use model::Id;
use std::sync::Arc;
use tokio::runtime::{Handle, Runtime};
use ui::secondary_voice::{Action, View};

pub struct Secondary {
	account: Option<Id>,
	loading: bool,
	generation: u64,
	connection: Option<connection::Connection>,
	state: State,
	voice: voice::Voice,
	messaging: ui::MessagingUi,
	status: &'static str,
}

impl Default for Secondary {
	fn default() -> Self {
		let mut messaging = ui::MessagingUi::default();
		messaging.voice_push_to_talk = true;
		messaging.voice_muted = true;
		messaging.voice_available = true;
		Self {
			account: None,
			loading: false,
			generation: 0,
			connection: None,
			state: State::default(),
			voice: voice::Voice::default(),
			messaging,
			status: "",
		}
	}
}

impl Secondary {
	pub fn loading(&self) -> bool {
		self.loading
	}
	pub fn account(&self) -> Option<Id> {
		self.account
	}
	pub fn guild(&self) -> Option<Id> {
		self.state
			.voice
			.active
			.as_ref()
			.filter(|call| call.phase != client_core::voice::Phase::Failed)
			.and_then(|call| call.guild)
	}
	pub fn begin(&mut self, account: Id) -> bool {
		if self.account.is_some() {
			return false;
		}
		self.account = Some(account);
		self.loading = true;
		self.status = "";
		true
	}
	pub fn loaded(
		&mut self,
		result: Result<Option<SessionSecret>, platform::CredentialError>,
		runtime: &Handle,
		ctx: &egui::Context,
	) {
		self.loading = false;
		let Some(account) = self.account else {
			return;
		};
		let Ok(Some(secret)) = result else {
			self.status = "Saved login unavailable";
			return;
		};
		let Some(generation) = self.generation.checked_add(1) else {
			self.stop();
			return;
		};
		self.generation = generation;
		self.state = State::default();
		self.state.generation = generation;
		self.state.auth = AuthState::Authenticating;
		self.voice.set_parallel_voice(true);
		self.connection = Some(connection::Connection::start_secondary(
			runtime,
			Arc::new(secret),
			generation,
			account,
			ctx.clone(),
		));
	}
	pub fn stop(&mut self) {
		self.voice.set_route_blocked(true);
		self.voice.stop();
		self.connection = None;
		self.state = State::default();
		self.account = None;
		self.loading = false;
		self.status = "";
		self.messaging.voice_muted = true;
		self.messaging.voice_deafened = false;
		self.messaging.voice_ptt_active = false;
		self.messaging.voice_push_to_talk = true;
	}
	pub fn ptt_mode(&self) -> bool {
		self.state.voice.active.is_some()
			&& self.messaging.voice_push_to_talk
			&& !self.messaging.voice_muted
			&& !self.messaging.voice_deafened
	}
	pub fn set_ptt(&mut self, held: bool) {
		self.messaging.voice_ptt_active = held;
		self.voice
			.set_route_blocked(self.messaging.voice_push_to_talk && !held);
	}
	fn command(&mut self, command: Command) {
		if let Command::Voice(control) = &command {
			match control {
				client_core::voice::Command::Join {
					channel,
					request,
					ring,
					..
				} => {
					if let Err(message) = self.voice.begin(&self.state, *ring) {
						self.state.apply_voice(client_core::voice::Event::Failed {
							channel: *channel,
							request: *request,
							message,
						});
						return;
					}
				}
				client_core::voice::Command::Leave { .. } => self.voice.hang_up(&self.state),
				_ => {}
			}
		}
		if let Some(connection) = &self.connection {
			if let Err(error) = connection.commands.try_send(command) {
				self.state.command_rejected(error.into_inner());
			}
		} else {
			self.state.command_rejected(command);
		}
	}
	pub fn action(&mut self, action: Action, primary: &State) {
		let command = match action {
			Action::Close => {
				self.stop();
				None
			}
			Action::Connect(_) => None,
			Action::Join(channel)
				if self.state.voice.active.is_none()
					&& self.state.channel(channel).is_some_and(|target| {
						target.guild.is_some()
							&& primary
								.voice
								.active
								.as_ref()
								.is_none_or(|call| call.guild != target.guild)
					}) =>
			{
				self.state.start_call_with_mute(
					channel,
					false,
					self.messaging.voice_muted,
					self.messaging.voice_deafened,
				)
			}
			Action::Join(_) => None,
			Action::Leave => self.state.leave_call(),
			Action::Mute => {
				self.messaging.voice_muted = !self.messaging.voice_muted;
				self.state
					.set_call_mute(self.messaging.voice_muted, self.messaging.voice_deafened)
			}
			Action::Deafen => {
				self.messaging.voice_deafened = !self.messaging.voice_deafened;
				self.state
					.set_call_mute(self.messaging.voice_muted, self.messaging.voice_deafened)
			}
			Action::Volume(volume) => {
				self.messaging.voice_gain.output_percent = volume.min(200);
				None
			}
			Action::Ptt(value) => {
				self.messaging.voice_push_to_talk = value;
				None
			}
			Action::Soundboard(action) => self.state.soundboard_action(action),
		};
		if let Some(command) = command {
			self.command(command);
		}
	}
	pub fn poll(&mut self, runtime: &Runtime, primary: &ui::MessagingUi, ctx: &egui::Context) {
		let mut events = Vec::new();
		let terminal = if let Some(connection) = &mut self.connection {
			for _ in 0..client_core::EVENT_SLOTS {
				match connection.events.try_recv() {
					Ok(event) => events.push(event),
					Err(_) => break,
				}
			}
			for _ in 0..8 {
				if connection.typing.try_recv().is_err() {
					break;
				}
			}
			if let Some(failure) = connection::take_confirmation_failure(
				&mut connection.confirmation_failure,
				&connection.events,
			) {
				events.push(failure);
			}
			*connection.terminal.borrow()
		} else {
			None
		};
		for mut event in events {
			if event.generation != self.state.generation {
				continue;
			}
			let ready =
				event.event.ready_navigation().is_some() || matches!(event.event, Event::Resumed);
			let failure = self.voice.observe(&self.state, &mut event.event);
			self.state.apply(event);
			if ready && let Some(connection) = &self.connection {
				connection.gateway_recovered();
			}
			if let Some(error) = failure
				&& let Some(command) = self.voice.fail_or_rejoin(&mut self.state, error)
			{
				self.command(command);
			}
		}
		if let Some(failure) = terminal {
			self.voice.stop();
			self.connection = None;
			self.state = State::default();
			self.status = failure.label();
			return;
		}
		if self.state.auth != AuthState::Authenticated {
			return;
		}
		self.messaging.voice_input.clone_from(&primary.voice_input);
		self.messaging
			.voice_output
			.clone_from(&primary.voice_output);
		self.messaging.voice_gain.input_percent = primary.voice_gain.input_percent;
		self.messaging.voice_processing = primary.voice_processing.clone();
		self.messaging.voice_microphone_quality = primary.voice_microphone_quality;
		if let Some(command) = self
			.voice
			.poll(runtime, &mut self.state, &mut self.messaging, ctx)
		{
			self.command(command);
		}
		if std::mem::take(&mut self.voice.gateway_check)
			&& let Some(connection) = &self.connection
		{
			connection.reconnect();
		}
		if self.state.voice.active.is_some() {
			ctx.request_repaint_after(std::time::Duration::from_millis(100));
		}
	}
	pub fn view(&self, view: &mut View, primary: &State) {
		view.account = self.account;
		view.ready = self.state.auth == AuthState::Authenticated && self.state.gateway_connected;
		view.status = self.status;
		view.pending = self.loading || (self.connection.is_some() && !view.ready);
		view.muted = self.messaging.voice_muted;
		view.deafened = self.messaging.voice_deafened;
		view.ptt = self.messaging.voice_push_to_talk;
		view.held = self.messaging.voice_ptt_active;
		view.volume = self.messaging.voice_gain.output_percent;
		view.name = self
			.state
			.user
			.as_ref()
			.map(|user| user.name.clone())
			.unwrap_or_default();
		view.call = self.state.voice.active.as_ref().map(|call| {
			let channel = self
				.state
				.channel(call.channel)
				.map(|channel| channel.name.clone())
				.unwrap_or_default();
			let guild = call
				.guild
				.and_then(|guild| self.state.guild(guild))
				.map(|guild| guild.name.clone());
			let name = guild.map_or(channel.clone(), |guild| format!("{channel} / {guild}"));
			(name, call.phase)
		});
		view.channels.clear();
		if view.ready && view.call.is_none() {
			let query = view.query.to_lowercase();
			for channel in self
				.state
				.channels
				.iter()
				.filter(|channel| channel.guild.is_some() && channel.is_guild_voice())
			{
				if !self.state.can_call(channel.id)
					|| primary
						.voice
						.active
						.as_ref()
						.is_some_and(|call| call.guild == channel.guild)
				{
					continue;
				}
				let guild = channel
					.guild
					.and_then(|guild| self.state.guild(guild))
					.map(|guild| guild.name.as_str())
					.unwrap_or("");
				let name = format!("{} / {}", channel.name, guild);
				if name.to_lowercase().contains(&query) {
					view.channels.push((channel.id, name));
					if view.channels.len() == 128 {
						break;
					}
				}
			}
		}
		view.soundboard.clear();
		view.soundboard_allowed = self.state.soundboard_scope().is_some();
		if let Some(scope) = self.state.soundboard_scope() {
			view.soundboard
				.extend_from_slice(self.state.voice.soundboard.sounds(scope));
			view.soundboard_pending = self.state.voice.soundboard.pending(scope);
			view.soundboard_error = self
				.state
				.voice
				.soundboard
				.error(scope)
				.map(|error| error.label());
		} else {
			view.soundboard_pending = false;
			view.soundboard_error = None;
		}
	}
}

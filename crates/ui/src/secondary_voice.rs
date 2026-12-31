//! Small second voice panel using the same native account-card layout.
use client_core::{State, soundboard, voice::Phase};
use model::Id;

#[derive(Clone, Copy)]
pub enum Action {
	Connect(Id),
	Close,
	Join(Id),
	Leave,
	Mute,
	Deafen,
	Volume(u16),
	Ptt(bool),
	Soundboard(soundboard::Action),
}

pub struct View {
	pub action: Option<Action>,
	pub account: Option<Id>,
	pub name: String,
	pub ready: bool,
	pub pending: bool,
	pub status: &'static str,
	pub call: Option<(String, Phase)>,
	pub channels: Vec<(Id, String)>,
	pub query: String,
	pub muted: bool,
	pub deafened: bool,
	pub ptt: bool,
	pub held: bool,
	pub exclusive: bool,
	pub volume: u16,
	pub soundboard_allowed: bool,
	pub soundboard_pending: bool,
	pub soundboard_error: Option<&'static str>,
	pub soundboard: Vec<soundboard::Sound>,
}

impl Default for View {
	fn default() -> Self {
		Self {
			action: None,
			account: None,
			name: String::new(),
			ready: false,
			pending: false,
			status: "",
			call: None,
			channels: Vec::new(),
			query: String::new(),
			muted: true,
			deafened: false,
			ptt: true,
			held: false,
			exclusive: true,
			volume: 100,
			soundboard_allowed: false,
			soundboard_pending: false,
			soundboard_error: None,
			soundboard: Vec::new(),
		}
	}
}

fn label(key: &str) -> String {
	crate::i18n::translate(key)
}

impl View {
	pub(crate) fn show(
		&mut self,
		ui: &mut egui::Ui,
		state: &State,
		accounts: &[model::SavedAccount],
	) -> bool {
		if state.demo {
			return false;
		}
		let own = state.user.as_ref().map(|user| user.id);
		if self.account.is_none()
			&& !accounts
				.iter()
				.any(|account| Some(account.id) == own && account.has_token)
		{
			return false;
		}
		let colors = crate::design::palette(ui);
		ui.push_id("secondary-voice-panel", |ui| {
			egui::Frame::new().inner_margin(8).show(ui, |ui| {
				ui.horizontal(|ui| {
					ui.label(egui::RichText::new(label("voice-secondary-call")).strong());
					if self.account.is_some()
						&& ui
							.small_button("×")
							.on_hover_text(label("voice-call-controls-disconnect"))
							.clicked()
					{
						self.action = Some(Action::Close);
					}
				});
				if self.account.is_none() {
					if let Some(account) = own
						&& ui.button(label("voice-secondary-account")).clicked()
					{
						self.action = Some(Action::Connect(account));
					}
					return;
				}
				if !self.name.is_empty() {
					ui.label(&self.name);
				}
				if self.pending {
					ui.spinner();
				}
				if !self.status.is_empty() {
					ui.label(crate::i18n::translate_if_key(self.status));
				}
				if let Some((name, phase)) = &self.call {
					let connected = matches!(phase, Phase::Connected | Phase::Waiting);
					ui.horizontal(|ui| {
						ui.label(
							egui::RichText::new(label(if connected {
								"voice-panel-connected"
							} else if *phase == Phase::Failed {
								"voice-panel-call-failed"
							} else {
								"voice-panel-connecting"
							}))
							.color(if connected {
								colors.positive
							} else {
								colors.warning
							}),
						);
						if crate::icons::button(
							ui,
							crate::icons::Icon::HangUp,
							24.0,
							&label("voice-call-controls-disconnect"),
						)
						.clicked()
						{
							self.action = Some(Action::Leave);
						}
					});
					ui.label(name);
					ui.horizontal(|ui| {
						if ui
							.small_button(label(if self.muted {
								"voice-mute-toggle-unmute"
							} else {
								"voice-mute-toggle-mute"
							}))
							.clicked()
						{
							self.action = Some(Action::Mute);
						}
						if ui
							.small_button(label(if self.deafened {
								"voice-mute-toggle-undeafen"
							} else {
								"voice-mute-toggle-deafen"
							}))
							.clicked()
						{
							self.action = Some(Action::Deafen);
						}
					});
					let mut volume = self.volume;
					if ui
						.add(
							egui::Slider::new(&mut volume, 0..=200)
								.suffix("%")
								.text(label("voice-voice-popup-content-speaker-volume")),
						)
						.changed()
					{
						self.action = Some(Action::Volume(volume));
					}
					let mut ptt = self.ptt;
					if ui
						.checkbox(&mut ptt, label("voice-voice-popup-content-push-to-talk"))
						.changed()
					{
						self.action = Some(Action::Ptt(ptt));
					}
					if self.ptt {
						ui.checkbox(&mut self.exclusive, label("voice-secondary-exclusive"));
						ui.label(egui::RichText::new(label("voice-secondary-ptt")).color(
							if self.held {
								colors.positive
							} else {
								colors.text
							},
						));
					}
					let response = ui.add_enabled(
						self.soundboard_allowed,
						egui::Button::new(label("voice-soundboard-title")),
					);
					if response.clicked() {
						self.action = Some(Action::Soundboard(soundboard::Action::Load));
					}
					egui::Popup::menu(&response).show(|ui| {
						if self.soundboard_pending {
							ui.spinner();
						}
						if let Some(error) = self.soundboard_error {
							ui.label(crate::i18n::translate_if_key(error));
						}
						if ui
							.add_enabled(
								!self.soundboard_pending,
								egui::Button::new(label("voice-soundboard-refresh")),
							)
							.clicked()
						{
							self.action = Some(Action::Soundboard(soundboard::Action::Load));
						}
						egui::ScrollArea::vertical()
							.max_height(200.0)
							.show(ui, |ui| {
								for sound in &self.soundboard {
									if ui
										.add_enabled(
											!self.soundboard_pending,
											egui::Button::new(sound.name.as_str()),
										)
										.clicked()
									{
										self.action =
											Some(Action::Soundboard(soundboard::Action::Play {
												id: sound.id,
												guild: sound.guild,
											}));
									}
								}
							});
					});
				} else if self.ready {
					ui.add(
						egui::TextEdit::singleline(&mut self.query)
							.hint_text(label("search"))
							.char_limit(128),
					);
					egui::ComboBox::from_id_salt("secondary-channel")
						.selected_text(label("voice-secondary-channel"))
						.show_ui(ui, |ui| {
							egui::ScrollArea::vertical()
								.max_height(240.0)
								.show(ui, |ui| {
									for (channel, name) in &self.channels {
										if ui.button(name.as_str()).clicked() {
											self.action = Some(Action::Join(*channel));
										}
									}
								});
						});
				}
			});
		});
		true
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn panel_uses_only_the_current_saved_account_and_starts_muted() {
		let ctx = egui::Context::default();
		let mut view = View::default();
		let mut state = test_support::voice_demo_state();
		state.demo = false;
		let own = state.user.as_ref().unwrap().id;
		let account = model::SavedAccount {
			id: own,
			name: "fixture".into(),
			display: None,
			avatar: None,
			discriminator: 0,
			has_token: true,
		};
		assert!(view.muted && view.ptt && view.exclusive);
		let mut visible = None;
		ctx.run_ui(Default::default(), |ui| {
			visible = Some(view.show(ui, &state, &[]));
		})
		.drop_without_applying_deltas();
		assert_eq!(visible, Some(false));
		ctx.run_ui(Default::default(), |ui| {
			visible = Some(view.show(ui, &state, std::slice::from_ref(&account)));
		})
		.drop_without_applying_deltas();
		assert_eq!(visible, Some(true));
	}
}

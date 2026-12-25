// SPDX-License-Identifier: MIT
use mod_api::{Hooks, Registrar, RegistrationContext, SettingSpec};

#[derive(Default)]
struct ChatHeads;

#[mod_api::horizon_mod]
impl Hooks for ChatHeads {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = registrar.register_setting(SettingSpec::toggle(
            "heads",
            "chatheads.setting.heads",
            true,
        ));
    }

    // Let the chat layout own wrapping, history, opacity and head placement.
    fn client_chat_received(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::ClientChatReceivedEvent<'_>,
    ) -> mod_api::Flow {
        use mod_api::{Flow, Text, text::{TextContent, TextObject, TextProfile}};
        if event.system || event.overlay || event.sender == 0 || event.cancelled
            || host.setting("chatheads", "heads").as_deref() == Some("false")
        {
            return Flow::Continue;
        }
        let mut profile = TextProfile::default();
        profile.id = Some([(event.sender >> 64) as u64, event.sender as u64]);
        let head = Text::new(TextContent::Object(TextObject::Player {
            profile,
            hat: true,
            fallback: Some(Box::new(Text::literal(""))),
        }));
        let body = std::mem::replace(event.message, Text::literal(""));
        *event.message = head.append(Text::literal(" ")).append(body);
        Flow::Continue
    }
}

//! Code-driven i18n lookup and rendering layer.

pub mod ja;

use crate::structs::languages::{
    ApiCode, AppMsg, BroadcastEvent, ConsoleLogDetailCode, GuiMsg, GuiMsgCode, Locale,
    LogCategoryCode, ModLabelCode, ResultBadgeCode, ServerMsg, ServerMsgCode,
};

/// Returns the currently active UI and log locale.
#[must_use]
pub fn active_locale() -> Locale {
    Locale::Ja
}

/// Renders a parameterized application-level message in the active locale.
#[must_use]
pub fn render_app(msg: &AppMsg<'_>) -> String {
    match active_locale() {
        Locale::Ja => ja::app::render(msg),
    }
}

/// Returns the localized display label for a MOD or script code.
#[must_use]
pub fn mod_label(code: ModLabelCode) -> &'static str {
    match active_locale() {
        Locale::Ja => ja::mods::label(code),
    }
}

/// Returns the optional localized description for a MOD code.
#[must_use]
pub fn mod_description(code: ModLabelCode) -> Option<&'static str> {
    match active_locale() {
        Locale::Ja => ja::mods::description(code),
    }
}

/// Returns a static localized server supervisor or map label string.
#[must_use]
pub fn server_text(code: ServerMsgCode) -> &'static str {
    match active_locale() {
        Locale::Ja => ja::server::text(code),
    }
}

/// Renders a parameterized server supervisor message in the active locale.
#[must_use]
pub fn render_server(msg: &ServerMsg<'_>) -> String {
    match active_locale() {
        Locale::Ja => ja::server::render(msg),
    }
}

/// Returns the localized toast message for an Admin Console `ApiCode`.
#[must_use]
pub fn api_text(code: ApiCode) -> &'static str {
    match active_locale() {
        Locale::Ja => ja::console::api_text(code),
    }
}

/// Returns the localized Admin Console log category badge label.
#[must_use]
pub fn log_category_text(code: LogCategoryCode) -> &'static str {
    match active_locale() {
        Locale::Ja => ja::console::log_category_text(code),
    }
}

/// Renders a localized Admin Console result status badge with optional error `suffix`.
#[must_use]
pub fn render_result_badge(code: ResultBadgeCode, suffix: &str) -> String {
    match active_locale() {
        Locale::Ja => ja::console::render_result_badge(code, suffix),
    }
}

/// Returns a static localized Admin Console log detail phrase.
#[must_use]
pub fn console_detail_text(code: ConsoleLogDetailCode) -> &'static str {
    match active_locale() {
        Locale::Ja => ja::console::detail_text(code),
    }
}

/// Maps an internal English player role key to its localized display name.
#[must_use]
pub fn player_role_name(role_key: &str) -> Option<&'static str> {
    match active_locale() {
        Locale::Ja => ja::console::player_role_name(role_key),
    }
}

/// Maps a UE4 Blueprint class or inventory item path to its localized display name.
#[must_use]
pub fn actor_display_name(key: &str) -> Option<&'static str> {
    match active_locale() {
        Locale::Ja => ja::console::actor_display_name(key),
    }
}

/// Renders a structured in-game broadcast notice event in the active locale.
#[must_use]
pub fn render_broadcast(event: &BroadcastEvent<'_>) -> String {
    match active_locale() {
        Locale::Ja => ja::console::render_broadcast(event),
    }
}

/// Wraps `message` in locale-appropriate quotation marks for log output.
#[must_use]
pub fn quote_message(message: &str) -> String {
    match active_locale() {
        Locale::Ja => ja::console::quote_message(message),
    }
}

/// Returns a static localized desktop GUI status or error message.
#[must_use]
pub fn gui_text(code: GuiMsgCode) -> &'static str {
    match active_locale() {
        Locale::Ja => ja::gui::text(code),
    }
}

/// Renders a parameterized desktop GUI message in the active locale.
#[must_use]
pub fn render_gui(msg: &GuiMsg<'_>) -> String {
    match active_locale() {
        Locale::Ja => ja::gui::render(msg),
    }
}

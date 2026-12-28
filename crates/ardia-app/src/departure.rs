//! Where a pressed link goes, asked when the mouse button goes down. Once the page is being left, Chromium answers nothing about it any
//! more, and on Windows the engine does not report the link under the pointer.

use std::time::{Duration, Instant};

use ardia_state::TabId;
use serde_json::Value;

use crate::coordinator::AppCoordinator;

/// A press this long ago has nothing to do with a page that starts to load now.
const FRESH: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug)]
pub(crate) struct Pressed {
    tab: TabId,
    at: Instant,
    answer: Value,
}

/// The left mouse button went down somewhere in Ardia. Called from the message hook, so the asking waits for the next turn.
pub(crate) fn note_press(at: Instant) {
    let Some(app) = crate::mouse_shortcuts::coordinator().get().and_then(|app| app.upgrade()) else {
        return;
    };
    let state = app.store().snapshot();
    let Some(tab) = state
        .focus_order
        .first()
        .and_then(|window| state.active_tab(window.as_str()))
        .filter(|tab| tab.url.starts_with("http://") || tab.url.starts_with("https://"))
        .map(|tab| tab.id.clone())
    else {
        return;
    };
    let asker = app.clone();
    app.spawn(async move {
        if let Some(answer) = asker.evaluate_page(&tab, include_str!("departure.js")).await {
            asker.bridge.lock().pressed = Some(Pressed { tab, at, answer });
        }
    });
}

impl AppCoordinator {
    /// What the page in `tab` said at the last press, if that was just now.
    pub(crate) fn last_press(&self, tab: &TabId) -> Option<Value> {
        let bridge = self.bridge.lock();
        let pressed = bridge.pressed.as_ref()?;
        (pressed.tab == *tab && pressed.at.elapsed() < FRESH).then(|| pressed.answer.clone())
    }
}

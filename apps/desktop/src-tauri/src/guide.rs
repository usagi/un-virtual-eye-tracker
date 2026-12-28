//! Web IPC boundary. Calibration and trial state live in unvet-application.
use super::{RuntimeState, State};
#[cfg(windows)]
pub(super) use unvet_application::guide::{Feedback, StartFeedback, PREPARE};

#[tauri::command]
pub(super) fn guide_action(action: unvet_application::guide::Action, state: State<RuntimeState>) {
 unvet_application::guide::guide_action(action, state.inner());
}

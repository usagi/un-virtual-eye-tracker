use super::*;
use std::sync::LazyLock;
use unuit_ui::i18n::Catalog;

macro_rules! messages {
 ($($key:ident, $ja:literal, $en:literal;)+) => {
  #[derive(Debug, Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
  pub(crate) enum Message { $($key,)+ }
  static TEXT: LazyLock<Catalog<Message>> = LazyLock::new(|| {
   let mut catalog = Catalog::new("ja-JP", [$((Message::$key, concat!("desk.", stringify!($key)), $ja)),+])
    .expect("unique desk messages");
   catalog.merge("en-US", [$((concat!("desk.", stringify!($key)), $en)),+])
    .expect("valid translations and named arguments");
   catalog
  });
 };
}
include!("messages.rs");

fn tag(english: bool) -> &'static str {
 if english { "en-US" } else { "ja-JP" }
}

impl Message {
 pub(super) fn text(self, english: bool) -> &'static str {
  TEXT.text(tag(english), self).expect("registered message")
 }
 fn format(self, english: bool, args: &[(&str, &str)]) -> String {
  TEXT.format(tag(english), self, args).expect("registered message arguments")
 }
}

pub(super) fn use_english(preference: &str, system: &str) -> bool {
 TEXT.resolve(preference, system, |_| true) == Some("en-US")
}
pub(super) fn system_english() -> bool {
 use_english("", &sys_locale::get_locale().unwrap_or_default())
}

pub(super) fn tracking(live: bool) -> Message {
 if live { M::TrackingLive } else { M::TrackingIdle }
}

#[derive(Debug, PartialEq)]
pub(super) enum Detail {
 Label(Message),
 Review(f32, f32),
 Applied(f32, f32),
 Diagnostic(String),
}
impl From<Message> for Detail {
 fn from(value: Message) -> Self {
  Self::Label(value)
 }
}
impl Detail {
 fn render(&self, english: bool) -> String {
  match self {
   Self::Label(key) => key.text(english).into(),
   Self::Diagnostic(raw) => raw.clone(),
   Self::Review(y, p) => M::ReviewAngles.format(english, &[("yaw", &format!("{y:.1}")), ("pitch", &format!("{p:.1}"))]),
   Self::Applied(y, p) => M::AppliedAngles.format(english, &[("yaw", &format!("{y:+.1}")), ("pitch", &format!("{p:+.1}"))]),
  }
 }
}

impl Desk {
 pub fn english(&self) -> bool {
  self.style.language == "en-US" || self.style.language.is_empty() && self.english_os
 }
 pub(super) fn msg(&self, key: Message) -> &'static str {
  key.text(self.english())
 }
 pub fn input_text(&self) -> String {
  let (source, live) = self.panel.input;
  format!("{source}   /   {}", self.msg(tracking(live)))
 }
 pub fn detail_text(&self) -> String {
  self.error.as_ref().unwrap_or(&self.panel.detail).render(self.english())
 }
 #[cfg(windows)]
 pub(super) fn game_action(&self, value: &str) -> String {
  let Some((game, action)) = value.split_once(" / ") else {
   return value.into();
  };
  let label = match action {
   "radio" => self.msg(M::Radio).to_owned(),
   "headreset" => self.msg(M::HeadReset).to_owned(),
   _ => match action.strip_prefix("cam") {
    Some(index) if index.len() == 1 && index.as_bytes()[0].is_ascii_digit() => M::CameraView.format(self.english(), &[("index", index)]),
    _ => return value.into(),
   },
  };
  format!("{game} / {label}")
 }
}

// Single native host. The worker creates each popup from the language selected for the action.
#[cfg(windows)]
pub(crate) mod overlay_language {
 use super::*;
 use std::sync::atomic::{AtomicBool, Ordering};
 static ENGLISH: AtomicBool = AtomicBool::new(false);
 pub(crate) fn select(en: bool) {
  ENGLISH.store(en, Ordering::Relaxed);
 }
 pub(crate) fn locale() -> String {
  tag(ENGLISH.load(Ordering::Relaxed)).into()
 }
 pub(crate) fn labels(locale: &str) -> [String; 10] {
  [
   M::OverlayPrepare,
   M::OverlayMeasuring,
   M::OverlayReview,
   M::OverlayApplied,
   M::OverlayTimeout,
   M::OverlayWait,
   M::OverlayHead,
   M::OverlaySendOn,
   M::OverlaySendOff,
   M::OverlayRestored,
  ]
  .map(|m| m.text(locale == "en-US").to_owned())
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn catalog_and_runtime_values() {
  assert_eq!(TEXT.missing_keys("en-US").count(), 0);
  assert_eq!(M::Holding.text(true), "Holding");
  assert_eq!(
   Detail::Applied(12.34, -0.52).render(true),
   "Center active · yaw +12.3°　pitch -0.5°"
  );
  assert_eq!(Detail::Review(1.23, -4.56).render(false), "未適用の候補　左右 1.2°　上下 -4.6°");
  let raw = "正面適用済み　左右 %{yaw} 追跡中 UDP 39539";
  assert_eq!(Detail::Diagnostic(raw.into()).render(true), raw);
 }
 #[test]
 fn language_selection() {
  assert!(use_english("", "en_GB.UTF-8"));
  assert!(use_english("en-US", "ja-JP"));
  assert!(!use_english("ja-JP", "en-US"));
  assert!(!use_english("", "fr-FR"));
 }
}

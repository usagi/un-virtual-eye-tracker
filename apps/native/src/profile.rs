use super::*;

use toml_edit::{DocumentMut, Item, TableLike};
use un_artdesign_theme::{Preference, Richness, Scheme, Theme};
use unvet_config::MappingProfile;
#[derive(Clone, Copy, PartialEq)]
pub struct Style {
 pub theme: Preference,
 pub richness: Richness,
 pub language: &'static str,
}
impl Style {
 pub fn read(c: &AppConfig) -> Self {
  let theme = match c.runtime.theme_mode.as_deref() {
   Some("dark") => Preference::Explicit(Theme::AnnularEclipse),
   Some("light") => Preference::Explicit(Theme::MidnightSun),
   k => Preference::from_daily_key(k).unwrap_or(Preference::Explicit(Theme::LunarEclipse)),
  };
  let richness = c
   .runtime
   .ui_richness
   .as_deref()
   .and_then(Richness::from_key)
   .unwrap_or(Richness::UnRich);
  let language = match c.runtime.locale.as_str() {
   "ja-JP" => "ja-JP",
   "en-US" => "en-US",
   _ => "",
  };
  Self { theme, richness, language }
 }
}
pub struct File {
 pub path: PathBuf,
 pub raw: String,
 pub fresh: bool,
}
fn section<'a>(t: &'a mut dyn TableLike, k: &str) -> Result<&'a mut dyn TableLike, Box<dyn Error>> {
 if !t.contains_key(k) {
  t.insert(k, Item::Table(toml_edit::Table::new()));
 }
 t.get_mut(k)
  .and_then(Item::as_table_like_mut)
  .ok_or_else(|| "expected table".into())
}
fn merge(t: &mut dyn TableLike, src: &dyn TableLike) -> Result<(), Box<dyn Error>> {
 for (k, v) in src.iter() {
  if let Some(n) = v.as_table_like() {
   merge(section(t, k)?, n)?;
  } else if let Some(old) = t.get_mut(k).and_then(Item::as_value_mut) {
   let decor = old.decor().clone();
   *old = v.as_value().ok_or("invalid value")?.clone();
   *old.decor_mut() = decor;
  } else {
   t.insert(k, v.clone());
  }
 }
 Ok(())
}
impl File {
 pub fn save(
  &mut self,
  b: Blend,
  style: Style,
  source: InputSource,
  setup: &setup::Workspace,
  #[cfg(windows)] keys: &bindings::Editor,
 ) -> Result<(), Box<dyn Error>> {
  let cfg = AppConfig::from_toml(&self.raw)?;
  let mut doc = self.raw.parse::<DocumentMut>()?;
  if cfg.input.source != source {
   let mut new_source = toml_edit::ser::to_document(&unvet_config::InputConfig {
    source,
    ..Default::default()
   })?["source"]
    .clone();
   let input = section(doc.as_table_mut(), "input")?;
   if let (Some(old), Some(next)) = (input.get("source").and_then(Item::as_value), new_source.as_value_mut()) {
    *next.decor_mut() = old.decor().clone();
   }
   input.insert("source", new_source);
  }
  if cfg.effective_mapping().blend() != b {
   let target = match cfg.mapping_profiles.active {
    MappingProfile::Global => section(doc.as_table_mut(), "mapping")?,
    p => section(
     section(doc.as_table_mut(), "mapping_profiles")?,
     if p == MappingProfile::Ets2 { "ets2" } else { "ats" },
    )?,
   };
   let blend = section(target, "independent_blend")?;
   let old = cfg.effective_mapping().blend();
   if old.driving != b.driving {
    if let Some(d) = b.driving {
     for (name, value) in [
      ("down_deg", d.down_deg),
      ("right_start_deg", d.right_start_deg),
      ("right_sensitivity", d.right_sensitivity),
      ("up_sensitivity", d.up_sensitivity),
      ("down_sensitivity", d.down_sensitivity),
     ] {
      if value.is_none() {
       section(blend, "driving")?.remove(name);
      }
     }
    }
   }
   let mut updated = toml_edit::ser::to_document(&b)?;
   if old.driving == b.driving {
    updated.as_table_mut().remove("driving");
   }
   merge(blend, updated.as_table())?;
  }
  setup.patch(&mut doc)?;
  let old = Style::read(&cfg);
  if old.theme != style.theme {
   doc["runtime"]["theme_mode"] = toml_edit::value(match style.theme.key() {
    "annular-eclipse" => "dark",
    "midnight-sun" => "light",
    k => k,
   });
  }
  if old.richness != style.richness {
   doc["runtime"]["ui_richness"] = toml_edit::value(style.richness.key());
  }
  if old.language != style.language {
   doc["runtime"]["locale"] = toml_edit::value(style.language);
  }
  #[cfg(windows)]
  keys.current.write(&keys.saved, &mut doc);
  let text = app::startup::preserve_newlines(&self.raw, doc.to_string());
  let check = AppConfig::from_toml(&text)?;
  if !setup.matches(&check) || check.input.source != source || check.effective_mapping().blend() != b || Style::read(&check) != style {
   return Err("readback mismatch".into());
  }
  #[cfg(windows)]
  if keys.current != keys.saved && bindings::Map::read(&check, &text) != keys.current {
   return Err("shortcut readback mismatch".into());
  }
  app::startup::write(&self.path, (!self.fresh).then_some(self.raw.as_str()), &text)?;
  self.fresh = false;
  self.raw = text;
  Ok(())
 }
}
impl Desk {
 pub fn scheme(&mut self, theme: Option<winit::window::Theme>) {
  if let Some(t) = theme {
   self.os = Some(if t == winit::window::Theme::Light {
    Scheme::Light
   } else {
    Scheme::Dark
   });
  }
 }
 pub fn dirty(&self) -> bool {
  #[cfg(windows)]
  if self.keys.current != self.keys.saved {
   return true;
  }
  self.setup.dirty() || self.next_source != self.original_source || self.original != self.panel.blend || self.style != self.saved
 }
 pub fn save(&mut self) {
  if self.panel.stage.is_some() || !self.dirty() {
   return;
  }
  if let Some((tab, _)) = self.setup.issue() {
   let from_cockpit = self.setup.page.is_none();
   self.setup_action(setup::Action::Open(tab));
   if from_cockpit {
    self.setup.entry = Some(Key::Save);
   }
   return;
  }
  let Some(f) = &mut self.file else { return };
  match f.save(
   self.panel.blend,
   self.style,
   self.next_source,
   &self.setup,
   #[cfg(windows)]
   &self.keys,
  ) {
   Ok(()) => {
    self.setup.saved();
    self.original_source = self.next_source;
    self.original = self.panel.blend;
    self.saved = self.style;
    #[cfg(windows)]
    {
     self.keys.saved = self.keys.current.clone();
    }
    self.error = None;
   },
   Err(e) => {
    eprintln!("profile save failed: {e}");
    self.error = Some(M::SaveFailed.into())
   },
  }
 }
}

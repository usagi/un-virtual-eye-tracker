//! Shared, installation-local UI selection. Never infer this choice from a profile.
use std::{
 fs,
 io::{self, Write},
 path::{Path, PathBuf},
};
use unvet_config::{AppConfig, CURRENT_CONFIG_VERSION};
pub use unvet_core::installation::check_installation;

pub fn profile(exe: &Path) -> PathBuf {
 let dir = exe.parent().expect("absolute executable");
 let local = dir.join("config/unvet.toml");
 // Preserve the source-tree layout only for binaries built under this workspace.
 if !local.exists() && matches!(dir.file_name().and_then(|n| n.to_str()), Some("debug" | "release")) {
  if let Some(target) = dir.parent().filter(|p| p.ends_with("target")) {
   if let Some(root) = target.parent().filter(|r| r.join("apps/desktop/src-tauri/Cargo.toml").is_file()) {
    let workspace = root.join("config/unvet.toml");
    if workspace.is_file() {
     return workspace;
    }
   }
  }
 }
 local
}
pub fn native_exe(exe: &Path) -> PathBuf {
 exe.with_file_name(format!("unvet-native{}", std::env::consts::EXE_SUFFIX))
}
fn marker(path: &Path) -> PathBuf {
 path.with_file_name("unvet-ui.txt")
}
pub fn selected(path: &Path) -> io::Result<bool> {
 match fs::read(marker(path)) {
  Ok(b) if b == b"native\n" => Ok(true),
  Ok(_) => Err(io::Error::new(io::ErrorKind::InvalidData, "unknown UI preference")),
  Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
  Err(e) => Err(e),
 }
}
pub fn choose(path: &Path, native: bool) -> io::Result<()> {
 if selected(path)? == native {
  return Ok(());
 }
 let file = marker(path);
 if native {
  write(&file, None, "native\n")
 } else {
  fs::remove_file(file)
 }
}
pub fn read(path: &Path) -> io::Result<(AppConfig, Option<String>)> {
 match fs::read_to_string(path) {
  Ok(raw) => {
   let cfg = AppConfig::from_toml(&raw).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid TOML or mapping"))?;
   if cfg.config_version > CURRENT_CONFIG_VERSION {
    return Err(io::Error::new(io::ErrorKind::InvalidData, "newer profile version"));
   }
   Ok((cfg, Some(raw)))
  },
  Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => Ok((AppConfig::default(), None)),
  Err(e) => Err(e),
 }
}
/// toml_edit renders LF even when an existing Windows profile uses CRLF.
pub fn preserve_newlines(original: &str, text: String) -> String {
 if original.contains("\r\n") && original.lines().count() == original.split_terminator("\r\n").count() {
  text.replace("\r\n", "\n").replace('\n', "\r\n")
 } else {
  text
 }
}
/// Publish a complete file. A first save must never replace another writer's file.
pub fn write(path: &Path, previous: Option<&str>, text: &str) -> io::Result<()> {
 if let Some(parent) = path.parent() {
  fs::create_dir_all(parent)?
 }
 let tmp = path.with_extension(format!("{}.new", std::process::id()));
 let mut out = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
 let result = (|| {
  out.write_all(text.as_bytes())?;
  out.sync_all()?;
  drop(out);
  if let Some(prev) = previous {
   let meta = fs::symlink_metadata(path)?;
   if !meta.is_file() || meta.permissions().readonly() {
    return Err(io::ErrorKind::PermissionDenied.into());
   }
   fs::set_permissions(&tmp, meta.permissions())?;
   if fs::read_to_string(path)? != prev {
    return Err(io::Error::other("profile changed"));
   }
   fs::rename(&tmp, path)
  } else {
   fs::hard_link(&tmp, path)
  }
 })();
 if result.is_err() || previous.is_none() {
  let _ = fs::remove_file(&tmp);
 }
 result
}
pub(crate) fn migrate(path: &Path, current: bool, invert: bool) -> Result<(), Box<dyn std::error::Error>> {
 let (cfg, raw) = read(path)?;
 if cfg.config_version >= CURRENT_CONFIG_VERSION || cfg.mapping.invert_output_pitch != current {
  return Err("profile changed; reopen".into());
 }
 let raw = raw.ok_or("missing profile")?;
 let mut doc = raw.parse::<toml_edit::DocumentMut>()?;
 fn assign(item: &mut toml_edit::Item, mut next: toml_edit::Value) {
  if let Some(prev) = item.as_value() {
   *next.decor_mut() = prev.decor().clone()
  }
  *item = toml_edit::Item::Value(next);
 }
 assign(&mut doc["config_version"], i64::from(CURRENT_CONFIG_VERSION).into());
 if invert {
  assign(&mut doc["mapping"]["invert_output_pitch"], (!current).into());
 }
 let text = preserve_newlines(&raw, doc.to_string());
 let check = AppConfig::from_toml(&text)?;
 if check.config_version != CURRENT_CONFIG_VERSION || check.mapping.invert_output_pitch != (current ^ invert) {
  return Err("migration readback mismatch".into());
 }
 write(path, Some(&raw), &text)?;
 Ok(())
}

/// Only apply fields changed by Web. Omitted defaults, future keys and comments
/// belong to the user; verify the effective settings before replacing the file.
pub(crate) fn save(path: &Path, raw: Option<&str>, config: &AppConfig) -> Result<(), Box<dyn std::error::Error>> {
 use toml_edit::{ser::to_document, Item, TableLike};
 fn patch(dest: &mut dyn TableLike, old: &dyn TableLike, new: &dyn TableLike) -> Result<(), &'static str> {
  for (key, _) in old.iter() {
   if !new.contains_key(key) {
    dest.remove(key);
   }
  }
  for (key, value) in new.iter() {
   let prior = old.get(key);
   if prior.is_some_and(|p| p.to_string() == value.to_string()) {
    continue;
   }
   if let (Some(before), Some(after)) = (prior.and_then(Item::as_table_like), value.as_table_like()) {
    if !dest.contains_key(key) {
     dest.insert(key, Item::Table(Default::default()));
    }
    patch(
     dest.get_mut(key).and_then(Item::as_table_like_mut).ok_or("expected section")?,
     before,
     after,
    )?;
   } else {
    let mut next = value.clone();
    if let (Some(prev), Some(v)) = (dest.get(key).and_then(Item::as_value), next.as_value_mut()) {
     *v.decor_mut() = prev.decor().clone();
    }
    if let Some(existing) = dest.get_mut(key) {
     *existing = next;
    } else {
     dest.insert(key, next);
    }
   }
  }
  Ok(())
 }
 if config.config_version != CURRENT_CONFIG_VERSION {
  return Err("resolve profile migration before saving".into());
 }
 let new = to_document(config)?;
 let text = if let Some(raw) = raw {
  let old = AppConfig::from_toml(raw)?;
  if old == *config {
   return Ok(());
  }
  let mut doc = raw.parse::<toml_edit::DocumentMut>()?;
  patch(doc.as_table_mut(), to_document(&old)?.as_table(), new.as_table())?;
  preserve_newlines(raw, doc.to_string())
 } else {
  new.to_string()
 };
 if AppConfig::from_toml(&text)? != *config {
  return Err("settings readback mismatch".into());
 }
 write(path, raw, &text)?;
 Ok(())
}

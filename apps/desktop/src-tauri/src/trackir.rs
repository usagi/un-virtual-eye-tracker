//! Shared by the two Windows hosts, only after the exclusive session is acquired.
use std::{
 io,
 path::Path,
 process::{Child, Command, Stdio},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

pub(crate) struct TrackIrDummyProcess(pub(crate) Child);
impl Drop for TrackIrDummyProcess {
 fn drop(&mut self) {
  if let Err(e) = self.0.kill() {
   log::warn!("TrackIR child stop: {e}");
  }
  if let Err(e) = self.0.wait() {
   log::warn!("TrackIR child wait: {e}");
  }
 }
}

const KEYS: [&str; 3] = [
 r"Software\NaturalPoint\NATURALPOINT\NPClient Location",
 r"Software\NaturalPoint\NATURALPOINT\NPClient64 Location",
 r"Software\Freetrack\FreeTrackClient",
];

fn optional<T>(result: io::Result<T>) -> io::Result<Option<T>> {
 match result {
  Ok(value) => Ok(Some(value)),
  Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
  Err(e) => Err(e),
 }
}
/// Inspect all legacy aliases before changing anything. No case-only duplicate keys.
fn plan(dir: &Path, mut lookup: impl FnMut(&str, &str) -> io::Result<Option<String>>) -> io::Result<Vec<(String, &'static str)>> {
 let mut missing = vec![];
 for key in KEYS {
  for (path, name) in [(key.to_owned(), ""), (key.to_owned(), "Path"), (format!(r"{key}\Path"), "")] {
   match lookup(&path, name)?.filter(|s| !s.is_empty()) {
    Some(value) if !Path::new(&value).eq(dir) && !value.trim_end_matches('\\').eq_ignore_ascii_case(&dir.to_string_lossy()) => {
     return Err(io::Error::new(
      io::ErrorKind::AlreadyExists,
      "another compatibility directory is registered",
     ));
    },
    Some(_) => {},
    None => missing.push((path, name)),
   }
  }
 }
 Ok(missing)
}
pub(crate) fn start() -> io::Result<TrackIrDummyProcess> {
 use std::os::windows::process::CommandExt;
 let exe = std::env::current_exe()?;
 let dir = exe.parent().ok_or_else(|| io::Error::other("missing exe directory"))?;
 for file in ["NPClient.dll", "NPClient64.dll", "TrackIR.exe"] {
  if !dir.join(file).is_file() {
   return Err(io::Error::new(io::ErrorKind::NotFound, file));
  }
 }
 if unvet_application::trackir_active().map_err(io::Error::other)? {
  return Err(io::Error::new(io::ErrorKind::AlreadyExists, "TrackIR is already running"));
 }
 let root = RegKey::predef(HKEY_CURRENT_USER);
 let missing = plan(dir, |path, name| {
  let Some(key) = optional(root.open_subkey(path))? else {
   return Ok(None);
  };
  optional(key.get_value(name))
 })?;
 let value = format!("{}\\", dir.display());
 for (path, name) in missing {
  let (key, _) = root.create_subkey(path)?;
  if optional(key.get_value::<String, _>(name))?.is_some_and(|s| !s.is_empty()) {
   return Err(io::Error::other("registration changed during startup"));
  }
  key.set_value(name, &value)?;
 }
 let child = Command::new(dir.join("TrackIR.exe"))
  .current_dir(dir)
  .creation_flags(0x08000000)
  .stdin(Stdio::null())
  .stdout(Stdio::null())
  .stderr(Stdio::null())
  .spawn()?;
 Ok(TrackIrDummyProcess(child))
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn owned_child_releases_image() {
  use std::os::windows::process::CommandExt;
  if std::env::var_os("UNVET_TEST_CHILD_WAIT").is_some() {
   std::thread::sleep(std::time::Duration::from_secs(10));
   return;
  }
  let image = std::env::current_exe()
   .unwrap()
   .with_file_name(format!("unvet-lock-{}.exe", std::process::id()));
  let mut dest = std::fs::File::create_new(&image).unwrap();
  io::copy(&mut std::fs::File::open(std::env::current_exe().unwrap()).unwrap(), &mut dest).unwrap();
  drop(dest);
  let child = TrackIrDummyProcess(
   Command::new(&image)
    .args(["--exact", "trackir::tests::owned_child_releases_image"])
    .env("UNVET_TEST_CHILD_WAIT", "1")
    .stdout(Stdio::null())
    .creation_flags(0x08000000)
    .spawn()
    .unwrap(),
  );
  let writable = || std::fs::OpenOptions::new().write(true).open(&image);
  let blocked = writable().is_err();
  drop(child);
  drop(writable().unwrap());
  std::fs::remove_file(image).unwrap();
  assert!(blocked);
 }
 #[test]
 fn registration_preflight() {
  let dir = Path::new(r"C:\UNVET");
  assert_eq!(plan(dir, |_, _| Ok(None)).unwrap().len(), 9);
  assert!(plan(dir, |_, _| Ok(Some("c:\\unvet\\".into()))).unwrap().is_empty());
  assert!(plan(dir, |k, _| Ok(k.contains("FreeTrack").then(|| r"C:\other".to_string()))).is_err());
  assert!(plan(dir, |_, _| Err(io::ErrorKind::PermissionDenied.into())).is_err());
 }
}

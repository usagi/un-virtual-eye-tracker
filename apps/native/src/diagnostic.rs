//! Opt in per isolated process. Only semantic actions, not general keyboard input.
use std::{io::Write, time::Instant};
struct Trace(Instant);
impl log::Log for Trace {
 fn enabled(&self, m: &log::Metadata<'_>) -> bool {
  m.target() == "unvet.input" && m.level() <= log::Level::Info
 }
 fn log(&self, r: &log::Record<'_>) {
  if self.enabled(r.metadata()) {
   let _ = writeln!(std::io::stderr().lock(), "{}ms {}", self.0.elapsed().as_millis(), r.args());
  }
 }
 fn flush(&self) {}
}
#[cfg(test)]
pub fn test_trace() {
 static INIT: std::sync::Once = std::sync::Once::new();
 INIT.call_once(|| init().unwrap());
}
pub fn init() -> Result<(), Box<dyn std::error::Error>> {
 if std::env::var_os("UNVET_INPUT_TRACE").as_deref() == Some(std::ffi::OsStr::new("1")) {
  static LOGGER: std::sync::OnceLock<Trace> = std::sync::OnceLock::new();
  log::set_logger(LOGGER.get_or_init(|| Trace(Instant::now()))).map_err(|_| "trace logger already installed")?;
  log::set_max_level(log::LevelFilter::Info);
  log::info!(target:"unvet.input","trace start");
 }
 Ok(())
}

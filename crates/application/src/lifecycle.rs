use super::*;
use std::{io, sync::mpsc};

/// An exclusive desktop session. Acquire before creating any compatibility
/// process, receiver, output or shortcut. Never clone the lease into a view.
pub struct Session {
 #[cfg(windows)]
 _guard: std::os::windows::io::OwnedHandle,
 #[cfg(target_os = "linux")]
 _guard: std::os::unix::net::UnixListener,
 #[cfg(not(any(windows, target_os = "linux")))]
 _guard: std::fs::File,
}

impl Session {
 pub fn acquire() -> io::Result<Self> {
  let busy = || io::Error::new(io::ErrorKind::AlreadyExists, "UNVET desktop runtime is already in use");
  #[cfg(windows)]
  {
   use std::os::windows::io::FromRawHandle;
   use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
    System::Threading::CreateMutexW,
   };
   let name: Vec<_> = "Local\\USAGI.NETWORK.UNVET.Desktop.1\0".encode_utf16().collect();
   // Object existence, not thread-affine mutex ownership, is the lease.
   let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
   if handle.is_null() {
    return Err(io::Error::last_os_error());
   }
   let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
   let guard = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) };
   if exists {
    return Err(busy());
   }
   Ok(Self { _guard: guard })
  }
  #[cfg(target_os = "linux")]
  {
   use std::os::{
    linux::net::SocketAddrExt,
    unix::net::{SocketAddr, UnixListener},
   };
   let name = format!("unvet.desktop.{}", unsafe { libc::geteuid() });
   let guard = UnixListener::bind_addr(&SocketAddr::from_abstract_name(name.as_bytes())?).map_err(|e| {
    if e.kind() == io::ErrorKind::AddrInUse {
     busy()
    } else {
     e
    }
   })?;
   Ok(Self { _guard: guard })
  }
  #[cfg(not(any(windows, target_os = "linux")))]
  {
   let file = std::fs::OpenOptions::new()
    .create(true)
    .truncate(false)
    .write(true)
    .open(std::env::temp_dir().join("unvet.desktop.lock"))?;
   match file.try_lock() {
    Ok(()) => Ok(Self { _guard: file }),
    Err(std::fs::TryLockError::WouldBlock) => Err(busy()),
    Err(std::fs::TryLockError::Error(e)) => Err(e),
   }
  }
 }

 pub fn start(self, state: &RuntimeState, config: AppConfig, feedback: Option<guide::StartFeedback>) -> io::Result<Runtime> {
  let layer = OutputBackendLayer::new(&config.output);
  self.start_worker(state, config, feedback, layer, false)
 }

 /// Direct UNM test. Forbid discovery, external endpoints and forwarding.
 pub fn start_unmf_loopback(self, state: &RuntimeState, config: AppConfig, layer: OutputBackendLayer) -> io::Result<Runtime> {
  if config.input.source != InputSource::UnmfZ
   || config.vmc_osc_passthrough.enabled
   || !config
    .input
    .unmf_z_connect.as_deref()
    .and_then(|v| v.trim().parse::<std::net::SocketAddr>().ok())
    .is_some_and(|a| a.ip().is_loopback() && a.port() != 0)
  {
   return Err(io::Error::new(
    io::ErrorKind::InvalidInput,
    "expected explicit loopback UNMF/Z without forwarding",
   ));
  }
  self.start_worker(state, config, None, layer, true)
 }

 /// Exercise the real VMC pipeline without binding external interfaces.
 pub fn start_loopback(self, state: &RuntimeState, config: AppConfig, layer: OutputBackendLayer) -> io::Result<Runtime> {
  if config.input.source != InputSource::VmcOsc || config.vmc_osc_passthrough.enabled {
   return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected VMC without forwarding"));
  }
  self.start_worker(state, config, None, layer, true)
 }

 fn start_worker(
  self,
  state: &RuntimeState,
  config: AppConfig,
  feedback: Option<guide::StartFeedback>,
  layer: OutputBackendLayer,
  loopback: bool,
 ) -> io::Result<Runtime> {
  if layer.active_backend_kind() != config.output.backend || layer.send_filter() != &config.output.send_filter {
   return Err(io::Error::new(
    io::ErrorKind::InvalidInput,
    "output layer does not match the configured backend or filter",
   ));
  }
  let shared = state.shared.clone();
  let (tx, rx) = mpsc::channel();
  let worker = thread::Builder::new()
   .name("unvet-runtime".into())
   .spawn(move || run_runtime(shared, config, feedback, layer, loopback, rx))?;
  Ok(Runtime {
   worker: Some(worker),
   stop: tx,
   _session: self,
  })
 }
}

#[must_use = "keep the runtime alive until the host exits"]
pub struct Runtime {
 worker: Option<thread::JoinHandle<AppResult<()>>>,
 stop: mpsc::Sender<()>,
 _session: Session,
}

impl Runtime {
 pub fn is_running(&self) -> bool {
  self.worker.as_ref().is_some_and(|w| !w.is_finished())
 }

 /// Idempotent. Retain the lease while the host releases its own resources.
 pub fn stop(&mut self) -> io::Result<()> {
  let Some(worker) = self.worker.take() else { return Ok(()) };
  let _ = self.stop.send(());
  worker
   .join()
   .map_err(|_| io::Error::other("UNVET runtime panicked"))?
   .map_err(|e| io::Error::other(e.to_string()))
 }
}

impl Drop for Runtime {
 fn drop(&mut self) {
  if let Err(e) = self.stop() {
   log::error!("UNVET runtime shutdown: {e}");
  }
 }
}

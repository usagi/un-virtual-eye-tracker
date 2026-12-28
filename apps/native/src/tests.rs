use super::*;
use rosc::{OscMessage, OscPacket, OscType};
use std::{
 net::UdpSocket,
 process::Command,
 sync::{Arc, Mutex},
 thread,
};
use crate::desktop::{Raster, Screen};
use unvet_core::{AppResult, model::OutputFrame, ports::OutputBackend};
use unvet_output::OutputBackendLayer;
use unvet_output_ets2::Ets2Backend;
use windows_sys::Win32::{Foundation::CloseHandle, System::Memory::*};

type Trace = Arc<Mutex<Vec<(u32, f32, bool)>>>;
struct Tap(Ets2Backend, Trace, Arc<std::sync::atomic::AtomicBool>);
impl OutputBackend for Tap {
 fn backend_name(&self) -> &'static str {
  "private FreeTrack"
 }
 fn set_enabled(&mut self, on: bool) {
  self.0.set_enabled(on);
  self.2.store(on, std::sync::atomic::Ordering::Release);
 }
 fn is_enabled(&self) -> bool {
  self.0.is_enabled()
 }
 fn apply(&mut self, frame: OutputFrame) -> AppResult<()> {
  self.0.apply(frame)?;
  // Read back on the only writer thread, after write_pose has released its mutex.
  let name: Vec<_> = format!("UNVET.probe.{}.FT_SharedMem\0", std::process::id())
   .encode_utf16()
   .collect();
  unsafe {
   let h = OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr());
   assert!(!h.is_null());
   let v = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 16);
   CloseHandle(h);
   assert!(!v.Value.is_null());
   let ptr = v.Value.cast::<u32>();
   let pair = (*ptr, f32::from_bits(*ptr.add(3)), self.is_enabled());
   UnmapViewOfFile(v);
   self.1.lock().unwrap().push(pair);
  }
  Ok(())
 }
}

fn wait(mut pred: impl FnMut() -> bool) {
 let start = Instant::now();
 while !pred() {
  assert!(start.elapsed() < Duration::from_secs(2), "condition timed out");
  thread::sleep(Duration::from_millis(3))
 }
}
fn head(angle: f32) -> Vec<u8> {
 use OscType::Float as F;
 let (s, c) = (angle.to_radians() / 2.).sin_cos();
 rosc::encoder::encode(&OscPacket::Message(OscMessage {
  addr: "/VMC/Ext/Bone/Pos".into(),
  args: vec![OscType::String("Head".into()), F(0.), F(0.), F(0.), F(0.), F(s), F(0.), F(c)],
 }))
 .unwrap()
}
// A real publisher does not wait for a FreeTrack acknowledgement. Keep the
// producer independent of the output thread, including during game discovery.
fn continuous_drive() {
 let addr = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
 let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
 let mut cfg = AppConfig::default();
 cfg.input.vmc_osc_port = addr.port();
 cfg.output.enabled = false;
 cfg.runtime.persist_session_settings = false;
 cfg.vmc_osc_passthrough.enabled = false;
 let m = cfg.effective_mapping_mut();
 let mut blend = m.blend();
 blend.driving = Some(Driving {
  enabled: true,
  ..Default::default()
 });
 m.independent_blend = Some(blend);
 m.output_easing_enabled = false;
 let trace = Trace::default();
 let layer = OutputBackendLayer::with_backends(
  cfg.output.backend,
  cfg.output.send_filter.clone(),
  vec![(
   cfg.output.backend,
   Box::new(Tap(Ets2Backend::isolated(), trace.clone(), Default::default())),
  )],
 )
 .unwrap();
 let path = std::env::temp_dir().join(format!("unvet-stream-{}.toml", std::process::id()));
 let state = RuntimeState::new(&cfg, path.clone(), false).with_live_tuning();
 let worker = Session::acquire().unwrap().start_loopback(&state, cfg, layer).unwrap();
 let packet = head(40.);
 let send = || {
  sender.send_to(&packet, addr).unwrap();
 };
 wait(|| {
  send();
  app::get_runtime_snapshot(&state).look_yaw_norm.abs() > 0.01
 });
 app::set_output_enabled(true, &state);
 let stream = |ms| {
  let start = Instant::now();
  let mut n = 0;
  let mut last = start;
  let mut gap = Duration::ZERO;
  while start.elapsed() < Duration::from_millis(ms) {
   gap = gap.max(last.elapsed());
   last = Instant::now();
   send();
   n += 1;
   thread::sleep(Duration::from_millis(16));
  }
  println!("drive sent={n} max_gap={gap:?} elapsed={:?}", start.elapsed());
 };
 stream(2000);
 let count = || trace.lock().unwrap().len();
 let first = count();
 thread::sleep(Duration::from_millis(100));
 stream(500);
 let active = trace.lock().unwrap().clone();
 let zeros = active.iter().filter(|(_, yaw, _)| yaw.abs() < 0.001).count();
 println!("drive first={first} total={} zeros={zeros}", active.len());
 assert!(first > 0 && active.len() > first);
 assert_eq!(zeros, 0);
 assert!(active.iter().all(|(_, _, enabled)| *enabled));
 assert!(active.windows(2).all(|w| w[0].0.wrapping_add(1) == w[1].0));
 let lost = Instant::now();
 wait(|| trace.lock().unwrap().last().is_some_and(|(_, yaw, on)| *on && *yaw == 0.));
 println!("drive idle after {:?}", lost.elapsed());
 let recover = Instant::now();
 wait(|| {
  send();
  trace.lock().unwrap().last().is_some_and(|(_, yaw, on)| *on && yaw.abs() > 0.001)
 });
 println!("drive recovered after {:?}", recover.elapsed());
 drop(worker);
 let frames = trace.lock().unwrap();
 assert!(frames.last().is_some_and(|(_, yaw, on)| !*on && *yaw == 0.));
 assert!(!path.exists());
}
fn render(d: &Desk) {
 let mut r = Raster::new(SIZE.0, SIZE.1, 1.).unwrap();
 r.begin();
 Screen::default().draw_on(d, area(0., 0., SIZE.0 as f32, SIZE.1 as f32), &mut r);
 assert_eq!((r.missing, r.overflows), (0, 0));
 if let Some(path) = std::env::var_os("UNVET_PROBE_PNG") {
  let mut e = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path).unwrap()), SIZE.0, SIZE.1);
  e.set_color(png::ColorType::Rgba);
  e.write_header().unwrap().write_image_data(r.rgba()).unwrap();
 }
}
#[test]
fn lifecycle() {
 if std::env::var_os("UNVET_CHECK_BUSY").is_some() {
  assert!(matches!(Session::acquire(),Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists));
  println!("child refused");
  return;
 }
 let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
 let addr = UdpSocket::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
 let path = std::env::temp_dir().join(format!("unvet-test-{}.toml", std::process::id()));
 assert!(!path.exists());
 continuous_drive();
 // Failed bind, then shutdown while startup is still in flight.
 for busy in [true, false] {
  let sock = busy.then(|| UdpSocket::bind(addr).unwrap());
  let mut cfg = AppConfig::default();
  cfg.input.vmc_osc_port = addr.port();
  cfg.output.enabled = false;
  cfg.runtime.persist_session_settings = false;
  cfg.vmc_osc_passthrough.enabled = false;
  let state = RuntimeState::new(&cfg, path.clone(), false);
  let trace = Trace::default();
  let enabled = Arc::new(std::sync::atomic::AtomicBool::new(false));
  let layer = OutputBackendLayer::with_backends(
   cfg.output.backend,
   cfg.output.send_filter.clone(),
   vec![(
    cfg.output.backend,
    Box::new(Tap(Ets2Backend::isolated(), trace.clone(), enabled.clone())),
   )],
  )
  .unwrap();
  let worker = Session::acquire().unwrap().start_loopback(&state, cfg, layer).unwrap();
  if busy {
   wait(|| {
    app::get_runtime_snapshot(&state)
     .last_error
     .is_some_and(|err| err.contains("input connect failed"))
   });
  }
  drop(worker);
  drop(sock);
  assert!(UdpSocket::bind(addr).is_ok());
  assert!(trace.lock().unwrap().is_empty());
 }
 for pass in 0..5 {
  let lease = Session::acquire().unwrap();
  let mut cfg = AppConfig::default();
  cfg.input.vmc_osc_port = addr.port();
  cfg.output.enabled = false;
  cfg.runtime.persist_session_settings = false;
  cfg.vmc_osc_passthrough.enabled = false;
  let trace = Trace::default();
  let enabled = Arc::new(std::sync::atomic::AtomicBool::new(false));
  let layer = OutputBackendLayer::with_backends(
   cfg.output.backend,
   cfg.output.send_filter.clone(),
   vec![(
    cfg.output.backend,
    Box::new(Tap(Ets2Backend::isolated(), trace.clone(), enabled.clone())),
   )],
  )
  .unwrap();
  let state = RuntimeState::new(&cfg, path.clone(), false);
  let mut runtime = lease.start_loopback(&state, cfg, layer).unwrap();
  let mut d = Desk::new(state);
  // Avoid racing the receiver for the socket during startup.
  wait(|| {
   sender.send_to(&head(25.), addr).unwrap();
   d.sync();
   d.panel.yaw != 0
  });
  assert!(UdpSocket::bind(addr).is_err());
  assert!(runtime.is_running());
  assert!(Session::acquire().is_err());
  if pass == 0 {
   let result = Command::new(std::env::current_exe().unwrap())
    .args(["--exact", "tests::lifecycle", "--nocapture"])
    .env("UNVET_CHECK_BUSY", "1")
    .output()
    .unwrap();
   assert!(result.status.success() && String::from_utf8_lossy(&result.stdout).contains("child refused"));
   d.activate(Key::Measure);
   wait(|| {
    d.sync();
    d.panel.stage == Some("prepare")
   });
   assert!(d.escape());
   wait(|| {
    d.sync();
    d.panel.stage.is_none()
   });
  }
  if pass == 1 {
   let mut hot = super::shortcut::Shortcut::new("Ctrl+Shift+R");
   static FRONT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
   use std::sync::atomic::Ordering::SeqCst;
   hot.simulated(|_| FRONT.load(SeqCst));
   assert!(!hot.dispatch(&mut d, false, true));
   assert!(!hot.dispatch(&mut d, true, true)); // still down at focus gain
   assert!(!hot.dispatch(&mut d, true, false));
   assert!(hot.dispatch(&mut d, true, true));
   wait(|| {
    assert!(!hot.dispatch(&mut d, true, true));
    d.sync();
    d.panel.stage == Some("prepare")
   });
   FRONT.store(false, SeqCst);
   assert!(!hot.dispatch(&mut d, false, false));
   wait(|| {
    d.sync();
    d.panel.stage.is_none()
   });
   assert!(!d.panel.can_undo);
   FRONT.store(true, SeqCst);
   hot.dispatch(&mut d, true, false);
   assert!(hot.dispatch(&mut d, true, true));
   let started = Instant::now();
   loop {
    sender.send_to(&head(5.), addr).unwrap();
    d.sync();
    if d.panel.can_undo {
     break;
    }
    assert!(started.elapsed() < Duration::from_secs(6), "{}", d.detail_text());
    thread::sleep(Duration::from_millis(16));
   }
   assert!(started.elapsed() >= guide::PREPARE + Duration::from_millis(350));
   assert!(d.panel.stage.is_none());
   let center = app::get_runtime_snapshot(&d.state).active_center.unwrap();
   assert!((center[0].abs() - 5.).abs() < 0.2);
   println!("quick center {:?} after {:?}", center, started.elapsed());
   d.activate(Key::Undo);
   wait(|| {
    d.sync();
    !d.panel.can_undo
   });
   assert!(app::get_runtime_snapshot(&d.state).active_center.is_none());
  }
  // Drain startup packets before enabling output. The live idle heartbeat
  // starts after 250 ms, so send a fresh frame before opening the gate.
  wait(|| !app::get_runtime_snapshot(&d.state).active);
  sender.send_to(&head(25.), addr).unwrap();
  wait(|| {
   d.sync();
   d.panel.yaw != 0 && app::get_runtime_snapshot(&d.state).active
  });
  assert!(trace.lock().unwrap().is_empty());
  let mut screen = Screen::default();
  screen.layout(&d, area(0., 0., SIZE.0 as f32, SIZE.1 as f32));
  screen.pointer(Some((457., 92.)));
  screen.press();
  d.activate(screen.release().unwrap());
  assert!(d.panel.send);
  // The UI preference is synchronous; the worker opens the backend on its next tick.
  wait(|| enabled.load(std::sync::atomic::Ordering::Acquire));
  d.visibility(false);
  assert!(d.next_update().is_none());
  for i in 1..=6 {
   sender.send_to(&head(28.), addr).unwrap();
   wait(|| trace.lock().unwrap().len() >= i);
  }
  d.visibility(true);
  d.refresh(Instant::now());
  assert_eq!(d.panel.status, M::Ready);
  let live = trace.lock().unwrap().clone();
  assert_eq!(live.len(), 6);
  assert!(live.iter().all(|(_, yaw, on)| *on && yaw.abs() > 0.001), "observed {live:?}");
  assert!(live.windows(2).all(|w| w[0].0 + 1 == w[1].0));
  let now = Instant::now();
  if pass % 2 == 0 {
   runtime.stop().unwrap();
   runtime.stop().unwrap();
   assert!(!runtime.is_running() && Session::acquire().is_err());
  }
  drop(runtime);
  let elapsed = now.elapsed();
  let data = trace.lock().unwrap().clone();
  assert_eq!(data.len(), 7);
  assert_eq!(data[6], (data[5].0 + 1, 0., false));
  assert!(UdpSocket::bind(addr).is_ok());
  assert!(!path.exists());
  println!("pass {pass}: six poses + neutral, shutdown {elapsed:?}");
  if pass == 0 {
   render(&d);
  }
 }
 // Compare the P2.1/Web reset policy with the native opt-in on the same
 // runtime, UDP receiver and suspended game output. The head has returned
 // below the 24 degree trigger, so resetting a latch would lose this turn.
 for native in [false, true] {
  let lease = Session::acquire().unwrap();
  let mut cfg = AppConfig::default();
  cfg.input.vmc_osc_port = addr.port();
  cfg.output.enabled = false;
  cfg.runtime.persist_session_settings = false;
  cfg.vmc_osc_passthrough.enabled = false;
  let m = cfg.effective_mapping_mut();
  let mut blend = m.blend();
  blend.driving = Some(Driving {
   enabled: true,
   ..Default::default()
  });
  m.independent_blend = Some(blend);
  m.output_easing_enabled = false;
  let layer = OutputBackendLayer::with_backends(
   cfg.output.backend,
   cfg.output.send_filter.clone(),
   vec![(cfg.output.backend, Box::new(Ets2Backend::isolated()))],
  )
  .unwrap();
  let state = RuntimeState::new(&cfg, path.clone(), false);
  let state = if native { state.with_live_tuning() } else { state };
  let worker = lease.start_loopback(&state, cfg, layer).unwrap();
  let mut d = Desk::new(state);
  let sample = |d: &mut Desk, angle: f32| {
   wait(|| {
    sender.send_to(&head(angle), addr).unwrap();
    d.sync();
    d.panel.head.is_some_and(|a| (a[0] - angle).abs() < 0.2)
   })
  };
  sample(&mut d, 35.);
  sample(&mut d, 23.);
  assert_eq!(d.panel.phase, Some(DrivingPhase::Holding));
  let before = d.panel.yaw;
  assert!(before > 0);
  d.activate(Key::Step(2, 10));
  assert_eq!(d.panel.blend.driving.unwrap().sensitivity, 1.10);
  // Send several distinguishable frames, with no opportunity for a fresh turn.
  for a in [22., 23., 22., 23.] {
   sample(&mut d, a);
  }
  println!(
   "live_tuning={native} sensitivity 100->110 at 23 degrees: {before}% -> {}% {:?}",
   d.panel.yaw, d.panel.phase
  );
  if native {
   assert_eq!(d.panel.phase, Some(DrivingPhase::Holding));
   assert!(d.panel.yaw > before);
  } else {
   assert_eq!(d.panel.yaw, 0);
  }
  sample(&mut d, 4.);
  assert_eq!(d.panel.yaw, 0);
  if let Some(dir) = std::env::var_os("UNVET_ADJUST").map(PathBuf::from) {
   std::fs::create_dir_all(&dir).unwrap();
   let mut shots = Vec::new();
   d.activate(Key::Reset);
   for i in 0..72 {
    if i == 36 {
     let mut screen = Screen::default();
     screen.layout(&d, area(0., 0., 1000., 640.));
     screen.pointer(Some((709., 343.)));
     screen.press();
     assert!(screen.release() == Some(Key::Range(2)));
     d.activate(d.shortcut(screen.focus(), winit::keyboard::NamedKey::ArrowRight, true).unwrap());
    }
    let h = match i {
     0..=4 => 0.,
     5..=14 => (i - 4) as f32 * 3.5,
     15..=20 => 35.,
     21..=26 => 35. - (i - 20) as f32 * 2.,
     27..=55 => 23.,
     56..=65 => 23. - (i - 55) as f32 * 2.3,
     _ => 0.,
    };
    // Render later so font rasterization cannot change the sample interval.
    sender.send_to(&head(h), addr).unwrap();
    thread::sleep(Duration::from_millis(55));
    d.sync();
    let current = app::get_runtime_snapshot(&d.state);
    assert!((current.blend_reading.unwrap().head[0] - h).abs() < 0.2);
    if (36..56).contains(&i) {
     assert_eq!(d.panel.turning(), native);
    }
    shots.push(current);
   }
   drop(worker);
   let name = if native { "native.json" } else { "trace.json" };
   std::fs::write(dir.join(name), serde_json::to_vec(&shots).unwrap()).unwrap();
   if native {
    let start = Instant::now();
    let mut r = Raster::new(1000, 640, 1.).unwrap();
    for (i, frame) in shots.into_iter().enumerate() {
     d.observe(frame, start + Duration::from_secs_f32(i as f32 / 12.));
     super::comparison::picture(&d, &mut r, &dir, i);
    }
   }
  } else {
   drop(worker);
  }
  assert!(!path.exists());
 }
}

#[test]
#[ignore = "requires the isolated UNMotion runtime publisher"]
fn direct_unm() {
 use std::io::{BufRead, BufReader, Write};
 use std::process::Stdio;
 let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
 let mut publisher = Command::new(std::env::var_os("UNVET_UNM_PUBLISHER").unwrap())
  .arg(addr.port().to_string())
  .stdin(Stdio::piped())
  .stdout(Stdio::piped())
  .spawn()
  .unwrap();
 let mut pipe = publisher.stdin.take().unwrap();
 let mut result = BufReader::new(publisher.stdout.take().unwrap()).lines();
 assert_eq!(result.next().unwrap().unwrap(), "ready");
 let mut cfg = AppConfig::default();
 cfg.output.enabled = false;
 cfg.runtime.persist_session_settings = false;
 cfg.input.source = InputSource::UnmfZ;
 cfg.input.unmf_z_key = "unvet/p31".into();
 cfg.input.unmf_z_connect = Some(addr.to_string());
 let trace = Trace::default();
 let layer = OutputBackendLayer::with_backends(
  cfg.output.backend,
  cfg.output.send_filter.clone(),
  vec![(
   cfg.output.backend,
   Box::new(Tap(Ets2Backend::isolated(), trace.clone(), Default::default())),
  )],
 )
 .unwrap();
 let state = RuntimeState::new(&cfg, PathBuf::from("no-file"), false);
 let mut runtime = Session::acquire().unwrap().start_unmf_loopback(&state, cfg, layer).unwrap();
 assert!(Session::acquire().is_err());
 let mut desk = Desk::new(state);
 desk.page = Page::Connection;
 let mut batch = |x: f32, n| {
  for _ in 0..n {
   writeln!(pipe, "{x}").unwrap();
   assert_eq!(result.next().unwrap().unwrap(), "sent");
   thread::sleep(Duration::from_millis(20));
  }
 };
 batch(0., 75);
 desk.sync();
 let s = app::get_runtime_snapshot(&desk.state);
 println!(
  "input={} active={} stream={:?} error={:?}",
  s.input_connected, s.active, s.last_stream, s.last_error
 );
 assert!(desk.panel.live);
 assert_eq!(s.last_stream.as_deref(), Some("P31-UNM"));
 assert!(trace.lock().unwrap().is_empty());
 desk.activate(Key::Mode(true));
 desk.activate(Key::Send);
 batch(0.75, 45);
 desk.sync();
 let first = desk.panel.yaw;
 println!("yaw={first} head={:?}", desk.panel.head);
 assert_ne!(first, 0);
 let current_yaw = || trace.lock().unwrap().last().unwrap().1;
 let output = current_yaw();
 assert!(output.abs() > 0.001);
 render(&desk);
 thread::sleep(Duration::from_millis(1250));
 desk.sync();
 assert!(!desk.panel.live && desk.panel.yaw == 0);
 println!("private yaw before={} expired={}", output, current_yaw());
 assert!(current_yaw().abs() < 0.001);
 batch(-0.75, 45);
 desk.sync();
 println!(
  "return={} active={} frames={}",
  desk.panel.yaw,
  desk.panel.live,
  trace.lock().unwrap().len()
 );
 assert!(desk.panel.live && desk.panel.yaw * first < 0);
 assert!(output * current_yaw() < 0.);
 assert!(trace.lock().unwrap().iter().any(|(_, value, on)| *on && value.abs() > 0.001));
 runtime.stop().unwrap();
 drop(pipe);
 assert!(publisher.wait().unwrap().success());
}

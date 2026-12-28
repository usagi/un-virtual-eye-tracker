//! Lab only. Relay the isolated capturer's pose API to a loopback UNMF/Z endpoint.
use std::io::{self, BufRead, Write};
use un_motion_frame_zenoh::{Publisher, TopicMode, ZenohSessionBackend, ZenohSessionConfig, ZenohTopicStrategy};
fn main() {
 let backend = ZenohSessionBackend::open(
  &ZenohSessionConfig::default()
   .with_multicast_scouting(false)
   .with_listen_endpoint("tcp/127.0.0.1:55187"),
 )
 .unwrap();
 let mut tx = Publisher::new(backend).with_strategy(ZenohTopicStrategy::new("unvet-beta2/test".to_owned(), TopicMode::Frame));
 println!("READY");
 let mut prev = None;
 for line in io::stdin().lock().lines() {
  let frame: un_motion_frame::UNMotionFrame = serde_json::from_str(&line.unwrap()).unwrap();
  let t = frame.header.capture_timestamp_ns;
  if prev != Some(t) {
   tx.send(&frame).unwrap();
   prev = Some(t);
  }
  println!("{t}");
  io::stdout().flush().unwrap();
 }
}

//! Prints what U.N. Motion on this PC sends, for some seconds: `hear [SECONDS]`. Moves nothing.
use std::time::{Duration, Instant};
use unvet_core::ports::InputReceiver as _;
use unvet_input_unmf_z::{ReceiverOptions, UnmfZReceiver};

fn main() -> Result<(), Box<dyn std::error::Error>> {
 let seconds = std::env::args().nth(1).map_or(Ok(10), |s| s.parse())?;
 let mut receiver = UnmfZReceiver::new(ReceiverOptions::default());
 receiver.connect()?;
 let start = Instant::now();
 while start.elapsed() < Duration::from_secs(seconds) {
  if let Some(f) = receiver.poll_frame() {
   println!(
    "{:.2} head {:.1} {:.1} eyes {:.1} {:.1} up+ {} head? {} eyes? {}",
    start.elapsed().as_secs_f32(),
    f.head_yaw_deg,
    f.head_pitch_deg,
    f.eye_yaw_deg,
    f.eye_pitch_deg,
    f.eye_pitch_up_positive,
    !f.parts.missing_head,
    !f.parts.missing_eyes
   );
  }
  std::thread::sleep(Duration::from_millis(5));
 }
 println!("{:?}", receiver.stats());
 Ok(())
}

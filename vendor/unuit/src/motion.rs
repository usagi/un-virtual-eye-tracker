//! Stateless easing. The host owns the clock and when to stop requesting frames.
use core::time::Duration;
pub fn smoothstep(elapsed: Duration, duration: Duration) -> f32 {
	if elapsed >= duration {
		return 1.;
	}
	let t = elapsed.as_secs_f32() / duration.as_secs_f32();
	t * t * (3. - 2. * t)
}
#[test]
fn finish() {
	assert_eq!(smoothstep(Duration::ZERO, Duration::ZERO), 1.);
	assert_eq!(smoothstep(Duration::from_millis(75), Duration::from_millis(150)), 0.5);
}

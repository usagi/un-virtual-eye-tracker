use super::*;
use toml_edit::{DocumentMut, Item, TableLike};
use unuit_ui::{Editor, Field, Selection};
use unvet_config::{OutputSendFilterMode as Filter, UnmfZTopicMode as Topic};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
 Input,
 Forward,
 Output,
 Axes,
 Relative,
 Filter,
 Status,
 History,
 About,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldId {
 Port,
 Host,
 Udp,
 Tcp,
 Connect,
 TopicKey,
 Targets,
 Processes,
 Easing,
 Velocity,
 Return,
 Timeout,
 Axis(usize, usize),
 Tune(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
 Open(Tab),
 InputHelp,
 Back,
 Edit(FieldId),
 Apply,
 Source(InputSource),
 Topic(Topic),
 Backend(OutputBackendKind),
 Forward,
 Filter,
 Spike,
 Smooth,
 Invert(bool),
 Reset,
 Processes,
 Process(usize),
 Prev,
 Next,
 Older,
 Newer,
 Clear,
 ConfirmClear,
 Inspect(u64),
 Recent,
 Update,
 Dismiss,
 Manager,
 Notices,
 Recenter,
 Clutch,
}
pub struct Editing {
 pub opener: Key,
 pub id: FieldId,
 pub field: Field,
 pub placement: std::cell::RefCell<Option<controls::Placement>>,
 pub error: bool,
}
#[derive(Debug)]
pub struct Event {
 pub id: u64,
 pub elapsed_ms: u128,
 pub source: InputSource,
 pub tracking: bool,
 pub output: M,
 pub status: M,
 pub error: Option<String>,
}
impl Event {
 pub fn input_state(&self, en: bool) -> &'static str {
  language::tracking(self.tracking).text(en)
 }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Update {
 Available,
 Missing,
 Invalid,
}
#[derive(Default)]
pub struct Workspace {
 pub page: Option<Tab>,
 pub entry: Option<Key>,
 pub edit: Option<Editing>,
 original: AppConfig,
 draft: AppConfig,
 pub processes: Option<Vec<String>>,
 offset: usize,
 pub notice: Option<M>,
 pub last_error: Option<String>,
 pub history: std::collections::VecDeque<Event>,
 pub update: Option<Update>,
 pub confirm_clear: bool,
 pub sequence: u64,
 pub detail: Option<(u64, String)>,
 pub restart: bool,
 pub log_offset: usize,
 pub since: Option<Instant>,
 pub offer_driving: bool,
}
fn patch_table(doc: &mut dyn TableLike, old: &dyn TableLike, new: &dyn TableLike) -> Result<(), Box<dyn Error>> {
 for (name, _) in old.iter() {
  if !new.contains_key(name) {
   doc.remove(name);
  }
 }
 for (name, item) in new.iter() {
  let prev = old.get(name);
  if prev.is_some_and(|p| p.to_string() == item.to_string()) {
   continue;
  }
  if let (Some(a), Some(b)) = (prev.and_then(Item::as_table_like), item.as_table_like()) {
   if !doc.contains_key(name) {
    doc.insert(name, Item::Table(toml_edit::Table::new()));
   }
   patch_table(doc.get_mut(name).and_then(Item::as_table_like_mut).ok_or("expected table")?, a, b)?;
  } else {
   let mut next = item.clone();
   if let (Some(a), Some(b)) = (doc.get(name).and_then(Item::as_value), next.as_value_mut()) {
    *b.decor_mut() = a.decor().clone();
   }
   doc.insert(name, next);
  }
 }
 Ok(())
}
fn axes(m: &unvet_config::MappingConfig) -> [[f32; 4]; 4] {
 [
  [
   m.yaw_pos_input_deadzone,
   m.yaw_pos_input_range_end,
   m.yaw_pos_output_range_start,
   m.yaw_pos_output_multiplier,
  ],
  [
   m.yaw_neg_input_deadzone,
   m.yaw_neg_input_range_end,
   m.yaw_neg_output_range_start,
   m.yaw_neg_output_multiplier,
  ],
  [
   m.pitch_pos_input_deadzone,
   m.pitch_pos_input_range_end,
   m.pitch_pos_output_range_start,
   m.pitch_pos_output_multiplier,
  ],
  [
   m.pitch_neg_input_deadzone,
   m.pitch_neg_input_range_end,
   m.pitch_neg_output_range_start,
   m.pitch_neg_output_multiplier,
  ],
 ]
}
fn set_axis(m: &mut unvet_config::MappingConfig, i: usize, v: [f32; 4]) {
 match i {
  0 => {
   [
    m.yaw_pos_input_deadzone,
    m.yaw_pos_input_range_end,
    m.yaw_pos_output_range_start,
    m.yaw_pos_output_multiplier,
   ] = v
  },
  1 => {
   [
    m.yaw_neg_input_deadzone,
    m.yaw_neg_input_range_end,
    m.yaw_neg_output_range_start,
    m.yaw_neg_output_multiplier,
   ] = v
  },
  2 => {
   [
    m.pitch_pos_input_deadzone,
    m.pitch_pos_input_range_end,
    m.pitch_pos_output_range_start,
    m.pitch_pos_output_multiplier,
   ] = v
  },
  3 => {
   [
    m.pitch_neg_input_deadzone,
    m.pitch_neg_input_range_end,
    m.pitch_neg_output_range_start,
    m.pitch_neg_output_multiplier,
   ] = v
  },
  _ => unreachable!(),
 }
}
fn preview(c: &AppConfig, state: &RuntimeState) {
 let m = &c.mapping;
 let [a, b, d, e] = axes(m);
 app::set_output_axis_ranges(
  a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], d[0], d[1], d[2], d[3], e[0], e[1], e[2], e[3], state,
 );
 app::set_output_axis_inversion(m.invert_output_yaw, m.invert_output_pitch, state);
 app::set_output_easing(m.output_easing_enabled, m.smoothing_alpha, state);
 app::set_spike_rejection_enabled(c.input_filter.spike_rejection_enabled, state);
 app::set_ets2_relative_angular_velocity(m.ets2_relative_angular_velocity_deg_per_sec, state);
 app::set_ets2_relative_auto_return_angular_velocity(m.ets2_relative_auto_return_angular_velocity_deg_per_sec, state);
 app::set_ets2_relative_accumulation_reset(
  m.ets2_relative_accumulation_reset_enabled,
  m.ets2_relative_accumulation_reset_timeout_secs,
  state,
 );
}
fn split(s: &str) -> Vec<String> {
 s.split([',', ';'])
  .map(str::trim)
  .filter(|v| !v.is_empty())
  .map(String::from)
  .collect()
}
fn percent(v: f32) -> String {
 ((v * 10000.).round() / 100.).to_string()
}
impl Workspace {
 pub fn new(c: AppConfig) -> Self {
  Self {
   since: Some(Instant::now()),
   original: c.clone(),
   draft: c,
   ..Default::default()
  }
 }
 pub fn dirty(&self) -> bool {
  self.draft != self.original
 }
 pub fn patch(&self, doc: &mut DocumentMut) -> Result<(), Box<dyn Error>> {
  if self.dirty() {
   patch_table(
    doc.as_table_mut(),
    toml_edit::ser::to_document(&self.original)?.as_table(),
    toml_edit::ser::to_document(&self.draft)?.as_table(),
   )?;
  }
  Ok(())
 }
 pub fn matches(&self, check: &AppConfig) -> bool {
  if !self.dirty() {
   return true;
  }
  let mut expected = self.draft.clone();
  expected.runtime = check.runtime.clone();
  expected.input.source = check.input.source;
  expected.effective_mapping_mut().independent_blend = check.effective_mapping().independent_blend;
  &expected == check
 }
 pub fn saved(&mut self) {
  let a = &self.original;
  let b = &self.draft;
  self.restart |= a.input != b.input || a.output != b.output || a.vmc_osc_passthrough != b.vmc_osc_passthrough;
  self.original.clone_from(b);
 }
 pub fn revert(&mut self, state: &RuntimeState) {
  if self.dirty() {
   self.draft.clone_from(&self.original);
   preview(&self.draft, state);
  }
  self.notice = None;
 }
 fn value(&self, id: FieldId) -> String {
  use FieldId::*;
  let c = &self.draft;
  let m = &c.mapping;
  match id {
   Tune(_) => unreachable!("handled by cockpit"),
   Port => c.input.vmc_osc_port.to_string(),
   Host => c.input.host.clone(),
   Udp => c.input.udp_port.to_string(),
   Tcp => c.input.tcp_port.to_string(),
   Connect => c.input.unmf_z_connect.clone().unwrap_or_default(),
   TopicKey => c.input.unmf_z_key.clone(),
   Targets => c.vmc_osc_passthrough.targets.join(", "),
   Processes => c.output.send_filter.process_names.join(", "),
   Easing => percent(m.smoothing_alpha),
   Velocity => m.ets2_relative_angular_velocity_deg_per_sec.to_string(),
   Return => m.ets2_relative_auto_return_angular_velocity_deg_per_sec.to_string(),
   Timeout => m.ets2_relative_accumulation_reset_timeout_secs.to_string(),
   Axis(i, j) => percent(axes(m)[i][j]),
  }
 }
 fn update(&mut self, id: FieldId, s: &str) -> Result<(), ()> {
  use FieldId::*;
  let s = s.trim();
  let number = |lo: f32, hi: f32| s.parse::<f32>().ok().filter(|v| (lo..=hi).contains(v)).ok_or(());
  let port = || s.parse::<u16>().ok().filter(|v| *v > 0).ok_or(());
  let c = &mut self.draft;
  let m = &mut c.mapping;
  match id {
   Tune(_) => unreachable!("handled by cockpit"),
   Port => c.input.vmc_osc_port = port()?,
   Udp => c.input.udp_port = port()?,
   Tcp => c.input.tcp_port = port()?,
   Host => {
    if s.is_empty() || s.contains(char::is_whitespace) {
     return Err(());
    }
    c.input.host = s.to_owned()
   },
   Connect => {
    let address = app::normalize_unmf_z_connect(Some(s)).map_err(|_| ())?;
    if address.is_some() && address != c.input.input_unmf_z_connect() {
     return Err(());
    }
    c.input.unmf_z_connect = address;
   },
   TopicKey => c.input.unmf_z_key = app::normalize_unmf_z_key(s),
   Targets => c.vmc_osc_passthrough.targets = app::sanitize_passthrough_targets(split(s)).map_err(|_| ())?,
   Processes => c.output.send_filter.process_names = split(s),
   Easing => m.smoothing_alpha = number(1., 100.)? / 100.,
   Velocity => m.ets2_relative_angular_velocity_deg_per_sec = number(1., 720.)?,
   Return => m.ets2_relative_auto_return_angular_velocity_deg_per_sec = number(1., 720.)?,
   Timeout => m.ets2_relative_accumulation_reset_timeout_secs = number(0.05, 10.)?,
   Axis(i, j) => {
    let mut a = axes(m)[i];
    a[j] = number(0., 100.)? / 100.;
    if a[0] > a[1] || a[2] > a[3] {
     return Err(());
    }
    set_axis(m, i, a)
   },
  }
  Ok(())
 }
 pub fn issue(&self) -> Option<(Tab, M)> {
  let c = &self.draft;
  if c.vmc_osc_passthrough.enabled && c.vmc_osc_passthrough.targets.is_empty() && c.vmc_osc_passthrough != self.original.vmc_osc_passthrough
  {
   return Some((Tab::Forward, M::TargetRequired));
  }
  let f = &c.output.send_filter;
  if f.mode == Filter::ForegroundProcess && f.process_names.is_empty() && *f != self.original.output.send_filter {
   return Some((Tab::Filter, M::ProcessRequired));
  }
  None
 }
}
impl Desk {
 pub(super) fn setup_action(&mut self, a: Action) {
  use setup::Action::*;
  let s = &mut self.setup;
  let inspecting = s.detail.take().is_some();
  let confirmed = std::mem::take(&mut s.confirm_clear);
  let update = s.update.take();
  if a == Back && (inspecting || confirmed || update.is_some()) {
   return;
  }
  s.notice = None;
  let c = &mut s.draft;
  match a {
   InputHelp => {
    if s.page.is_none() {
     s.entry = Some(Key::Setup(InputHelp));
    }
    s.page = Some(Tab::Input);
   },
   Recent => {
    s.log_offset = 0;
    s.page = Some(Tab::History);
   },
   Open(t) => {
    if s.page.is_none() {
     s.entry = Some(Key::Setup(Open(t)));
    }
    s.log_offset = 0;
    s.page = Some(t);
    s.processes = None;
   },
   Back => {
    if s.edit.take().is_none() && s.processes.take().is_none() {
     s.page = None;
    }
   },
   Edit(id) => {
    let value = if let FieldId::Tune(i) = id {
     let Some((_, _, v)) = self.range(i) else { return };
     format!("{v:.0}")
    } else {
     s.value(id)
    };
    let caret = value.len();
    let Ok(ed) = Editor::new(value) else {
     self.setup.notice = Some(M::ValueUnavailable);
     return;
    };
    let mut field = Field::new(ed, 40);
    let _ = field.select(Selection { anchor: 0, caret });
    self.setup.edit = Some(Editing {
     opener: Key::Setup(Edit(id)),
     id,
     field,
     placement: Default::default(),
     error: false,
    });
   },
   Apply => {
    let Some(mut edit) = s.edit.take() else {
     return;
    };
    if let FieldId::Tune(i) = edit.id {
     if !edit.field.composing()
      && let Some((lo, hi, current)) = self.range(i)
      && let Ok(v) = cockpit::unit(i).parse(edit.field.value())
      && (lo..=hi).contains(&(v as f32))
     {
      if v == current.round() as i64 {
       return;
      }
      if let Some(k) = self.target(i, v as f32) {
       return self.activate(k);
      }
     }
     edit.error = true;
     self.setup.edit = Some(edit);
     return;
    }
    if edit.field.composing() || s.update(edit.id, edit.field.value()).is_err() {
     edit.error = true;
     s.edit = Some(edit);
     return;
    }
    if matches!(
     edit.id,
     FieldId::Axis(..) | FieldId::Easing | FieldId::Velocity | FieldId::Return | FieldId::Timeout
    ) {
     preview(&s.draft, &self.state);
    }
   },
   Source(src) => self.next_source = src,
   Topic(t) => c.input.unmf_z_topic_mode = t,
   Backend(b) => c.output.backend = b,
   Forward => c.vmc_osc_passthrough.enabled ^= true,
   Filter => {
    c.output.send_filter.mode = if c.output.send_filter.mode == unvet_config::OutputSendFilterMode::Unrestricted {
     unvet_config::OutputSendFilterMode::ForegroundProcess
    } else {
     unvet_config::OutputSendFilterMode::Unrestricted
    }
   },
   Spike => {
    c.input_filter.spike_rejection_enabled ^= true;
    preview(c, &self.state);
   },
   Smooth => {
    c.mapping.output_easing_enabled ^= true;
    preview(c, &self.state);
   },
   Invert(yaw) => {
    if yaw {
     c.mapping.invert_output_yaw ^= true
    } else {
     c.mapping.invert_output_pitch ^= true
    }
    preview(c, &self.state);
   },
   Reset => {
    c.mapping.ets2_relative_accumulation_reset_enabled ^= true;
    preview(c, &self.state);
   },
   Processes => match app::list_running_processes() {
    Ok(mut names) => {
     names.sort_by_key(|n| n.to_lowercase());
     names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
     s.processes = Some(names);
     s.offset = 0;
    },
    Err(_) => s.notice = Some(M::ProcessListFailed),
   },
   Process(i) => {
    if let Some(name) = s.processes.as_ref().and_then(|names| names.get(i)) {
     let list = &mut c.output.send_filter.process_names;
     if let Some(n) = list.iter().position(|v| v.eq_ignore_ascii_case(name)) {
      list.remove(n);
     } else {
      list.push(name.clone());
     }
    }
   },
   Prev => s.offset = s.offset.saturating_sub(12),
   Next => s.offset += 12,
   Older => {
    if s.log_offset + 8 < s.history.len() {
     s.log_offset += 8
    }
   },
   Newer => s.log_offset = s.log_offset.saturating_sub(8),
   Inspect(id) => {
    if let Some(e) = s.history.iter().find(|e| e.id == id) {
     s.detail = e
      .error
      .as_ref()
      .map(|msg| (id, msg.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()));
    }
   },
   Clear => s.confirm_clear = !s.history.is_empty() && s.page == Some(Tab::History),
   ConfirmClear => {
    if !confirmed || s.page != Some(Tab::History) {
     return;
    }
    s.history.clear();
    s.log_offset = 0
   },
   Update => {
    if s.page == Some(Tab::About) {
     s.update = Some(match un_packagemanager::bundled("unvet", false) {
      Ok(true) => self::Update::Available,
      Ok(false) => self::Update::Missing,
      Err(_) => self::Update::Invalid,
     });
    }
   },
   Dismiss => {},
   Manager => {
    if s.page != Some(Tab::About) || update != Some(self::Update::Available) {
     return;
    }

    s.notice = Some(match un_packagemanager::bundled("unvet", true) {
     Ok(true) => M::OpenedUNPM,
     Ok(false) => M::UNPMIsNotBundled,
     Err(_) => M::ManagerFailed,
    })
   },
   Notices => {
    if open_notices().is_err() {
     s.notice = Some(M::NoticesFailed);
    }
   },
   Recenter => {
    app::request_recalibration(&self.state);
    s.notice = Some(M::CenterRequested);
   },
   Clutch => {
    let x = app::get_runtime_snapshot(&self.state);
    app::set_output_clutch(!x.output_clutch_engaged, &self.state);
   },
  }
 }
}
/// U.N. Motion installed beside this app, or by UNPM.
pub(super) fn motion_program() -> Option<std::path::PathBuf> {
 let name = if cfg!(windows) { "un-motion.exe" } else { "un-motion" };
 let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf));
 let managed = std::env::var_os("LOCALAPPDATA")
  .and_then(|dir| std::fs::read_dir(std::path::Path::new(&dir).join("UNPM")).ok())
  .into_iter()
  .flatten()
  .flatten()
  .map(|entry| entry.path());
 beside.into_iter().chain(managed).map(|dir| dir.join(name)).find(|path| path.is_file())
}
pub(super) fn open_motion() -> std::io::Result<()> {
 let program = motion_program().ok_or(std::io::ErrorKind::NotFound)?;
 let folder = program.parent().ok_or(std::io::ErrorKind::NotFound)?.to_path_buf();
 std::process::Command::new(program).current_dir(folder).spawn().map(drop)
}
fn open_notices() -> std::io::Result<()> {
 let file = std::env::current_exe()?.with_file_name("THIRD_PARTY_NOTICES.md");
 if !file.symlink_metadata()?.is_file() {
  return Err(std::io::ErrorKind::InvalidData.into());
 }
 #[cfg(windows)]
 let mut command = std::process::Command::new(
  std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(std::io::ErrorKind::NotFound)?).join("System32/notepad.exe"),
 );
 #[cfg(not(windows))]
 let mut command = std::process::Command::new("xdg-open");
 command.arg(file).spawn()?;
 Ok(())
}

fn short(s: &str, n: usize) -> String {
 let mut result = String::new();
 let mut used = 0;
 for c in s.chars().filter(|v| !v.is_control()) {
  used += if c.is_ascii() { 1 } else { 2 };
  if used > n {
   result.push('…');
   break;
  }
  result.push(c)
 }
 result
}
impl Desk {
 pub(super) fn setup_view(&self, ui: &mut Ui<Key>, tab: Tab) {
  use self::Action as A;
  use FieldId as F;
  let w = &self.setup;
  let c = &w.draft;
  let m = &c.mapping;
  let theme = self.style.theme.resolve_daily(self.os, None);
  let pal = cockpit::palette(theme, self.style.richness);
  let s = pal.s;
  let (card, accent) = (pal.card, pal.mint);
  let (x, y) = super::origin(ui.bounds.w, ui.bounds.h);
  let b = |l, t, width, h| area(x + l, y + t, width, h);
  let en = self.english();
  let on = |v| if v { self.msg(M::On) } else { self.msg(M::Off) };
  macro_rules! txt {
   ($x:expr,$y:expr,$w:expr,$r:expr,$t:expr,$c:expr) => {
    ui.paint(Text(b($x, $y, $w, 32.), $r, $t, $c))
   };
  }
  macro_rules! btn {
   ($x:expr,$y:expr,$w:expr,$a:expr,$t:expr,$p:expr) => {
    controls::control(ui, b($x, $y, $w, 39.), $a, $t, $p, &pal)
   };
  }
  macro_rules! val {
   ($x:expr,$y:expr,$w:expr,$f:expr) => {{
    let v = short(&w.value($f), ($w / 11.) as usize - 3);
    btn!(
     $x,
     $y,
     $w,
     A::Edit($f),
     if v.is_empty() { self.msg(M::Unspecified) } else { &v },
     false
    );
   }};
  }
  let tabs = [
   (Tab::Input, self.msg(M::Input)),
   (Tab::Forward, self.msg(M::VMCForwarding)),
   (Tab::Output, self.msg(M::Output)),
   (Tab::Axes, self.msg(M::AxisRanges)),
   (Tab::Relative, self.msg(M::RelativeOutput)),
   (Tab::Filter, self.msg(M::OutputFilter)),
   (Tab::Status, self.msg(M::Diagnostics)),
   (Tab::History, self.msg(M::EventHistory)),
   (Tab::About, self.msg(M::AboutUpdates)),
  ];
  let title = tabs.iter().find(|e| e.0 == tab).unwrap().1;
  if let Some((_, message)) = &w.detail {
   let modal = b(100., 110., 800., 418.);
   let backdrop_alpha = (pal.dialog.backdrop_alpha as f32 / 255.).clamp(0.45, 0.72);
   let screen_bounds = ui.bounds;
   ui.canvas(|c| {
    c.rect_alpha(screen_bounds, 0., pal.dialog.backdrop, backdrop_alpha, 0.);
    c.glow_radii(modal, [18.; 4], 12., 0x000000, 0.36);
    c.rect_radii_alpha(modal, [18.; 4], pal.dialog.panel, 0.96, 0.);
    c.rect_radii_alpha(modal, [18.; 4], pal.dialog.border, 1., 1.);
    c.rect_radii_alpha(modal.local(20., 1.5, modal.w - 40., 1.), [0.; 4], pal.edge_highlight, 0.28, 0.);
   });
   txt!(133., 144., 720., Value, self.msg(M::DiagnosticDetails), s.text);
   let mut rest = message.as_str();
   for i in 0..7 {
    if rest.is_empty() {
     break;
    }
    if i == 6 {
     txt!(133., 200. + i as f32 * 32., 730., Status, &short(rest, 58), s.text);
     break;
    }
    let mut width = 0;
    let end = rest
     .char_indices()
     .find(|(_, c)| {
      width += if c.is_ascii() { 1 } else { 2 };
      width > 58
     })
     .map_or(rest.len(), |(idx, _)| idx);
    let end = if end < rest.len() {
     rest[..end].rfind(' ').filter(|&n| n >= end / 2).unwrap_or(end)
    } else {
     end
    };
    let (line, tail) = rest.split_at(end);
    txt!(133., 200. + i as f32 * 32., 730., Status, line, s.text);
    rest = tail.trim_start();
   }
   btn!(133., 463., 192., A::Dismiss, self.msg(M::Back), false);
   return;
  }
  if let Some(e) = &w.edit {
   let modal = b(95., 152., 810., 331.);
   let backdrop_alpha = (pal.dialog.backdrop_alpha as f32 / 255.).clamp(0.45, 0.72);
   let screen_bounds = ui.bounds;
   ui.canvas(|c| {
    c.rect_alpha(screen_bounds, 0., pal.dialog.backdrop, backdrop_alpha, 0.);
    c.glow_radii(modal, [18.; 4], 12., 0x000000, 0.36);
    c.rect_radii_alpha(modal, [18.; 4], pal.dialog.panel, 0.96, 0.);
    c.rect_radii_alpha(modal, [18.; 4], pal.dialog.border, 1., 1.);
    c.rect_radii_alpha(modal.local(20., 1.5, modal.w - 40., 1.), [0.; 4], pal.edge_highlight, 0.28, 0.);
   });
   let range;
   let hint = match e.id {
    F::Tune(i) => {
     let (a, b, _) = self.range(i).unwrap();
     range = format!("{}    {a:.0} – {b:.0} {}", self.adjustment_name(i), cockpit::unit(i).label);
     &range
    },
    F::Port | F::Tcp | F::Udp => self.msg(M::PortRange),
    F::Host => self.msg(M::IFacialMocapHost),
    F::TopicKey => self.msg(M::UNMFZKey),
    F::Connect => self.msg(M::EndpointHint),
    F::Targets => self.msg(M::TargetHint),
    F::Processes => self.msg(M::ExecutablesHint),
    F::Axis(..) => self.msg(M::RangeHint),
    F::Easing => self.msg(M::SmoothingRange),
    F::Timeout => self.msg(M::ResetRange),
    F::Velocity | F::Return => self.msg(M::VelocityHint),
   };
   txt!(128., 175., 736., Value, hint, s.text);
   ui.paint(Fill(b(125., 241., 750., 60.), 8., controls::mix(pal.bg, pal.card, 40)));
   ui.paint(Stroke(b(125., 241., 750., 60.), 8., 2., pal.gold));
   let drawn = controls::editor(ui, e, b(142., 256., 716., 30.), s, accent);
   let msg = if !drawn {
    self.msg(M::TextLayoutFailed)
   } else if e.error {
    self.msg(M::InvalidValue)
   } else if !e.field.selection().range().is_empty() {
    self.msg(M::ReplaceSelection)
   } else {
    self.msg(M::ConfirmHint)
   };
   txt!(128., 317., 740., Label, msg, if e.error { s.primary } else { s.secondary });
   btn!(128., 402., 176., A::Back, self.msg(M::CancelValue), false);
   btn!(695., 402., 176., A::Apply, self.msg(M::Confirm), true);
   return;
  }
  if let Some(names) = &w.processes {
   txt!(36., 32., 860., Value, self.msg(M::PickProcesses), s.text);
   for (j, name) in names.iter().skip(w.offset).take(12).enumerate() {
    btn!(
     36. + (j % 2) as f32 * 470.,
     106. + (j / 2) as f32 * 65.,
     452.,
     A::Process(j + w.offset),
     &short(name, 34),
     c.output.send_filter.process_names.iter().any(|n| n.eq_ignore_ascii_case(name))
    );
   }
   if w.offset > 0 {
    btn!(36., 548., 151., A::Prev, self.msg(M::Previous), false);
   }
   if names.len() > w.offset + 12 {
    btn!(200., 548., 151., A::Next, self.msg(M::Next), false);
   }
   txt!(
    410.,
    551.,
    270.,
    Label,
    &format!("{} / {}", w.offset / 12 + 1, names.len().div_ceil(12).max(1)),
    s.secondary
   );
   btn!(770., 548., 186., A::Back, self.msg(M::Done), true);
   return;
  }
  btn!(
   24.,
   22.,
   204.,
   A::Back,
   if matches!(self.page, Page::Settings | Page::Connection) {
    self.msg(M::BackToSettings)
   } else {
    self.msg(M::BackToDrive)
   },
   false
  );
  txt!(263., 25., 382., Value, title, s.text);
  let gold = pal.gold;
  let pending = self.dirty();
  if pending {
   ui.paint(Dot(x + 653., y + 42., 3., gold));
  }
  txt!(
   665.,
   26.,
   124.,
   Label,
   if pending { self.msg(M::Unsaved) } else { self.msg(M::Saved) },
   if pending { gold } else { s.secondary }
  );
  if self.panel.send {
   controls::gold_button(ui, b(796., 22., 178., 39.), Some(Key::Send), self.msg(M::StopGameOutput), false, &pal);
  } else {
   txt!(796., 26., 178., Label, self.msg(M::OutputOff), s.secondary);
  }
  for (i, (t, label)) in tabs.into_iter().enumerate() {
   btn!(24., 95. + i as f32 * 49., 204., A::Open(t), label, tab == t);
  }
  ui.with_raster(|r| {
   cockpit::paint_card_chrome_raster(
    r,
    b(247., 85., 729., 452.),
    cockpit::card_radii(16., true, pal.richness),
    &pal,
    true,
   )
  });
  let row = |i: usize| {
   if tab == Tab::Input {
    149. + i as f32 * 63.
   } else {
    109. + i as f32 * 64.
   }
  };
  macro_rules! label {
   ($i:expr,$key:expr) => {
    txt!(273., row($i) + 3., 300., Label, self.msg($key), s.text)
   };
  }
  macro_rules! note {
   ($i:expr,$key:expr) => {
    txt!(273., row($i), 672., Status, self.msg($key), s.secondary)
   };
  }
  let snap = app::get_runtime_snapshot(&self.state);
  match tab {
   Tab::Input => {
    txt!(
     273.,
     98.,
     327.,
     Label,
     &format!("{}  {}", self.msg(M::Now), self.input_text()),
     accent
    );
    let next = match self.next_source {
     InputSource::UnmfZ => "UNLink",
     InputSource::VmcOsc => "VMC / OSC",
     InputSource::IfacialmocapUdp => "iFacial UDP",
     InputSource::IfacialmocapTcp => "iFacial TCP",
    };
    txt!(
     614.,
     98.,
     340.,
     Label,
     &format!("{}  {}", self.msg(M::AfterSaveRestart), next),
     s.text
    );
    for (i, (source, name)) in [
     (InputSource::UnmfZ, "UNLink"),
     (InputSource::VmcOsc, "VMC / OSC"),
     (InputSource::IfacialmocapUdp, "iFacial UDP"),
     (InputSource::IfacialmocapTcp, "iFacial TCP"),
    ]
    .into_iter()
    .enumerate()
    {
     btn!(
      273. + i as f32 * 170.,
      row(0),
      162.,
      A::Source(source),
      name,
      self.next_source == source
     );
    }
    match self.next_source {
     InputSource::UnmfZ => {
      label!(1, M::Topic);
      for (i, (v, label)) in [
       (Topic::Frame, self.msg(M::FrameTopic)),
       (Topic::ByPrimarySource, self.msg(M::PrimaryTopic)),
       (Topic::ByStreamId, self.msg(M::StreamTopic)),
      ]
      .into_iter()
      .enumerate()
      {
       btn!(
        449. + i as f32 * 168.,
        row(1),
        160.,
        A::Topic(v),
        label,
        c.input.unmf_z_topic_mode == v
       );
      }
      label!(2, M::Key);
      val!(449., row(2), 496., F::TopicKey);
      label!(3, M::Endpoint);
      if c.input.input_unmf_z_connect().is_some() {
       val!(449., row(3), 496., F::Connect);
       txt!(273., row(4), 672., Status, self.msg(M::LegacyAddress), gold);
      } else {
       txt!(449., row(3), 496., Label, self.msg(M::AutoConnect), accent);
       note!(4, M::DiscoveryHint);
      }
     },
     InputSource::VmcOsc => {
      label!(1, M::ReceivePort);
      val!(593., row(1), 352., F::Port);
      note!(2, M::ReceiverHint);
      note!(3, M::ForwardHint);
     },
     _ => {
      label!(1, M::Host);
      val!(449., row(1), 496., F::Host);
      label!(2, M::Port);
      val!(
       449.,
       row(2),
       496.,
       if self.next_source == InputSource::IfacialmocapTcp {
        F::Tcp
       } else {
        F::Udp
       }
      );
     },
    }
   },
   Tab::Forward => {
    label!(0, M::RawUDPForwarding);
    btn!(
     593.,
     row(0),
     352.,
     A::Forward,
     on(c.vmc_osc_passthrough.enabled),
     c.vmc_osc_passthrough.enabled
    );
    label!(1, M::Targets);
    val!(273., row(2), 672., F::Targets);
    note!(3, M::TargetExample);
    txt!(
     273.,
     row(4),
     670.,
     Label,
     if snap.input_source != InputSource::VmcOsc {
      self.msg(M::SourceMismatch)
     } else if snap.vmc_osc_passthrough_enabled {
      self.msg(M::ForwardIndependent)
     } else {
      self.msg(M::ForwardDisabled)
     },
     accent
    );
    note!(5, M::AvoidLoop);
   },
   Tab::Output => {
    for (i, (kind, title)) in [
     (OutputBackendKind::Ets2, "ETS2 / ATS"),
     (OutputBackendKind::Ets2Relative, self.msg(M::RelativeChoice)),
     (OutputBackendKind::Mouse, self.msg(M::Mouse)),
     (OutputBackendKind::Keyboard, self.msg(M::Keyboard)),
     (OutputBackendKind::Touch, self.msg(M::Touch)),
    ]
    .into_iter()
    .enumerate()
    {
     btn!(
      273. + i as f32 * 136.,
      row(0),
      127.,
      A::Backend(kind),
      title,
      c.output.backend == kind
     );
    }
    label!(1, M::InvertOutput);
    btn!(580., row(1), 175., A::Invert(true), self.msg(M::Yaw), m.invert_output_yaw);
    btn!(768., row(1), 175., A::Invert(false), self.msg(M::Pitch), m.invert_output_pitch);
    label!(2, M::OutputSmoothing);
    btn!(580., row(2), 175., A::Smooth, on(m.output_easing_enabled), m.output_easing_enabled);
    val!(768., row(2), 175., F::Easing);
    label!(3, M::SpikeRejection);
    btn!(
     580.,
     row(3),
     363.,
     A::Spike,
     on(c.input_filter.spike_rejection_enabled),
     c.input_filter.spike_rejection_enabled
    );
    note!(4, M::SmoothingHint);
    txt!(
     273.,
     row(5),
     670.,
     Label,
     &format!(
      "{}  {}    /    {}",
      self.msg(M::Now),
      self.msg(self.panel.output),
      self.msg(M::BackendHint)
     ),
     s.text
    );
   },
   Tab::Axes => {
    note!(0, M::RangesHint);
    for (i, name) in [
     self.msg(M::InputMin),
     self.msg(M::InputMax),
     self.msg(M::OutMin),
     self.msg(M::OutMax),
    ]
    .into_iter()
    .enumerate()
    {
     txt!(437. + 129. * i as f32, row(1), 124., Label, name, s.secondary);
    }
    for (i, name) in [self.msg(M::Right), self.msg(M::Left), self.msg(M::Up), self.msg(M::Down)]
     .into_iter()
     .enumerate()
    {
     txt!(273., row(2 + i), 145., Label, name, s.text);
     for j in 0..4 {
      val!(434. + 129. * j as f32, row(2 + i), 118., F::Axis(i, j));
     }
    }
   },
   Tab::Relative => {
    label!(0, M::TurnRate);
    val!(593., row(0), 352., F::Velocity);
    label!(1, M::ReturnRate);
    val!(593., row(1), 352., F::Return);
    label!(2, M::ResetMotion);
    btn!(
     593.,
     row(2),
     352.,
     A::Reset,
     on(m.ets2_relative_accumulation_reset_enabled),
     m.ets2_relative_accumulation_reset_enabled
    );
    label!(3, M::Delay);
    val!(593., row(3), 352., F::Timeout);
    note!(5, M::RelativeHint);
   },
   Tab::Filter => {
    label!(0, M::ForegroundOnly);
    let on_filter = c.output.send_filter.mode == Filter::ForegroundProcess;
    btn!(593., row(0), 352., A::Filter, on(on_filter), on_filter);
    label!(1, M::AllowedExecutables);
    btn!(593., row(1), 352., A::Processes, self.msg(M::SelectRunningApps), false);
    val!(273., row(2), 672., F::Processes);
    note!(3, M::ExecutableExamples);
    txt!(
     273.,
     row(4),
     672.,
     Label,
     &short(
      snap
       .output_send_filter_active_process
       .as_deref()
       .unwrap_or(self.msg(M::ForegroundUnknown)),
      54
     ),
     accent
    );
    note!(5, M::UnrestrictedHint);
   },
   Tab::Status | Tab::History => {
    let diagnostic = tab == Tab::Status;
    let rule = controls::mix(card, s.text, 19);
    if diagnostic {
     let live = snap.active && snap.input_connected;
     // Use the same observation for labels, indicators and the proposed remedy.
     let current = Panel::from(snap.clone());
     let ready = current.status == M::Ready;
     for (i, (label, value, ok)) in [
      (self.msg(M::InputNow), format!("{}   /   {}", current.input.0, self.msg(language::tracking(live))), live),
      (
       self.msg(M::OutputNow),
       format!("{}   /   {}", self.msg(current.output), self.msg(current.status)),
       ready,
      ),
     ]
     .into_iter()
     .enumerate()
     {
      let top = 102. + i as f32 * 45.;
      let color = if ok { accent } else { gold };
      if ok {
       ui.paint(Dot(x + 281., y + top + 16., 5., color));
      } else {
       for dx in [0., 6.] {
        ui.paint(Fill(b(276. + dx, top + 10., 3., 12.), 1., color));
       }
      }
      txt!(297., top, 126., Label, label, s.secondary);
      txt!(431., top, 509., Label, &value, color);
     }
     let confidence = if live {
      format!("{:.0}%", snap.confidence * 100.)
     } else {
      "—".into()
     };
     txt!(
      738.,
      102.,
      209.,
      Status,
      &format!("{}   {}", self.msg(M::Confidence), confidence),
      s.secondary
     );
     let legacy = snap.input_source == InputSource::UnmfZ && snap.unmf_z_connect.is_some();
     let hint = if !live {
      match snap.input_source {
       InputSource::VmcOsc => format!("{}   UDP {}", self.msg(M::CheckVmc), snap.vmc_osc_port),
       InputSource::UnmfZ if snap.unmf_z_connect.is_some() => self.msg(M::LegacyAddress).into(),
       InputSource::UnmfZ if matches!(snap.waiting, Some(app::InputWait::Unusable)) => self.msg(M::WaitingPose).into(),
       InputSource::UnmfZ => format!("{}   {}", self.msg(M::CheckUnm), short(&snap.unmf_z_key, 24)),
       _ => self.msg(M::CheckIFacial).into(),
      }
     } else if ready {
      self.msg(M::OutputReadyHint).into()
     } else {
      self.msg(M::TrackingHint).into()
     };
     txt!(
      273.,
      188.,
      676.,
      Status,
      &short(if legacy || snap.waiting.is_some() { &hint } else { snap.last_error.as_deref().unwrap_or(&hint) }, 72),
      if snap.last_error.is_some() { gold } else { s.secondary }
     );
     ui.paint(Fill(b(273., 232., 672., 1.), 0., rule));
     txt!(273., 247., 380., Label, self.msg(M::RecentEvents), s.text);
     btn!(748., 244., 197., A::Recent, self.msg(M::ViewHistory), false);
    } else {
     txt!(
      273.,
      100.,
      670.,
      Label,
      &format!("{}   ·   {} / 32", self.msg(M::EventsThisSession), w.history.len()),
      s.text
     );
    }
    let top = if diagnostic { 290. } else { 144. };
    use unuit::layout::Track;
    let cols = b(273., top, 672., 32.)
     .row(
      8.,
      [
       Track::fixed(107.),
       Track::fixed(139.),
       Track::fixed(78.),
       Track::fixed(128.),
       Track::fill(1),
      ],
     )
     .expect("fixed event table");
    for (col, title) in cols.iter().zip([
     self.msg(M::Elapsed),
     self.msg(M::Source),
     self.msg(M::Tracking),
     self.msg(M::Target),
     self.msg(M::OutputState),
    ]) {
     ui.paint(Text(*col, Status, title, s.secondary));
    }
    ui.paint(Fill(b(273., top + 32., 672., 1.), 0., rule));
    let skip = if diagnostic { 0 } else { w.log_offset };
    for (i, event) in w.history.iter().rev().skip(skip).take(if diagnostic { 3 } else { 8 }).enumerate() {
     let source = match event.source {
      InputSource::VmcOsc => "VMC / OSC",
      InputSource::UnmfZ => "UNLink",
      InputSource::IfacialmocapUdp => "iFacial UDP",
      InputSource::IfacialmocapTcp => "iFacial TCP",
     };
     let stamp = format!("+{}.{:03}s", event.elapsed_ms / 1000, event.elapsed_ms % 1000);
     let status = self.msg(event.status);
     let previous = w.history.iter().rev().nth(skip + i + 1);
     for (j, (col, v)) in cols
      .iter()
      .zip([stamp.as_str(), source, event.input_state(en), self.msg(event.output), status])
      .enumerate()
     {
      let tint = match j {
       0 => s.secondary,
       2 if previous.is_none_or(|old| old.tracking != event.tracking) => {
        if event.tracking {
         accent
        } else {
         gold
        }
       },
       4 if event.error.is_some() => gold,
       _ => s.text,
      };
      let r = col.local(0., 36. + 34. * i as f32, col.w, 32.);
      if j == 4 && event.error.is_some() {
       controls::instrument(
        ui,
        r.local(0., 2., r.w, 28.),
        Some(Key::Setup(A::Inspect(event.id))),
        self.msg(M::ErrorDetails),
        false,
        &pal,
       );
      } else {
       ui.paint(Text(r, Status, v, tint));
      }
     }
    }
    if w.history.is_empty() {
     txt!(273., top + 46., 670., Status, self.msg(M::NoStateChangesYet), s.secondary);
    }
    if diagnostic {
     btn!(273., 465., 209., A::InputHelp, self.msg(M::InspectInput), false);
     btn!(490., 465., 225., A::Recenter, self.msg(M::Recalibrate), false);
     btn!(
      723.,
      465.,
      222.,
      A::Clutch,
      if snap.output_clutch_engaged {
       self.msg(M::DisengageClutch)
      } else {
       self.msg(M::EngageClutch)
      },
      false
     );
    } else if w.confirm_clear {
     txt!(273., 475., 308., Label, self.msg(M::ConfirmClear), s.text);
     btn!(590., 472., 158., A::ConfirmClear, self.msg(M::ClearAll), false);
     btn!(776., 472., 166., A::Dismiss, self.msg(M::Cancel), false);
    } else {
     controls::gold_button(
      ui,
      b(273., 472., 128., 39.),
      (w.log_offset > 0).then_some(Key::Setup(A::Newer)),
      self.msg(M::Newer),
      false,
      &pal,
     );
     txt!(
      425.,
      475.,
      76.,
      Label,
      &format!("{} / {}", w.log_offset / 8 + 1, w.history.len().div_ceil(8).max(1)),
      s.secondary
     );
     controls::gold_button(
      ui,
      b(510., 472., 128., 39.),
      (w.log_offset + 8 < w.history.len()).then_some(Key::Setup(A::Older)),
      self.msg(M::Older),
      false,
      &pal,
     );
     if !w.history.is_empty() {
      btn!(776., 472., 166., A::Clear, self.msg(M::ClearHistory), false);
     }
    }
   },
   Tab::About => {
    txt!(273., 109., 670., Value, "U.N. Virtual Eye Tracker", s.text);
    txt!(
     273.,
     152.,
     672.,
     Label,
     concat!("UNVET   ", env!("CARGO_PKG_VERSION"), "    /    UNUIT Native"),
     accent
    );
    txt!(
     273.,
     209.,
     462.,
     Status,
     "MIT License   ·   UNVET Contributors  /  USAGI.NETWORK",
     s.secondary
    );
    btn!(745., 204., 200., A::Notices, self.msg(M::OpenLicenses), false);
    ui.paint(Fill(b(273., 270., 672., 1.), 0., controls::mix(card, s.text, 19)));
    txt!(273., 292., 670., Value, self.msg(M::AppUpdates), s.text);
    txt!(
     273.,
     336.,
     670.,
     Label,
     if w.update == Some(Update::Available) {
      self.msg(M::UpdateHint)
     } else {
      self.msg(M::ManualUpdate)
     },
     s.secondary
    );
    let message = match w.update {
     Some(Update::Missing) => self.msg(M::MissingPackage),
     Some(Update::Invalid) => self.msg(M::InvalidPackage),
     _ if self.dirty() => self.msg(M::SaveBeforeUpdate),
     _ => self.msg(M::ExitGame),
    };
    txt!(273., 389., 672., Label, message, s.text);
    if let Some(check) = w.update {
     btn!(273., 449., 190., A::Dismiss, self.msg(M::BackAction), false);
     if check == Update::Available {
      btn!(617., 449., 328., A::Manager, self.msg(M::OpenUNPM), false);
     }
    } else {
     btn!(273., 449., 321., A::Update, self.msg(M::CheckPackage), false);
    }
   },
  }
  let issue = w.issue();
  let alert = w.notice.or_else(|| issue.map(|(_, msg)| msg));
  let msg = if let Some(key) = alert {
   self.msg(key)
  } else if self.error.is_some() {
   self.msg(M::ProfileSaveFailed)
  } else if matches!(tab, Tab::About | Tab::Status | Tab::History) {
   if self.dirty() {
    self.msg(M::OtherPending)
   } else if w.restart || self.original_source != snap.input_source {
    self.msg(M::RestartRouting)
   } else {
    self.msg(M::NoPendingChanges)
   }
  } else if matches!(tab, Tab::Input | Tab::Filter | Tab::Forward | Tab::Output) || w.restart || self.original_source != snap.input_source {
   self.msg(M::RestartInput)
  } else {
   self.msg(M::PreviewHint)
  };
  txt!(
   25.,
   559.,
   528.,
   Label,
   msg,
   if alert.is_some() || self.error.is_some() {
    gold
   } else {
    s.secondary
   }
  );
  let edit = self.file.is_some() && self.panel.stage.is_none() && self.dirty();
  controls::gold_button(
   ui,
   b(582., 555., 185., 44.),
   (edit && !self.panel.turning()).then_some(Key::Restore),
   self.msg(M::RevertAll),
   false,
   &pal,
  );
  if self.needs_relaunch() {
   controls::gold_button(ui, b(781., 555., 190., 44.), Some(Key::Relaunch), self.msg(M::Relaunch), true, &pal);
   return;
  }
  controls::gold_button(
   ui,
   b(781., 555., 190., 44.),
   (edit && issue.is_none_or(|(target, _)| target != tab)).then_some(Key::Save),
   if issue.is_some_and(|(target, _)| target != tab) {
    self.msg(M::ReviewIssue)
   } else {
    self.msg(M::SaveAll)
   },
   true,
   &pal,
  );
 }
}

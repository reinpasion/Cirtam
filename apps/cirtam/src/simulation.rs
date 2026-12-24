use cirtam_core::{
    analysis::{AnalysisKind, AnalysisPreference},
    circuit::{Circuit, Kind},
    diagnostics::Diagnostic,
    solver::{self, Solution},
    transient::{TransientConfig, TransientInitialization, TransientState},
};
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

pub const REFRESH: Duration = Duration::from_millis(33);
const MAX_PACING_WAIT_SECONDS: f64 = 3600.0;
const HISTORY_LIMIT: usize = 1024;
const TIMED_HISTORY_LIMIT: usize = 4096;
// Keep adjacent step indices distinguishable when converted to f64.
const MAX_STEP: u64 = 1 << 48;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Timed,
    Live,
}

pub struct Settings {
    pub analysis: AnalysisPreference,
    pub transient_init: TransientInitialization,
    pub mode: Mode,
    pub timestep: f64,
    pub end: f64,
    pub save_from: f64,
    pub speed: f64,
    pub unlimited: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            analysis: AnalysisPreference::Auto,
            transient_init: TransientInitialization::Zero,
            mode: Mode::Timed,
            timestep: 1e-3,
            end: 1.0,
            save_from: 0.0,
            speed: 1.0,
            unlimited: false,
        }
    }
}

struct Schedule {
    timestep: f64,
    end: Option<(u64, f64)>,
    save_from: f64,
    speed: Option<f64>,
}

impl Schedule {
    fn new(settings: &Settings) -> Result<Self, String> {
        let timestep = settings.timestep;
        if !timestep.is_finite() || timestep <= 0.0 {
            return Err("Timestep must be finite and greater than zero.".into());
        }
        let (end, save_from, speed) = match settings.mode {
            Mode::Timed => {
                let (end, save_from) = (settings.end, settings.save_from);
                if !(end.is_finite()
                    && save_from.is_finite()
                    && 0.0 <= save_from
                    && save_from <= end)
                {
                    return Err(
                        "Require finite times with 0 ≤ Save results from ≤ End time.".into(),
                    );
                }
                let steps = end / timestep;
                let rounded = steps.round();
                let near_integer =
                    (steps - rounded).abs() <= (steps * f64::EPSILON * 4.0).min(0.125);
                let last = if end == 0.0 {
                    0.0
                } else if near_integer {
                    rounded.max(1.0)
                } else {
                    steps.ceil().max(1.0)
                };
                if !last.is_finite() || last > MAX_STEP as f64 {
                    return Err("The end time and timestep require too many steps.".into());
                }
                (Some((last as u64, end)), save_from, None)
            }
            Mode::Live => {
                if !settings.unlimited && (!settings.speed.is_finite() || settings.speed <= 0.0) {
                    return Err("Live target speed must be finite and greater than zero.".into());
                }
                (None, 0.0, (!settings.unlimited).then_some(settings.speed))
            }
        };
        Ok(Self {
            timestep,
            end,
            save_from,
            speed,
        })
    }

    fn time(&self, step: u64) -> f64 {
        match self.end {
            Some((last, end)) if step == last => end,
            _ => step as f64 * self.timestep,
        }
    }

    fn retain(&self, time: f64) -> bool {
        time >= self.save_from || (self.save_from - time) <= time * f64::EPSILON * 4.0
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Running,
    Paused,
    Completed,
    Failed,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Clone)]
pub struct Sample {
    pub step: u64,
    pub time: f64,
    pub circuit: Arc<Circuit>,
    pub solution: Arc<Solution>,
}

#[derive(Clone)]
pub struct TraceSample {
    pub step: u64,
    pub time: f64,
    pub solution: Arc<Solution>,
}

#[derive(Clone)]
pub struct Snapshot {
    pub analysis: AnalysisKind,
    pub state: State,
    pub latest: Option<Sample>,
    pub history: VecDeque<TraceSample>,
    pub diagnostics: Arc<Vec<Diagnostic>>,
    pub solve_duration: Option<Duration>,
    pub failed_time: Option<f64>,
    pub retained_count: u64,
    stride: u64,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            analysis: AnalysisKind::DcOperatingPoint,
            state: State::Running,
            latest: None,
            history: VecDeque::new(),
            diagnostics: Arc::default(),
            solve_duration: None,
            failed_time: None,
            retained_count: 0,
            stride: 1,
        }
    }
}

#[derive(Default)]
struct RecordOutcome {
    appended: Option<TraceSample>,
    evicted: bool,
    compacted: bool,
    live: bool,
}

impl Snapshot {
    fn record(
        &mut self,
        sample: Sample,
        retain: bool,
        timed: bool,
        is_last: bool,
    ) -> RecordOutcome {
        let mut outcome = RecordOutcome {
            live: !timed,
            ..RecordOutcome::default()
        };
        if retain {
            let trace = TraceSample {
                step: sample.step,
                time: sample.time,
                solution: Arc::clone(&sample.solution),
            };
            if timed {
                self.retained_count += 1;
                let index = self.retained_count - 1;
                if is_last || index.is_multiple_of(self.stride) {
                    self.history.push_back(trace.clone());
                    outcome.appended = Some(trace);
                    if self.history.len() > TIMED_HISTORY_LIMIT {
                        let mut compacted = VecDeque::with_capacity(self.history.len() / 2 + 1);
                        for (index, sample) in self.history.drain(..).enumerate() {
                            if index % 2 == 0 {
                                compacted.push_back(sample);
                            }
                        }
                        self.history = compacted;
                        self.stride *= 2;
                        outcome.compacted = true;
                    }
                }
            } else {
                if self.history.len() == HISTORY_LIMIT {
                    self.history.pop_front();
                    outcome.evicted = true;
                }
                self.history.push_back(trace.clone());
                self.retained_count = self.history.len() as u64;
                outcome.appended = Some(trace);
            }
        }
        self.latest = Some(sample);
        outcome
    }
}

enum Command {
    Pause,
    Resume,
    Stop,
    Source(usize, f64),
}

pub fn is_live_source(kind: Kind) -> bool {
    matches!(kind, Kind::Voltage | Kind::Current)
}

#[derive(Debug)]
pub enum StartError {
    Settings(String),
    Initialization(Vec<Diagnostic>),
}

pub struct Run {
    commands: Sender<Command>,
    mailbox: Arc<Mutex<Mailbox>>,
    pub snapshot: Snapshot,
    pub mode: Mode,
    pub pause_pending: bool,
    component_kinds: Vec<Kind>,
}

impl Run {
    pub fn start(
        circuit: Circuit,
        analysis: AnalysisKind,
        settings: &Settings,
    ) -> Result<Self, StartError> {
        let schedule = Schedule::new(settings).map_err(StartError::Settings)?;
        let initial_state = match analysis {
            AnalysisKind::DcOperatingPoint => None,
            AnalysisKind::Transient => Some(
                TransientState::with_initialization(&circuit, settings.transient_init)
                    .map_err(StartError::Initialization)?,
            ),
        };
        let component_kinds = circuit.components.iter().map(|part| part.kind()).collect();
        let (commands, rx) = mpsc::channel();
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let output = Arc::clone(&mailbox);
        thread::Builder::new()
            .name("cirtam-sampler".into())
            .spawn(move || worker(circuit, analysis, initial_state, schedule, rx, output))
            .map_err(|error| {
                StartError::Settings(format!("Could not start the simulation worker: {error}"))
            })?;
        Ok(Self {
            commands,
            mailbox,
            snapshot: Snapshot {
                analysis,
                ..Snapshot::default()
            },
            mode: settings.mode,
            pause_pending: false,
            component_kinds,
        })
    }

    pub fn poll(&mut self) {
        let update = self
            .mailbox
            .try_lock()
            .ok()
            .map(|mut mailbox| std::mem::take(&mut *mailbox));
        let Some(update) = update else {
            return;
        };
        for change in update.changes {
            match change {
                HistoryChange::Append { samples, evicted } => {
                    let mut samples = samples;
                    let evicted = evicted.min(self.snapshot.history.len() + samples.len());
                    let from_history = evicted.min(self.snapshot.history.len());
                    for _ in 0..from_history {
                        self.snapshot.history.pop_front();
                    }
                    samples.drain(..evicted - from_history);
                    self.snapshot.history.extend(samples);
                }
                HistoryChange::Replace(samples) => {
                    self.snapshot.history = VecDeque::from(samples);
                }
            }
        }
        if let Some(update) = update.update {
            if update.state != State::Running {
                self.pause_pending = false;
            }
            update.apply(&mut self.snapshot);
        }
    }

    pub fn pause(&mut self) {
        if self.snapshot.state == State::Running && !self.pause_pending {
            self.pause_pending = self.commands.send(Command::Pause).is_ok();
        }
    }

    pub fn resume(&mut self) {
        if self.snapshot.state == State::Paused && self.commands.send(Command::Resume).is_ok() {
            self.snapshot.state = State::Running;
        }
    }

    pub fn can_edit_sources(&self) -> bool {
        self.mode == Mode::Live
            && self.snapshot.analysis == AnalysisKind::DcOperatingPoint
            && matches!(self.snapshot.state, State::Running | State::Paused)
    }

    pub fn queue_source(&self, index: usize, value: f64) -> Result<(), String> {
        if self.snapshot.analysis == AnalysisKind::Transient {
            return Err("Live source edits are not supported during transient runs.".into());
        }
        if !self.can_edit_sources() {
            return Err("Source edits require an active Live run.".into());
        }
        let kind = self
            .component_kinds
            .get(index)
            .copied()
            .filter(|&kind| is_live_source(kind))
            .ok_or("Only independent DC source values can be edited during Live sampling.")?;
        kind.check_value(value)?;
        self.commands
            .send(Command::Source(index, value))
            .map_err(|_| "The Live run has already ended.".into())
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Stop);
    }
}

struct Pace {
    origin_time: f64,
    wall_start: Instant,
}

impl Pace {
    fn wait(&self, time: f64, speed: f64, now: Instant) -> Duration {
        let seconds =
            (time - self.origin_time) / speed - now.duration_since(self.wall_start).as_secs_f64();
        Duration::from_secs_f64(seconds.clamp(0.0, MAX_PACING_WAIT_SECONDS))
    }
}

#[derive(Clone)]
struct SnapshotUpdate {
    analysis: AnalysisKind,
    state: State,
    latest: Option<Sample>,
    diagnostics: Arc<Vec<Diagnostic>>,
    solve_duration: Option<Duration>,
    failed_time: Option<f64>,
    retained_count: u64,
}

impl SnapshotUpdate {
    fn new(snapshot: &Snapshot) -> Self {
        Self {
            analysis: snapshot.analysis,
            state: snapshot.state,
            latest: snapshot.latest.clone(),
            diagnostics: Arc::clone(&snapshot.diagnostics),
            solve_duration: snapshot.solve_duration,
            failed_time: snapshot.failed_time,
            retained_count: snapshot.retained_count,
        }
    }

    fn apply(self, snapshot: &mut Snapshot) {
        snapshot.analysis = self.analysis;
        snapshot.state = self.state;
        snapshot.latest = self.latest;
        snapshot.diagnostics = self.diagnostics;
        snapshot.solve_duration = self.solve_duration;
        snapshot.failed_time = self.failed_time;
        snapshot.retained_count = self.retained_count;
    }
}

enum HistoryChange {
    Append {
        samples: Vec<TraceSample>,
        evicted: usize,
    },
    Replace(Vec<TraceSample>),
}

#[derive(Default)]
struct Mailbox {
    update: Option<SnapshotUpdate>,
    changes: Vec<HistoryChange>,
}

struct Publisher {
    mailbox: Arc<Mutex<Mailbox>>,
    last: Option<Instant>,
    pending: bool,
    pending_samples: Vec<TraceSample>,
    evicted: usize,
    replace: bool,
    live: bool,
}

impl Publisher {
    fn track(&mut self, outcome: RecordOutcome) {
        self.live = outcome.live;
        if outcome.compacted {
            self.pending_samples.clear();
            self.evicted = 0;
            self.replace = true;
        } else if !self.replace {
            if let Some(sample) = outcome.appended {
                self.pending_samples.push(sample);
            }
            if outcome.evicted {
                self.evicted += 1;
            }
            // Live history is a rolling window: past one window of unpublished changes, resend it whole.
            if self.live
                && (self.evicted >= HISTORY_LIMIT || self.pending_samples.len() >= HISTORY_LIMIT)
            {
                self.pending_samples.clear();
                self.evicted = 0;
                self.replace = true;
            }
        }
    }

    fn publish(&mut self, snapshot: &Snapshot) {
        let mut mailbox = self.mailbox.lock().expect("simulation mailbox");
        mailbox.update = Some(SnapshotUpdate::new(snapshot));
        let queued: usize = mailbox
            .changes
            .iter()
            .map(|change| match change {
                HistoryChange::Append { samples, .. } | HistoryChange::Replace(samples) => {
                    samples.len()
                }
            })
            .sum();
        if self.replace {
            mailbox.changes.clear();
            mailbox.changes.push(HistoryChange::Replace(
                snapshot.history.iter().cloned().collect(),
            ));
            self.pending_samples.clear();
            self.evicted = 0;
            self.replace = false;
        } else if self.live && queued + self.pending_samples.len() > HISTORY_LIMIT {
            mailbox.changes.clear();
            mailbox.changes.push(HistoryChange::Replace(
                snapshot.history.iter().cloned().collect(),
            ));
            self.pending_samples.clear();
            self.evicted = 0;
        } else if !self.pending_samples.is_empty() {
            mailbox.changes.push(HistoryChange::Append {
                samples: std::mem::take(&mut self.pending_samples),
                evicted: std::mem::take(&mut self.evicted),
            });
        }
        drop(mailbox);
        self.last = Some(Instant::now());
        self.pending = false;
    }

    fn remaining(&self) -> Option<Duration> {
        self.pending.then(|| {
            self.last.map_or(Duration::ZERO, |last| {
                REFRESH.saturating_sub(last.elapsed())
            })
        })
    }
}

struct Worker {
    snapshot: Snapshot,
    next: u64,
    pace: Option<Pace>,
    edits: HashMap<usize, f64>,
}

impl Worker {
    fn pacing_wait(&mut self, time: f64, speed: f64, now: Instant) -> Duration {
        self.pace
            .get_or_insert(Pace {
                origin_time: time,
                wall_start: now,
            })
            .wait(time, speed, now)
    }

    fn command(&mut self, command: Command, publisher: &mut Publisher) -> bool {
        let before = self.snapshot.state;
        match command {
            Command::Stop => return false,
            Command::Pause => self.snapshot.state = State::Paused,
            Command::Resume if self.snapshot.state == State::Paused => {
                self.pace = None;
                self.snapshot.state = State::Running;
            }
            Command::Source(index, value) => {
                self.edits.insert(index, value);
            }
            _ => {}
        }
        if before != self.snapshot.state {
            publisher.publish(&self.snapshot);
        }
        true
    }
}

enum Runner {
    Dc {
        circuit: Circuit,
        cached: Option<(Arc<Circuit>, Arc<Solution>)>,
    },
    Transient {
        circuit: Arc<Circuit>,
        state: TransientState,
    },
}

fn worker(
    circuit: Circuit,
    analysis: AnalysisKind,
    initial_state: Option<TransientState>,
    schedule: Schedule,
    commands: Receiver<Command>,
    mailbox: Arc<Mutex<Mailbox>>,
) {
    let mut run = Worker {
        snapshot: Snapshot {
            analysis,
            ..Snapshot::default()
        },
        // Transient runs publish after the first integration step, not at t = 0.
        next: match analysis {
            AnalysisKind::DcOperatingPoint => 0,
            AnalysisKind::Transient => 1,
        },
        pace: None,
        edits: HashMap::new(),
    };
    let mut runner = match analysis {
        AnalysisKind::DcOperatingPoint => Runner::Dc {
            circuit,
            cached: None,
        },
        AnalysisKind::Transient => Runner::Transient {
            circuit: Arc::new(circuit),
            state: initial_state.expect("transient runs require initialized state"),
        },
    };
    let mut publisher = Publisher {
        mailbox,
        last: None,
        pending: false,
        pending_samples: Vec::new(),
        evicted: 0,
        replace: false,
        live: false,
    };

    loop {
        match commands.try_recv() {
            Ok(command) => {
                if !run.command(command, &mut publisher) {
                    return;
                }
                continue;
            }
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {}
        }

        if run.snapshot.state == State::Paused {
            let Ok(command) = commands.recv() else { return };
            if !run.command(command, &mut publisher) {
                return;
            }
            continue;
        }

        if matches!(runner, Runner::Transient { .. })
            && schedule.end.is_some_and(|(last, _)| last == 0)
        {
            run.snapshot.state = State::Completed;
            publisher.publish(&run.snapshot);
            return;
        }

        if publisher.remaining().is_some_and(|wait| wait.is_zero()) {
            publisher.publish(&run.snapshot);
        }
        let final_time = schedule
            .end
            .filter(|&(last, _)| last == run.next)
            .map(|(_, end)| end);
        let planned_time = match &runner {
            Runner::Dc { .. } => schedule.time(run.next),
            Runner::Transient { state, .. } => {
                final_time.unwrap_or(state.time_seconds + schedule.timestep)
            }
        };
        if run.next > MAX_STEP || !planned_time.is_finite() {
            run.snapshot.state = State::Failed;
            run.snapshot.diagnostics = Arc::new(vec![Diagnostic::serious(
                None,
                "The run reached its representable time range.",
            )]);
            publisher.publish(&run.snapshot);
            return;
        }
        if let Some(speed) = schedule.speed {
            let wait = run.pacing_wait(planned_time, speed, Instant::now());
            if !wait.is_zero() {
                // A completed reading can become due for display before the next step.
                let wait = publisher
                    .remaining()
                    .map_or(wait, |refresh| wait.min(refresh));
                match commands.recv_timeout(wait) {
                    Ok(command) => {
                        if !run.command(command, &mut publisher) {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
                continue;
            }
        }
        let is_last = final_time.is_some();
        let (time, sample_circuit, sample_solution) = match &mut runner {
            Runner::Dc { circuit, cached } => {
                for (index, value) in run.edits.drain() {
                    let part = &mut circuit.components[index];
                    if part.params.set_live_dc_source_value(value).unwrap_or(false) {
                        *cached = None;
                    }
                }
                if cached.is_none() {
                    let started = Instant::now();
                    let result = solver::solve(circuit);
                    run.snapshot.solve_duration = Some(started.elapsed());
                    match result {
                        Ok(mut solution) => {
                            run.snapshot.diagnostics =
                                Arc::new(std::mem::take(&mut solution.diagnostics));
                            *cached = Some((Arc::new(circuit.clone()), Arc::new(solution)));
                        }
                        Err(diagnostics) => {
                            run.snapshot.state = State::Failed;
                            run.snapshot.failed_time = Some(planned_time);
                            run.snapshot.diagnostics = Arc::new(diagnostics);
                            publisher.publish(&run.snapshot);
                            return;
                        }
                    }
                }
                let (circuit, solution) = cached.as_ref().expect("a successful DC solve");
                (planned_time, Arc::clone(circuit), Arc::clone(solution))
            }
            Runner::Transient { circuit, state } => {
                run.edits.clear();
                let started = Instant::now();
                let result = if let Some(end) = final_time {
                    state.step_backward_euler_to(circuit, end)
                } else {
                    let config = TransientConfig::new(schedule.timestep)
                        .expect("the schedule validates the timestep");
                    state.step_backward_euler(circuit, config)
                };
                run.snapshot.solve_duration = Some(started.elapsed());
                match result {
                    Ok(mut solution) => {
                        run.snapshot.diagnostics =
                            Arc::new(std::mem::take(&mut solution.diagnostics));
                        (state.time_seconds, Arc::clone(circuit), Arc::new(solution))
                    }
                    Err(diagnostics) => {
                        run.snapshot.state = State::Failed;
                        run.snapshot.failed_time = Some(planned_time);
                        run.snapshot.diagnostics = Arc::new(diagnostics);
                        publisher.publish(&run.snapshot);
                        return;
                    }
                }
            }
        };
        let outcome = run.snapshot.record(
            Sample {
                step: run.next,
                time,
                circuit: sample_circuit,
                solution: sample_solution,
            },
            schedule.retain(time),
            schedule.end.is_some(),
            is_last,
        );
        publisher.track(outcome);
        if is_last {
            run.snapshot.state = State::Completed;
            publisher.publish(&run.snapshot);
            return;
        }
        publisher.pending = true;
        run.next += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cirtam_core::circuit::ComponentParams;
    use cirtam_core::persistence;

    fn start_run(circuit: Circuit, settings: &Settings) -> Result<Run, StartError> {
        let analysis = settings.analysis.resolve(&circuit);
        Run::start(circuit, analysis, settings)
    }

    fn divider() -> Circuit {
        persistence::decode(include_str!("../../../examples/divider.crtm")).unwrap()
    }

    fn wait_until(mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(4);
        while !done() {
            assert!(
                Instant::now() < deadline,
                "Sampler did not reach the expected state"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn await_snapshot(run: &mut Run, ready: impl Fn(&Snapshot) -> bool) {
        wait_until(|| {
            run.poll();
            ready(&run.snapshot)
        });
    }

    #[test]
    fn timed_runs_start_at_zero_and_shorten_final_step() {
        let settings = Settings {
            timestep: 0.3,
            end: 1.0,
            save_from: 0.25,
            ..Settings::default()
        };
        let schedule = Schedule::new(&settings).unwrap();
        assert_eq!(schedule.time(0), 0.0);
        let mut run = start_run(divider(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);
        let latest = run.snapshot.latest.as_ref().unwrap();
        assert_eq!((latest.step, latest.time), (4, 1.0));
        assert_eq!(
            run.snapshot
                .history
                .iter()
                .map(|sample| sample.step)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4]
        );
        for (sample, expected) in run.snapshot.history.iter().zip([0.3, 0.6, 0.9, 1.0]) {
            assert!((sample.time - expected).abs() < 1e-12);
            assert!(Arc::ptr_eq(&sample.solution, &latest.solution));
        }
        assert_eq!(run.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        assert!(!run.can_edit_sources());
        assert_eq!(
            run.queue_source(0, 12.0).unwrap_err(),
            "Source edits require an active Live run."
        );
    }

    #[test]
    fn decimal_grid_alignment_and_invalid_settings() {
        assert_eq!(
            Schedule::new(&Settings::default()).unwrap().end,
            Some((1000, 1.0))
        );
        let mut settings = Settings {
            timestep: 0.1,
            end: 0.3,
            save_from: 0.3,
            ..Settings::default()
        };
        let schedule = Schedule::new(&settings).unwrap();
        assert_eq!(schedule.end, Some((3, 0.3)));
        assert!(!schedule.retain(0.2));
        assert!(schedule.retain(schedule.time(3)));
        settings.end = 0.0;
        settings.save_from = 0.0;
        assert_eq!(Schedule::new(&settings).unwrap().end, Some((0, 0.0)));
        settings.end = f64::MAX;
        assert!(Schedule::new(&settings).is_err());
        settings.end = 0.3;
        settings.save_from = 0.4;
        assert!(Schedule::new(&settings).is_err());
        settings.timestep = f64::NAN;
        assert!(Schedule::new(&settings).is_err());
    }

    #[test]
    fn pacing_uses_simulated_seconds_per_wall_second() {
        let now = Instant::now();
        let pace = Pace {
            origin_time: 2.0,
            wall_start: now,
        };
        assert!((pace.wait(2.04, 2.0, now).as_secs_f64() - 0.02).abs() < 1e-8);
        assert!(
            (pace
                .wait(2.04, 1.6, now + Duration::from_millis(10))
                .as_secs_f64()
                - 0.015)
                .abs()
                < 1e-8
        );
        assert!(pace
            .wait(2.04, 2.0, now + Duration::from_millis(30))
            .is_zero());
    }

    #[test]
    fn paced_deadlines_survive_late_ticks_and_resume_rebases() {
        let now = Instant::now();
        let mut worker = Worker {
            snapshot: Snapshot::default(),
            next: 0,
            pace: None,
            edits: HashMap::new(),
        };
        let mut publisher = Publisher {
            mailbox: Arc::new(Mutex::new(Mailbox::default())),
            last: None,
            pending: false,
            pending_samples: Vec::new(),
            evicted: 0,
            replace: false,
            live: false,
        };
        assert!(worker.pacing_wait(0.0, 1.0, now).is_zero());
        let late = now + Duration::from_millis(108);
        assert!(worker.pacing_wait(0.1, 1.0, late).is_zero());
        assert_eq!(
            worker.pacing_wait(0.2, 1.0, late),
            Duration::from_millis(92)
        );

        assert!(worker.command(Command::Pause, &mut publisher));
        assert!(worker.command(Command::Resume, &mut publisher));
        let resumed = now + Duration::from_secs(10);
        assert!(worker.pacing_wait(0.2, 1.0, resumed).is_zero());
        assert_eq!(
            worker.pacing_wait(0.3, 1.0, resumed),
            Duration::from_millis(100)
        );
    }

    #[test]
    fn live_pause_queues_edit_resume_advances_and_stop_retires_worker() {
        let settings = Settings {
            mode: Mode::Live,
            timestep: 60.0,
            speed: 2.0,
            ..Settings::default()
        };
        let design = divider();
        let mut run = start_run(design.clone(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.latest.is_some());
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 0);
        assert!(run.can_edit_sources());
        assert!(run.queue_source(1, 12.0).is_err());
        assert!(run.queue_source(0, f64::NAN).is_err());
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 0);
        assert!(run.can_edit_sources());
        run.queue_source(0, 20.0).unwrap();
        run.poll();
        let paused = run.snapshot.latest.as_ref().unwrap();
        assert_eq!(
            (
                paused.step,
                paused.circuit.components[0].params.live_dc_source_value()
            ),
            (0, Some(10.0))
        );

        run.resume();
        await_snapshot(&mut run, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 1)
        });
        let resumed = run.snapshot.latest.as_ref().unwrap();
        assert_eq!((resumed.step, resumed.time), (1, 60.0));
        assert_eq!(
            resumed.circuit.components[0].params.live_dc_source_value(),
            Some(20.0)
        );
        assert!((resumed.solution.readings[4].voltage - 10.0).abs() < 1e-10);
        assert_eq!(
            design.components[0].params.live_dc_source_value(),
            Some(10.0)
        );

        let old_mailbox = Arc::clone(&run.mailbox);
        drop(run);
        let mut fresh = start_run(design, &settings).unwrap();
        await_snapshot(&mut fresh, |snapshot| snapshot.latest.is_some());
        let restarted = fresh.snapshot.latest.as_ref().unwrap();
        assert_eq!(
            (
                restarted.step,
                restarted.time,
                restarted.circuit.components[0]
                    .params
                    .live_dc_source_value()
            ),
            (0, 0.0, Some(10.0))
        );
        wait_until(|| Arc::strong_count(&old_mailbox) == 1);
    }

    #[test]
    fn live_dc_current_source_edits_drive_the_next_sample() {
        let circuit =
            persistence::decode(include_str!("../../../examples/current-load.crtm")).unwrap();
        let settings = Settings {
            mode: Mode::Live,
            timestep: 60.0,
            ..Settings::default()
        };
        let mut run = start_run(circuit, &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.latest.is_some());
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        run.queue_source(0, 4e-3).unwrap();
        run.resume();
        await_snapshot(&mut run, |snapshot| {
            snapshot.latest.as_ref().unwrap().step == 1
        });
        let sample = run.snapshot.latest.as_ref().unwrap();
        assert_eq!(
            sample.circuit.components[0].params.live_dc_source_value(),
            Some(4e-3)
        );
        assert!((sample.solution.readings[1].current.unwrap() - 4e-3).abs() < 1e-12);
    }

    #[test]
    fn live_unpaced_history_rolls_without_losing_run_state() {
        let settings = Settings {
            mode: Mode::Live,
            unlimited: true,
            speed: 0.0,
            ..Settings::default()
        };
        let mut run = start_run(divider(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| {
            snapshot
                .history
                .front()
                .is_some_and(|sample| sample.step > 0)
        });
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        let history = &run.snapshot.history;
        assert_eq!(history.len(), HISTORY_LIMIT);
        let first = history.front().unwrap();
        let last = history.back().unwrap();
        assert_eq!(last.step - first.step, HISTORY_LIMIT as u64 - 1);
        let latest = run.snapshot.latest.as_ref().unwrap();
        assert_eq!(latest.step, last.step);
        assert!(Arc::ptr_eq(&latest.solution, &first.solution));
    }

    #[test]
    fn failed_live_solve_keeps_the_last_good_reading() {
        let settings = Settings {
            mode: Mode::Live,
            timestep: 60.0,
            ..Settings::default()
        };
        let mut run = start_run(divider(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.latest.is_some());
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        run.queue_source(0, f64::MAX).unwrap();
        run.resume();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Failed);
        assert_eq!(run.snapshot.failed_time, Some(60.0));
        assert_eq!(run.snapshot.latest.as_ref().unwrap().time, 0.0);
        assert!(!run.snapshot.diagnostics.is_empty());
    }

    fn rc_reference() -> Circuit {
        persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap()
    }

    fn rc_voltage(previous: f64, timestep: f64) -> f64 {
        rc_voltage_with_source(previous, 10.0, timestep)
    }

    fn rc_voltage_with_source(previous: f64, source_volts: f64, timestep: f64) -> f64 {
        let ratio = timestep / (1000.0 * 10e-6);
        (previous + ratio * source_volts) / (1.0 + ratio)
    }

    #[test]
    fn live_transient_pause_freezes_charge_and_resume_continues_it() {
        let settings = Settings {
            mode: Mode::Live,
            timestep: 1e-3,
            speed: 0.005, // 200 ms wall time per integration step.
            ..Settings::default()
        };
        let mut run = start_run(rc_reference(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.latest.is_some());
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        let paused = run.snapshot.latest.clone().unwrap();
        let capacitor_voltage = paused.solution.readings[2].voltage;
        assert!(capacitor_voltage > 0.0);

        thread::sleep(Duration::from_millis(250));
        run.poll();
        assert_eq!(run.snapshot.state, State::Paused);
        let frozen = run.snapshot.latest.as_ref().unwrap();
        assert_eq!((frozen.step, frozen.time), (paused.step, paused.time));
        assert_eq!(frozen.solution.readings[2].voltage, capacitor_voltage);

        run.resume();
        await_snapshot(&mut run, |snapshot| {
            snapshot.latest.as_ref().unwrap().step > paused.step
        });
        let resumed = run
            .snapshot
            .history
            .iter()
            .find(|sample| sample.step == paused.step + 1)
            .unwrap();
        assert_eq!(resumed.time, resumed.step as f64 * settings.timestep);
        assert!(resumed.time > paused.time);
        assert!(
            (resumed.solution.readings[2].voltage
                - rc_voltage(capacitor_voltage, settings.timestep))
            .abs()
                < 1e-12
        );
    }

    #[test]
    fn live_transient_stop_and_restart_restores_zero_initial_charge() {
        let circuit =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let settings = Settings {
            mode: Mode::Live,
            timestep: 1e-3,
            speed: 0.01,
            ..Settings::default()
        };
        let mut run = start_run(circuit.clone(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 2)
        });
        assert!(run.snapshot.latest.as_ref().unwrap().solution.readings[2].voltage > 1.0);
        let old_mailbox = Arc::clone(&run.mailbox);
        drop(run);
        wait_until(|| Arc::strong_count(&old_mailbox) == 1);

        let mut fresh = start_run(circuit, &settings).unwrap();
        await_snapshot(&mut fresh, |snapshot| snapshot.latest.is_some());
        let first = fresh.snapshot.history.front().unwrap();
        assert_eq!((first.step, first.time), (1, 1e-3));
        assert!((first.solution.readings[2].voltage - 10.0 / 11.0).abs() < 1e-12);
    }

    #[test]
    fn live_transient_history_rolls_while_the_clock_and_charge_keep_advancing() {
        let mut circuit = rc_reference();
        // Keep charging measurably throughout a long, unpaced run.
        circuit.components[2].params = ComponentParams::Capacitor { farads: 1.0 };
        let settings = Settings {
            mode: Mode::Live,
            timestep: 0.1e-3,
            unlimited: true,
            ..Settings::default()
        };
        let mut run = start_run(circuit, &settings).unwrap();
        await_snapshot(&mut run, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 1500)
        });
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        let history = &run.snapshot.history;
        assert_eq!(history.len(), 1024);
        assert!(history.front().unwrap().step > 1);
        assert_eq!(
            history.back().unwrap().step,
            run.snapshot.latest.as_ref().unwrap().step
        );
        let ratio = settings.timestep / 1000.0;
        let mut previous: Option<&TraceSample> = None;
        for sample in history {
            assert_eq!(sample.time, sample.step as f64 * settings.timestep);
            let voltage = sample.solution.readings[2].voltage;
            if let Some(prior) = previous {
                assert_eq!(sample.step, prior.step + 1);
                assert!(sample.time > prior.time);
                let prior_voltage = prior.solution.readings[2].voltage;
                assert!(voltage > prior_voltage);
                assert!((voltage - (prior_voltage + ratio * 10.0) / (1.0 + ratio)).abs() < 1e-12);
            }
            previous = Some(sample);
        }
        let first = history.front().unwrap();
        let expected = -10.0 * (-(first.step as f64) * ratio.ln_1p()).exp_m1();
        assert!((first.solution.readings[2].voltage - expected).abs() < 1e-9);
    }

    #[test]
    fn transient_runs_reject_live_edits_even_for_dc_sources() {
        let mut circuit = rc_reference();
        circuit.components[0].params = ComponentParams::Voltage { volts: 10.0 };
        for mode in [Mode::Timed, Mode::Live] {
            let settings = Settings {
                mode,
                ..Settings::default()
            };
            let mut run = start_run(circuit.clone(), &settings).unwrap();
            assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
            assert!(!run.can_edit_sources());
            assert_eq!(
                run.queue_source(0, 5.0).unwrap_err(),
                "Live source edits are not supported during transient runs."
            );
            await_snapshot(&mut run, |snapshot| snapshot.latest.is_some());
            assert_eq!(
                run.snapshot.latest.as_ref().unwrap().solution.readings[0].voltage,
                10.0
            );
        }
    }

    #[test]
    fn timed_transient_rc_samples_the_backward_euler_response() {
        let settings = Settings {
            timestep: 1e-3,
            end: 2.5e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut run = start_run(rc_reference(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        let samples: Vec<_> = run.snapshot.history.iter().collect();
        assert_eq!(
            samples
                .iter()
                .map(|sample| (sample.step, sample.time))
                .collect::<Vec<_>>(),
            [(1, 1e-3), (2, 2e-3), (3, 2.5e-3)]
        );

        let mut expected = 0.0;
        for (sample, timestep) in samples.iter().zip([1e-3, 1e-3, 0.5e-3]) {
            expected = rc_voltage(expected, timestep);
            let source = sample.solution.readings[0];
            let resistor = sample.solution.readings[1];
            let capacitor = sample.solution.readings[2];
            assert_eq!(source.voltage, 10.0);
            assert!((capacitor.voltage - expected).abs() < 1e-12);
            assert!((resistor.voltage - (10.0 - expected)).abs() < 1e-12);
        }

        let latest = run.snapshot.latest.as_ref().unwrap();
        assert_eq!(latest.step, 3);
        assert_eq!(latest.time, 2.5e-3);
        assert!((latest.solution.readings[2].voltage - 2.129_083_038_173_947).abs() < 1e-12);
        assert!(
            (latest.solution.readings[2].current.unwrap() - 0.007870916961826052).abs() < 1e-12
        );
    }

    #[test]
    fn timed_rc_samples_match_the_schedule_source_and_capacitor_recurrence() {
        for (timestep, transition, steps) in [(0.3, 1.0, 4), (0.1, 1.0, 10), (0.1, 0.5, 10)] {
            let mut circuit = rc_reference();
            circuit.components[0].params = ComponentParams::StepVoltage {
                initial_volts: 0.0,
                final_volts: 10.0,
                transition_seconds: transition,
            };
            let settings = Settings {
                timestep,
                end: 1.0,
                save_from: 0.0,
                ..Settings::default()
            };
            let mut state = TransientState::initial(&circuit);
            let mut run = start_run(circuit.clone(), &settings).unwrap();
            await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

            assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
            assert_eq!(run.snapshot.history.len(), steps);
            let config = TransientConfig::new(timestep).unwrap();
            let mut previous_time = 0.0;
            let mut expected_cap = 0.0;
            for (index, sample) in run.snapshot.history.iter().enumerate() {
                let step = index + 1;
                let time = (step as f64 * timestep).min(1.0);
                let source = 10.0 * (time / transition).min(1.0);
                let duration = if step == steps {
                    1.0 - previous_time
                } else {
                    timestep
                };
                expected_cap = rc_voltage_with_source(expected_cap, source, duration);
                assert_eq!((sample.step, sample.time), (step as u64, time));
                let direct = if step == steps {
                    state.step_backward_euler_to(&circuit, 1.0)
                } else {
                    state.step_backward_euler(&circuit, config)
                }
                .unwrap();
                assert_eq!(state.time_seconds, sample.time);
                let readings = &sample.solution.readings;
                assert_eq!(direct.readings[0].voltage, readings[0].voltage);
                assert_eq!(direct.readings[2].voltage, readings[2].voltage);
                if time >= transition {
                    assert_eq!(readings[0].voltage, 10.0);
                } else {
                    assert!((readings[0].voltage - source).abs() < 1e-12);
                }
                assert!((readings[2].voltage - expected_cap).abs() < 1e-12);
                previous_time = time;
            }
            let latest = run.snapshot.latest.as_ref().unwrap();
            assert_eq!((latest.step, latest.time), (steps as u64, 1.0));
            assert!((latest.solution.readings[2].voltage - expected_cap).abs() < 1e-12);
        }
    }

    #[test]
    fn transient_save_window_retains_later_samples_but_integrates_from_zero() {
        let all = Settings {
            timestep: 1e-3,
            end: 2.5e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut all_run = start_run(rc_reference(), &all).unwrap();
        await_snapshot(&mut all_run, |snapshot| snapshot.state == State::Completed);
        let full_readings = &all_run.snapshot.latest.as_ref().unwrap().solution.readings;
        let expected_samples = [(1, 1e-3), (2, 2e-3), (3, 2.5e-3)];

        for (save_from, skipped) in [(1.5e-3, 1), (all.end, 2)] {
            let later = Settings { save_from, ..all };
            let mut run = start_run(rc_reference(), &later).unwrap();
            await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

            assert_eq!(
                run.snapshot
                    .history
                    .iter()
                    .map(|sample| (sample.step, sample.time))
                    .collect::<Vec<_>>(),
                expected_samples[skipped..]
            );
            assert_eq!(run.snapshot.retained_count, (3 - skipped) as u64);
            let last = run.snapshot.latest.as_ref().unwrap();
            assert_eq!((last.step, last.time), (3, all.end));
            assert_eq!(last.solution.readings.len(), full_readings.len());
            for (reading, full) in last.solution.readings.iter().zip(full_readings) {
                assert_eq!(reading.voltage, full.voltage);
                assert_eq!(reading.current, full.current);
                assert_eq!(reading.resistor_power, full.resistor_power);
            }
        }
    }

    #[test]
    fn transient_zero_end_completes_without_inventing_a_sample() {
        let settings = Settings {
            timestep: 1e-3,
            end: 0.0,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut run = start_run(rc_reference(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        assert!(run.snapshot.latest.is_none());
        assert!(run.snapshot.history.is_empty());
        assert_eq!(run.snapshot.retained_count, 0);
        assert!(run.snapshot.diagnostics.is_empty());
        assert_eq!(run.snapshot.failed_time, None);
    }

    #[test]
    fn failed_transient_step_before_save_window_reports_diagnostics_and_attempted_time() {
        let mut circuit = rc_reference();
        circuit.components[2].params = ComponentParams::Capacitor { farads: f64::MAX };
        let settings = Settings {
            timestep: 1e-3,
            end: 2e-3,
            save_from: 2e-3,
            ..Settings::default()
        };
        let mut run = start_run(circuit, &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Failed);

        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        assert_eq!(run.snapshot.failed_time, Some(1e-3));
        assert!(run.snapshot.latest.is_none());
        assert!(run.snapshot.history.is_empty());
        assert!(run
            .snapshot
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("numeric range")));
    }

    #[test]
    fn timed_transient_overloaded_resistor_publishes_and_continues_to_completion() {
        use cirtam_core::diagnostics::{Location, Severity};

        let mut circuit = rc_reference();
        circuit.components[1].params = ComponentParams::Resistor {
            ohms: 1000.0,
            tolerance_percent: None,
            power_watts: Some(0.075),
            actual_ohms: None,
        };

        let first_step = Settings {
            timestep: 1e-3,
            end: 1e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut overloaded = start_run(circuit.clone(), &first_step).unwrap();
        await_snapshot(&mut overloaded, |snapshot| {
            snapshot.state == State::Completed
        });
        assert_eq!(overloaded.snapshot.analysis, AnalysisKind::Transient);
        assert_eq!(overloaded.snapshot.failed_time, None);
        let first_latest = overloaded.snapshot.latest.as_ref().unwrap();
        assert_eq!((first_latest.step, first_latest.time), (1, 1e-3));
        let first_power = first_latest.solution.readings[1].resistor_power.unwrap();
        assert!((first_power - 10.0 / 121.0).abs() < 1e-12);
        assert!(first_power > 0.075);
        assert!(
            overloaded.snapshot.diagnostics.iter().any(|diagnostic| {
                diagnostic.severity == Severity::Serious
                    && diagnostic.location == Some(Location::Component(1))
                    && diagnostic.message.contains("Transient dissipation")
                    && diagnostic.message.contains("exceeds")
            }),
            "{:?}",
            overloaded.snapshot.diagnostics
        );

        let two_steps = Settings {
            timestep: 1e-3,
            end: 2e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut continued = start_run(circuit, &two_steps).unwrap();
        await_snapshot(&mut continued, |snapshot| {
            snapshot.state == State::Completed
        });
        assert_eq!(continued.snapshot.analysis, AnalysisKind::Transient);
        assert_eq!(continued.snapshot.failed_time, None);
        assert_eq!(continued.snapshot.history.len(), 2);
        assert!(
            (continued.snapshot.history[0].solution.readings[1]
                .resistor_power
                .unwrap()
                - 10.0 / 121.0)
                .abs()
                < 1e-12
        );
        let latest = continued.snapshot.latest.as_ref().unwrap();
        assert_eq!((latest.step, latest.time), (2, 2e-3));
        let second_power = latest.solution.readings[1].resistor_power.unwrap();
        let expected_second_cap = rc_voltage(rc_voltage(0.0, 1e-3), 1e-3);
        assert!((latest.solution.readings[2].voltage - expected_second_cap).abs() < 1e-12);
        assert!((second_power - 1000.0 / 14641.0).abs() < 1e-12);
        assert!(second_power < 0.075);
        assert!(
            continued.snapshot.diagnostics.is_empty(),
            "{:?}",
            continued.snapshot.diagnostics
        );
    }

    fn dummy_sample(step: u64, time: f64) -> Sample {
        Sample {
            step,
            time,
            circuit: Arc::new(Circuit::default()),
            solution: Arc::new(Solution {
                readings: Vec::new(),
                diagnostics: Vec::new(),
            }),
        }
    }

    fn mailbox_run(analysis: AnalysisKind) -> (Run, Publisher) {
        let mailbox = Arc::new(Mutex::new(Mailbox::default()));
        let (commands, receiver) = mpsc::channel();
        drop(receiver);
        let run = Run {
            commands,
            mailbox: Arc::clone(&mailbox),
            snapshot: Snapshot {
                analysis,
                ..Snapshot::default()
            },
            mode: Mode::Timed,
            pause_pending: false,
            component_kinds: Vec::new(),
        };
        let publisher = Publisher {
            mailbox,
            last: None,
            pending: false,
            pending_samples: Vec::new(),
            evicted: 0,
            replace: false,
            live: false,
        };
        (run, publisher)
    }

    #[test]
    fn mailbox_batches_published_before_poll_keep_every_sample() {
        let (mut run, mut publisher) = mailbox_run(AnalysisKind::Transient);
        let mut worker = Snapshot {
            analysis: AnalysisKind::Transient,
            ..Snapshot::default()
        };
        for step in 1..=5 {
            let outcome = worker.record(dummy_sample(step, step as f64), true, true, false);
            publisher.track(outcome);
            if step == 3 {
                publisher.publish(&worker);
            }
        }
        publisher.publish(&worker);

        assert!(run.snapshot.history.is_empty());
        run.poll();
        assert_eq!(
            run.snapshot
                .history
                .iter()
                .map(|sample| sample.step)
                .collect::<Vec<_>>(),
            [1, 2, 3, 4, 5]
        );
        assert_eq!(run.snapshot.retained_count, 5);
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 5);
    }

    #[test]
    fn mailbox_batches_across_thinning_compaction_keep_every_retained_sample() {
        let (mut run, mut publisher) = mailbox_run(AnalysisKind::Transient);
        let mut worker = Snapshot {
            analysis: AnalysisKind::Transient,
            ..Snapshot::default()
        };
        let mut publishes = 0;
        for step in 1..=10_000 {
            let is_last = step == 10_000;
            let outcome = worker.record(dummy_sample(step, step as f64), true, true, is_last);
            let compacted = outcome.compacted;
            publisher.track(outcome);
            if is_last {
                worker.state = State::Completed;
            }
            if compacted || step % 500 == 0 || is_last {
                publisher.publish(&worker);
                publishes += 1;
            }
        }

        assert!(publishes > 2);
        assert!(run.snapshot.history.is_empty());
        run.poll();
        assert_eq!(run.snapshot.retained_count, 10_000);
        assert_eq!(run.snapshot.history.len(), 2501);
        let worker_entries: Vec<_> = worker
            .history
            .iter()
            .map(|sample| (sample.step, sample.time))
            .collect();
        let ui_entries: Vec<_> = run
            .snapshot
            .history
            .iter()
            .map(|sample| (sample.step, sample.time))
            .collect();
        assert_eq!(ui_entries, worker_entries);
        assert!(ui_entries.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(ui_entries.first().unwrap().0, 1);
        assert_eq!(ui_entries.last().unwrap().0, 10_000);
    }

    #[test]
    fn mailbox_live_publishes_before_poll_keep_the_rolling_history_correct() {
        let (mut run, mut publisher) = mailbox_run(AnalysisKind::DcOperatingPoint);
        let mut worker = Snapshot::default();
        for step in 0..1000 {
            let outcome = worker.record(dummy_sample(step, step as f64), true, false, false);
            publisher.track(outcome);
        }
        publisher.publish(&worker);
        for step in 1000..3000 {
            let outcome = worker.record(dummy_sample(step, step as f64), true, false, false);
            publisher.track(outcome);
        }
        publisher.publish(&worker);

        assert!(run.snapshot.history.is_empty());
        run.poll();
        assert_eq!(run.snapshot.history.len(), HISTORY_LIMIT);
        assert_eq!(
            run.snapshot.history.front().unwrap().step,
            3000 - HISTORY_LIMIT as u64
        );
        assert_eq!(run.snapshot.history.back().unwrap().step, 2999);
        assert!(run
            .snapshot
            .history
            .iter()
            .map(|sample| sample.step)
            .collect::<Vec<_>>()
            .windows(2)
            .all(|pair| pair[0] + 1 == pair[1]));
    }

    #[test]
    fn mailbox_live_burst_keeps_history_bounded_and_keeps_latest_samples() {
        let (mut run, mut publisher) = mailbox_run(AnalysisKind::DcOperatingPoint);
        let mut worker = Snapshot::default();
        for step in 0..5000 {
            let outcome = worker.record(dummy_sample(step, step as f64), true, false, false);
            publisher.track(outcome);
        }
        publisher.publish(&worker);

        run.poll();
        assert_eq!(run.snapshot.history.len(), HISTORY_LIMIT);
        assert_eq!(run.snapshot.history.front().unwrap().step, 5000 - 1024);
        assert_eq!(run.snapshot.history.back().unwrap().step, 4999);
        assert_eq!(run.snapshot.retained_count, HISTORY_LIMIT as u64);
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 4999);
    }

    #[test]
    fn mailbox_live_bursts_without_polling_stay_bounded() {
        let (mut run, mut publisher) = mailbox_run(AnalysisKind::DcOperatingPoint);
        let mut worker = Snapshot::default();
        let queued = |publisher: &Publisher| -> usize {
            let mailbox = publisher.mailbox.lock().unwrap();
            let in_mailbox: usize = mailbox
                .changes
                .iter()
                .map(|change| match change {
                    HistoryChange::Append { samples, .. } | HistoryChange::Replace(samples) => {
                        samples.len()
                    }
                })
                .sum();
            in_mailbox + publisher.pending_samples.len()
        };
        let mut step = 0;
        for _ in 0..8 {
            for _ in 0..700 {
                let outcome = worker.record(dummy_sample(step, step as f64), true, false, false);
                publisher.track(outcome);
                step += 1;
                assert!(publisher.pending_samples.len() <= HISTORY_LIMIT);
            }
            publisher.publish(&worker);
            assert!(queued(&publisher) <= HISTORY_LIMIT);
        }
        for _ in 0..3000 {
            let outcome = worker.record(dummy_sample(step, step as f64), true, false, false);
            publisher.track(outcome);
            step += 1;
        }
        publisher.publish(&worker);
        {
            let mailbox = publisher.mailbox.lock().unwrap();
            assert_eq!(mailbox.changes.len(), 1);
            assert!(matches!(mailbox.changes[0], HistoryChange::Replace(_)));
        }
        assert!(queued(&publisher) <= HISTORY_LIMIT);

        run.poll();
        let steps: Vec<_> = run.snapshot.history.iter().map(|s| s.step).collect();
        assert_eq!(steps, (step - 1024..step).collect::<Vec<_>>());
    }

    #[test]
    fn timed_history_thins_beyond_the_cap_and_reports_the_retained_total() {
        let settings = Settings {
            timestep: 1.0,
            end: 10_000.0,
            save_from: 2.0,
            ..Settings::default()
        };
        let mut run = start_run(divider(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

        assert_eq!(run.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        assert_eq!(run.snapshot.retained_count, 9_999);
        assert_eq!(run.snapshot.history.len(), 2501);
        assert!(run.snapshot.history.len() <= TIMED_HISTORY_LIMIT);
        let first = run.snapshot.history.front().unwrap();
        let last = run.snapshot.history.back().unwrap();
        assert_eq!((first.step, first.time), (2, 2.0));
        assert_eq!((last.step, last.time), (10_000, 10_000.0));
        assert!(run
            .snapshot
            .history
            .iter()
            .all(|sample| sample.step >= 2 && sample.step <= 10_000));
        assert!(run
            .snapshot
            .history
            .iter()
            .map(|sample| (sample.step, sample.time))
            .collect::<Vec<_>>()
            .windows(2)
            .all(|pair| pair[0].0 < pair[1].0 && pair[0].1 < pair[1].1));
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 10_000);
    }

    #[test]
    fn timed_save_window_at_the_end_retains_only_the_final_sample() {
        let settings = Settings {
            timestep: 1.0,
            end: 10.0,
            save_from: 10.0,
            ..Settings::default()
        };
        let mut run = start_run(divider(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

        let samples: Vec<_> = run
            .snapshot
            .history
            .iter()
            .map(|sample| (sample.step, sample.time))
            .collect();
        assert_eq!(samples, [(10, 10.0)]);
        assert_eq!(run.snapshot.retained_count, 1);
    }

    #[test]
    fn timed_failure_keeps_prior_retained_samples_without_the_failed_step() {
        let settings = Settings {
            timestep: 1.0,
            end: 1e12,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut run = start_run(divider(), &settings).unwrap();
        await_snapshot(&mut run, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 2)
        });
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        let prior_history: Vec<_> = run
            .snapshot
            .history
            .iter()
            .map(|sample| (sample.step, sample.time))
            .collect();
        let prior_retained = run.snapshot.retained_count;
        assert!(prior_history.len() >= 2);

        // Inject a value the Timed UI would reject so the next solved step fails.
        run.commands.send(Command::Source(0, f64::MAX)).unwrap();
        run.resume();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Failed);

        let failed_time = run.snapshot.failed_time.unwrap();
        let failed_step = failed_time as u64;
        assert_eq!(
            run.snapshot
                .history
                .iter()
                .map(|sample| (sample.step, sample.time))
                .collect::<Vec<_>>(),
            prior_history
        );
        assert_eq!(run.snapshot.retained_count, prior_retained);
        assert!(prior_history.iter().all(|&(step, _)| step < failed_step));
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, failed_step - 1);
    }

    #[test]
    fn live_rc_readings_are_identical_with_and_without_pacing() {
        let circuit =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let settings = Settings {
            mode: Mode::Live,
            ..Settings::default()
        };
        assert_eq!(settings.timestep, 1e-3);
        let mut unpaced = start_run(
            circuit.clone(),
            &Settings {
                unlimited: true,
                ..settings
            },
        )
        .unwrap();
        await_snapshot(&mut unpaced, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 10)
        });
        assert_eq!(unpaced.snapshot.state, State::Running);
        assert_eq!(unpaced.snapshot.analysis, AnalysisKind::Transient);
        // The worker may have rolled its history before the first UI poll.
        let reference = unpaced
            .snapshot
            .history
            .iter()
            .find(|sample| sample.step >= 10)
            .unwrap()
            .clone();
        drop(unpaced);

        let mut paced = start_run(circuit, &settings).unwrap();
        await_snapshot(&mut paced, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= reference.step)
        });
        assert_eq!(paced.snapshot.state, State::Running);
        assert_eq!(paced.snapshot.analysis, AnalysisKind::Transient);
        let at_time_constant = &paced.snapshot.history[9];
        assert_eq!((at_time_constant.step, at_time_constant.time), (10, 10e-3));
        let expected = 10.0 * (1.0 - (1.0_f64 / 1.1).powi(10));
        assert!((at_time_constant.solution.readings[2].voltage - expected).abs() < 1e-12);
        let matching = paced
            .snapshot
            .history
            .iter()
            .find(|sample| sample.step == reference.step)
            .unwrap();
        let a = &matching.solution.readings[2];
        let b = &reference.solution.readings[2];
        assert_eq!(matching.time.to_bits(), reference.time.to_bits());
        assert_eq!(a.voltage.to_bits(), b.voltage.to_bits());
        assert_eq!(a.current.unwrap().to_bits(), b.current.unwrap().to_bits());
    }

    #[test]
    fn slow_live_rc_publishes_before_the_next_pacing_deadline() {
        let circuit =
            persistence::decode(include_str!("../../../examples/rc-charge.crtm")).unwrap();
        let settings = Settings {
            mode: Mode::Live,
            speed: 0.005, // 200 ms between integration steps.
            ..Settings::default()
        };
        let started = Instant::now();
        let mut run = start_run(circuit, &settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.latest.is_some());
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 1);
        assert!(started.elapsed() < REFRESH * 4);

        // Resume publishes Running before solving the next step, so its sample
        // has to wait for the refresh deadline while the worker is pacing.
        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        let paused_step = run.snapshot.latest.as_ref().unwrap().step;
        let resumed = Instant::now();
        run.resume();
        await_snapshot(&mut run, |snapshot| {
            snapshot.latest.as_ref().unwrap().step > paused_step
        });
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, paused_step + 1);
        assert!(resumed.elapsed() < REFRESH * 4);
    }

    fn dc_rc_reference() -> Circuit {
        let mut circuit = rc_reference();
        circuit.components[0].params = ComponentParams::Voltage { volts: 10.0 };
        circuit
    }

    #[test]
    fn default_settings_use_auto_and_resolve_circuits_through_core_policy() {
        let settings = Settings::default();
        assert_eq!(settings.analysis, AnalysisPreference::Auto);

        let resistive = divider();
        let cap_rc = dc_rc_reference();
        let step_rc = rc_reference();

        assert_eq!(
            settings.analysis.resolve(&resistive),
            AnalysisKind::DcOperatingPoint
        );
        assert_eq!(settings.analysis.resolve(&cap_rc), AnalysisKind::Transient);
        assert_eq!(settings.analysis.resolve(&step_rc), AnalysisKind::Transient);
        assert_eq!(
            AnalysisPreference::DcOperatingPoint.resolve(&cap_rc),
            AnalysisKind::DcOperatingPoint
        );
        assert_eq!(
            AnalysisPreference::Transient.resolve(&resistive),
            AnalysisKind::Transient
        );
    }

    #[test]
    fn manual_dc_with_capacitor_runs_timed_and_live_with_source_edits() {
        let design = dc_rc_reference();

        // Timed manual DC on RC circuit solves capacitor as ideal open circuit (10 V, 0 A, 0 W).
        let timed_settings = Settings {
            analysis: AnalysisPreference::DcOperatingPoint,
            mode: Mode::Timed,
            timestep: 1e-3,
            end: 2e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut timed = start_run(design.clone(), &timed_settings).unwrap();
        await_snapshot(&mut timed, |snapshot| snapshot.state == State::Completed);
        assert_eq!(timed.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        assert!(timed.snapshot.diagnostics.is_empty());
        assert!(!timed.can_edit_sources());
        let latest = timed.snapshot.latest.as_ref().unwrap();
        assert_eq!((latest.step, latest.time), (2, 2e-3));
        assert!((latest.solution.readings[0].voltage - 10.0).abs() < 1e-12);
        assert!(latest.solution.readings[1].voltage.abs() < 1e-12);
        assert!(latest.solution.readings[1].current.unwrap().abs() < 1e-12);
        assert!((latest.solution.readings[2].voltage - 10.0).abs() < 1e-12);
        assert_eq!(latest.solution.readings[2].current, Some(0.0));
        assert_eq!(latest.solution.readings[2].power(), Some(0.0));

        // Live manual DC on RC circuit allows live DC source editing and retains DC across pause/resume.
        let live_settings = Settings {
            analysis: AnalysisPreference::DcOperatingPoint,
            mode: Mode::Live,
            timestep: 60.0,
            ..Settings::default()
        };
        let mut live = start_run(design.clone(), &live_settings).unwrap();
        await_snapshot(&mut live, |snapshot| snapshot.latest.is_some());
        assert_eq!(live.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        assert!(live.can_edit_sources());
        assert!(
            (live.snapshot.latest.as_ref().unwrap().solution.readings[2].voltage - 10.0).abs()
                < 1e-12
        );

        live.pause();
        await_snapshot(&mut live, |snapshot| snapshot.state == State::Paused);
        assert_eq!(live.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        assert!(live.can_edit_sources());
        live.queue_source(0, 20.0).unwrap();

        live.resume();
        await_snapshot(&mut live, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 1)
        });
        assert_eq!(live.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        let updated = live.snapshot.latest.as_ref().unwrap();
        assert!((updated.solution.readings[2].voltage - 20.0).abs() < 1e-12);
        assert_eq!(updated.solution.readings[2].current, Some(0.0));
        assert_eq!(updated.solution.readings[2].power(), Some(0.0));
        assert_eq!(
            design.components[0].params.live_dc_source_value(),
            Some(10.0)
        );
    }

    #[test]
    fn manual_dc_rejects_step_voltage_without_silent_fallback() {
        let mut constant_step = divider();
        constant_step.components[0].params = ComponentParams::StepVoltage {
            initial_volts: 5.0,
            final_volts: 5.0,
            transition_seconds: 0.0,
        };

        for circuit in [rc_reference(), constant_step] {
            for mode in [Mode::Timed, Mode::Live] {
                let settings = Settings {
                    analysis: AnalysisPreference::DcOperatingPoint,
                    mode,
                    timestep: 1e-3,
                    end: 2e-3,
                    ..Settings::default()
                };
                let mut run = start_run(circuit.clone(), &settings).unwrap();
                await_snapshot(&mut run, |snapshot| snapshot.state == State::Failed);
                assert_eq!(run.snapshot.analysis, AnalysisKind::DcOperatingPoint);
                assert!(run.snapshot.latest.is_none());
                assert!(run.snapshot.history.is_empty());
                assert!(!run.can_edit_sources());
                assert!(
                    run.snapshot.diagnostics.iter().any(|diagnostic| {
                        diagnostic.message.contains("Step voltage sources")
                            && diagnostic.message.contains("Auto or Transient")
                            && diagnostic.message.contains("DC voltage source")
                    }),
                    "{:?}",
                    run.snapshot.diagnostics
                );
            }
        }
    }

    #[test]
    fn manual_transient_runs_purely_resistive_circuits_with_constant_readings() {
        let current_load =
            persistence::decode(include_str!("../../../examples/current-load.crtm")).unwrap();
        for circuit in [divider(), current_load] {
            let expected = solver::solve(&circuit).unwrap();
            let settings = Settings {
                analysis: AnalysisPreference::Transient,
                mode: Mode::Timed,
                timestep: 1e-3,
                end: 2.5e-3,
                save_from: 0.0,
                ..Settings::default()
            };
            let mut run = start_run(circuit.clone(), &settings).unwrap();
            await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);

            assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
            assert!(run.snapshot.diagnostics.is_empty());
            assert!(!run.can_edit_sources());
            assert_eq!(
                run.snapshot
                    .history
                    .iter()
                    .map(|sample| (sample.step, sample.time))
                    .collect::<Vec<_>>(),
                [(1, 1e-3), (2, 2e-3), (3, 2.5e-3)]
            );
            for sample in &run.snapshot.history {
                for (actual, dc) in sample.solution.readings.iter().zip(&expected.readings) {
                    assert!((actual.voltage - dc.voltage).abs() < 1e-12);
                    match (actual.current, dc.current) {
                        (Some(a), Some(b)) => assert!((a - b).abs() < 1e-12),
                        (None, None) => {}
                        other => panic!("mismatched current: {other:?}"),
                    }
                    match (actual.power(), dc.power()) {
                        (Some(a), Some(b)) => assert!((a - b).abs() < 1e-12),
                        (None, None) => {}
                        other => panic!("mismatched power: {other:?}"),
                    }
                }
            }

            // Timed zero-end resistive transient completes without inventing a t = 0 sample.
            let zero_end = Settings {
                end: 0.0,
                save_from: 0.0,
                ..settings
            };
            let mut empty_run = start_run(circuit, &zero_end).unwrap();
            await_snapshot(&mut empty_run, |snapshot| {
                snapshot.state == State::Completed
            });
            assert_eq!(empty_run.snapshot.analysis, AnalysisKind::Transient);
            assert!(empty_run.snapshot.latest.is_none());
            assert!(empty_run.snapshot.history.is_empty());
        }
    }

    #[test]
    fn live_manual_transient_on_resistive_circuit_preserves_analysis_and_blocks_source_edits() {
        let circuit = divider();
        let expected = solver::solve(&circuit).unwrap();
        let mut settings = Settings {
            analysis: AnalysisPreference::Transient,
            mode: Mode::Live,
            timestep: 1e-3,
            unlimited: true,
            ..Settings::default()
        };
        let mut run = start_run(circuit, &settings).unwrap();
        // Changing external Settings after Run::start must not alter the active run's analysis.
        settings.analysis = AnalysisPreference::DcOperatingPoint;
        assert_eq!(settings.analysis, AnalysisPreference::DcOperatingPoint);

        await_snapshot(&mut run, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 3)
        });
        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        assert!(!run.can_edit_sources());
        assert_eq!(
            run.queue_source(0, 20.0).unwrap_err(),
            "Live source edits are not supported during transient runs."
        );

        run.pause();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Paused);
        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        assert!(!run.can_edit_sources());
        let paused_step = run.snapshot.latest.as_ref().unwrap().step;
        let paused_time = run.snapshot.latest.as_ref().unwrap().time;

        run.resume();
        await_snapshot(&mut run, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step > paused_step)
        });
        assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
        assert!(!run.can_edit_sources());
        let latest = run.snapshot.latest.as_ref().unwrap();
        assert!(latest.time > paused_time);
        assert!((latest.solution.readings[4].voltage - expected.readings[4].voltage).abs() < 1e-12);
        assert!(
            (latest.solution.readings[3].current.unwrap() - expected.readings[3].current.unwrap())
                .abs()
                < 1e-12
        );
    }

    fn series_capacitors_floating_midpoint() -> Circuit {
        use cirtam_core::circuit::{Component, Point, Wire};
        use cirtam_core::topology::Connections;

        let mut source = Component::new(Kind::Voltage, Point(-6, 0));
        source.rotation = 1;
        source.params = ComponentParams::Voltage { volts: 10.0 };
        let mut c1 = Component::new(Kind::Capacitor, Point(0, -2));
        c1.params = ComponentParams::Capacitor { farads: 10e-6 };
        let mut c2 = Component::new(Kind::Capacitor, Point(6, 0));
        c2.rotation = 1;
        c2.params = ComponentParams::Capacitor { farads: 10e-6 };
        let mut ground = Component::new(Kind::Ground, Point(0, 6));
        ground.rotation = 1;

        Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
                wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
                ..Default::default()
            },
            components: vec![source, c1, c2, ground],
            wires: vec![
                Wire(Point(-6, -2), Point(-2, -2)),
                Wire(Point(2, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        }
    }

    #[test]
    fn default_settings_use_zero_transient_initialization() {
        let settings = Settings::default();
        assert_eq!(settings.transient_init, TransientInitialization::Zero);
    }

    #[test]
    fn transient_dc_init_applies_consistently_to_timed_and_live_runs_with_pause_resume_and_history()
    {
        // 1. Constant 10 V RC: Zero init charges from 0 V; DC init holds 10 V, 0 A in Timed (with save window) & Live.
        let constant_rc = dc_rc_reference();
        let zero_settings = Settings {
            mode: Mode::Timed,
            timestep: 1e-3,
            end: 2.5e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut zero_run = start_run(constant_rc.clone(), &zero_settings).unwrap();
        await_snapshot(&mut zero_run, |snapshot| snapshot.state == State::Completed);
        assert!(
            (zero_run.snapshot.history[0].solution.readings[2].voltage - 10.0 / 11.0).abs() < 1e-12
        );

        for save_from in [0.0, 1.5e-3] {
            let dc_timed = Settings {
                transient_init: TransientInitialization::DcOperatingPoint,
                save_from,
                ..zero_settings
            };
            let mut run = start_run(constant_rc.clone(), &dc_timed).unwrap();
            await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);
            assert_eq!(run.snapshot.analysis, AnalysisKind::Transient);
            assert!(run.snapshot.diagnostics.is_empty());
            assert_eq!(
                run.snapshot.history.len(),
                if save_from == 0.0 { 3 } else { 2 }
            );
            for sample in &run.snapshot.history {
                assert!((sample.solution.readings[2].voltage - 10.0).abs() < 1e-12);
                assert!(sample.solution.readings[2].current.unwrap().abs() < 1e-12);
            }
        }

        // 2. Step 10 -> 0 V discharge: exact Backward Euler recurrence in Timed (with shortened final step) & Live.
        let mut discharge = rc_reference();
        discharge.components[0].params = ComponentParams::StepVoltage {
            initial_volts: 10.0,
            final_volts: 0.0,
            transition_seconds: 0.0,
        };
        let timed_discharge = Settings {
            transient_init: TransientInitialization::DcOperatingPoint,
            mode: Mode::Timed,
            timestep: 1e-3,
            end: 2.5e-3,
            save_from: 0.0,
            ..Settings::default()
        };
        let mut run = start_run(discharge.clone(), &timed_discharge).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);
        let expected_v = [100.0 / 11.0, 1000.0 / 121.0, (1000.0 / 121.0) / 1.05];
        assert_eq!(run.snapshot.history.len(), 3);
        for (sample, expected) in run.snapshot.history.iter().zip(expected_v) {
            assert!((sample.solution.readings[2].voltage - expected).abs() < 1e-12);
            assert!(sample.solution.readings[2].current.unwrap() < 0.0);
        }

        // Live discharge with pause/resume and external Settings mutation after start.
        let mut live_settings = Settings {
            transient_init: TransientInitialization::DcOperatingPoint,
            mode: Mode::Live,
            timestep: 1e-3,
            speed: 0.02,
            ..Settings::default()
        };
        let mut live = start_run(discharge, &live_settings).unwrap();
        live_settings.transient_init = TransientInitialization::Zero;
        assert_eq!(live_settings.transient_init, TransientInitialization::Zero);

        await_snapshot(&mut live, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step >= 2)
        });
        live.pause();
        await_snapshot(&mut live, |snapshot| snapshot.state == State::Paused);
        let paused_step = live.snapshot.latest.as_ref().unwrap().step;
        let paused_v = live.snapshot.latest.as_ref().unwrap().solution.readings[2].voltage;
        let q: f64 = 10.0 / 11.0;
        assert!((paused_v - 10.0 * q.powi(paused_step as i32)).abs() < 1e-12);

        live.resume();
        await_snapshot(&mut live, |snapshot| {
            snapshot
                .latest
                .as_ref()
                .is_some_and(|sample| sample.step > paused_step)
        });
        let resumed = live.snapshot.latest.as_ref().unwrap();
        assert!(
            (resumed.solution.readings[2].voltage - 10.0 * q.powi(resumed.step as i32)).abs()
                < 1e-12
        );
        assert!(resumed.solution.readings[2].voltage < paused_v);
        assert!(!live.snapshot.history.is_empty());

        // 3. Step 5 -> 10 V bias in Timed DC init.
        let mut step_5_to_10 = rc_reference();
        step_5_to_10.components[0].params = ComponentParams::StepVoltage {
            initial_volts: 5.0,
            final_volts: 10.0,
            transition_seconds: 0.0,
        };
        let mut biased = start_run(step_5_to_10, &timed_discharge).unwrap();
        await_snapshot(&mut biased, |snapshot| snapshot.state == State::Completed);
        assert!(
            (biased.snapshot.history[0].solution.readings[2].voltage - 60.0 / 11.0).abs() < 1e-12
        );
        assert!(
            (biased.snapshot.history[1].solution.readings[2].voltage - 710.0 / 121.0).abs() < 1e-12
        );
    }

    #[test]
    fn failed_dc_initialization_rejects_before_starting_timed_live_and_zero_end_runs() {
        use cirtam_core::diagnostics::{Location, Severity};

        let floating = series_capacitors_floating_midpoint();
        for (mode, end) in [(Mode::Timed, 2e-3), (Mode::Timed, 0.0), (Mode::Live, 1.0)] {
            let settings = Settings {
                transient_init: TransientInitialization::DcOperatingPoint,
                mode,
                timestep: 1e-3,
                end,
                ..Settings::default()
            };
            let error = match start_run(floating.clone(), &settings) {
                Ok(_) => panic!("floating DC circuit must fail before starting a run"),
                Err(error) => error,
            };
            let StartError::Initialization(diagnostics) = error else {
                panic!("expected initialization error, got {error:?}");
            };
            assert!(
                diagnostics.iter().any(|d| {
                    d.severity == Severity::Serious
                        && d.location == Some(Location::Component(1))
                        && d.message.contains("floating")
                }),
                "{diagnostics:?}"
            );
            assert!(
                diagnostics.iter().any(|d| {
                    d.severity == Severity::Serious
                        && d.location == Some(Location::Wire(1))
                        && d.message.contains("floating")
                }),
                "{diagnostics:?}"
            );
        }

        // The same circuit starts and completes normally with Start at zero.
        let zero_settings = Settings {
            transient_init: TransientInitialization::Zero,
            mode: Mode::Timed,
            timestep: 1e-3,
            end: 1e-3,
            ..Settings::default()
        };
        let mut run = start_run(floating, &zero_settings).unwrap();
        await_snapshot(&mut run, |snapshot| snapshot.state == State::Completed);
        assert!(
            (run.snapshot.latest.as_ref().unwrap().solution.readings[1].voltage - 5.0).abs()
                < 1e-12
        );
    }

    fn series_rl_circuit(
        source_params: ComponentParams,
        ohms: f64,
        inductor_params: ComponentParams,
    ) -> Circuit {
        use cirtam_core::circuit::{Component, Point, Wire};
        use cirtam_core::topology::Connections;

        let mut source = Component::new(Kind::Voltage, Point(-6, 0));
        source.rotation = 1;
        source.params = source_params;
        let mut resistor = Component::new(Kind::Resistor, Point(0, -2));
        resistor.params = ComponentParams::Resistor {
            ohms,
            tolerance_percent: None,
            power_watts: None,
            actual_ohms: None,
        };
        let mut inductor = Component::new(Kind::Inductor, Point(6, 0));
        inductor.rotation = 1;
        inductor.label = "L1".into();
        inductor.params = inductor_params;
        let mut ground = Component::new(Kind::Ground, Point(0, 6));
        ground.rotation = 1;
        Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4, 5], vec![6]],
                wires: vec![[0, 2], [3, 4], [1, 6], [6, 5]],
                ..Default::default()
            },
            components: vec![source, resistor, inductor, ground],
            wires: vec![
                Wire(Point(-6, -2), Point(-2, -2)),
                Wire(Point(2, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        }
    }

    #[test]
    fn inductor_runner_covers_auto_manual_dc_live_edits_discharge_thinning_and_impulses() {
        use cirtam_core::circuit::{Component, Point, Wire};
        use cirtam_core::diagnostics::{Location, Severity};
        use cirtam_core::topology::Connections;

        // 1. Auto resolves RL circuit to Transient; Live transient rejects source edits.
        let rl_b = series_rl_circuit(
            ComponentParams::Voltage { volts: 10.0 },
            100.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: Some(25.0),
                rated_amperes: None,
            },
        );
        assert_eq!(
            AnalysisPreference::Auto.resolve(&rl_b),
            AnalysisKind::Transient
        );

        let live_transient_settings = Settings {
            mode: Mode::Live,
            timestep: 10e-6,
            unlimited: true,
            ..Settings::default()
        };
        let mut live_t = start_run(rl_b.clone(), &live_transient_settings).unwrap();
        assert_eq!(live_t.snapshot.analysis, AnalysisKind::Transient);
        assert!(!live_t.can_edit_sources());
        assert!(live_t.queue_source(0, 20.0).is_err());
        await_snapshot(&mut live_t, |s| s.latest.is_some());
        drop(live_t);

        // 2. Manual Live DC on non-ideal RL supports run-local source editing (10 V -> 20 V).
        let live_dc_settings = Settings {
            analysis: AnalysisPreference::DcOperatingPoint,
            mode: Mode::Live,
            timestep: 1e-3,
            unlimited: true,
            ..Settings::default()
        };
        let mut live_dc = start_run(rl_b.clone(), &live_dc_settings).unwrap();
        assert_eq!(live_dc.snapshot.analysis, AnalysisKind::DcOperatingPoint);
        assert!(live_dc.can_edit_sources());
        await_snapshot(&mut live_dc, |s| {
            s.latest.as_ref().is_some_and(|sample| {
                (sample.solution.readings[2].current.unwrap() - 0.08).abs() < 1e-12
            })
        });
        live_dc.queue_source(0, 20.0).unwrap();
        await_snapshot(&mut live_dc, |s| {
            s.latest.as_ref().is_some_and(|sample| {
                (sample.solution.readings[2].current.unwrap() - 0.16).abs() < 1e-12
            })
        });
        let updated = live_dc.snapshot.latest.as_ref().unwrap().solution.readings[2];
        assert!((updated.voltage - 4.0).abs() < 1e-12);
        assert!((updated.inductor_winding_power.unwrap() - 0.64).abs() < 1e-12);
        drop(live_dc);

        // 3. Reference Circuit C discharge with shortened final step and late save window:
        //    save_from controls retention only while inductor history stays identical.
        let rl_c = series_rl_circuit(
            ComponentParams::StepVoltage {
                initial_volts: 10.0,
                final_volts: 0.0,
                transition_seconds: 0.0,
            },
            100.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: None,
                rated_amperes: None,
            },
        );
        let run_window = |save_from: f64| {
            let settings = Settings {
                transient_init: TransientInitialization::DcOperatingPoint,
                mode: Mode::Timed,
                timestep: 10e-6,
                end: 25e-6,
                save_from,
                ..Settings::default()
            };
            let mut run = start_run(rl_c.clone(), &settings).unwrap();
            await_snapshot(&mut run, |s| s.state == State::Completed);
            run.snapshot.clone()
        };
        let full = run_window(0.0);
        let late = run_window(15e-6);
        assert_eq!(full.history.len(), 3);
        assert_eq!(late.history.len(), 2);
        assert!((full.history[0].solution.readings[2].current.unwrap() - 1.0 / 11.0).abs() < 1e-12);
        assert!((full.history[0].solution.readings[2].voltage + 100.0 / 11.0).abs() < 1e-12);
        assert_eq!(
            full.latest.as_ref().unwrap().solution.readings[2].current,
            late.latest.as_ref().unwrap().solution.readings[2].current
        );
        assert_eq!(
            full.latest.as_ref().unwrap().solution.readings[2].inductor_energy,
            late.latest.as_ref().unwrap().solution.readings[2].inductor_energy
        );

        // 4. Live RL discharge pause and resume preserves inductor current continuity.
        let live_discharge = Settings {
            transient_init: TransientInitialization::DcOperatingPoint,
            mode: Mode::Live,
            timestep: 10e-6,
            speed: 1e-4,
            ..Settings::default()
        };
        let mut live = start_run(rl_c.clone(), &live_discharge).unwrap();
        await_snapshot(&mut live, |s| s.latest.is_some());
        live.pause();
        await_snapshot(&mut live, |s| s.state == State::Paused);
        let paused = live.snapshot.latest.as_ref().unwrap().clone();
        let paused_i = paused.solution.readings[2].current.unwrap();
        live.resume();
        await_snapshot(&mut live, |s| {
            s.latest
                .as_ref()
                .is_some_and(|sample| sample.step > paused.step)
        });
        let resumed = live.snapshot.latest.as_ref().unwrap();
        let expected_resumed = 0.1 * (10.0_f64 / 11.0).powi(resumed.step as i32);
        assert!((resumed.solution.readings[2].current.unwrap() - expected_resumed).abs() < 1e-12);
        assert!(resumed.solution.readings[2].current.unwrap() < paused_i);
        drop(live);

        // 5. Timed RL thinning beyond 4,096 samples keeps cap and final step intact.
        let thin_settings = Settings {
            mode: Mode::Timed,
            timestep: 1e-6,
            end: 5e-3,
            ..Settings::default()
        };
        let mut thin = start_run(rl_b.clone(), &thin_settings).unwrap();
        await_snapshot(&mut thin, |s| s.state == State::Completed);
        assert_eq!(thin.snapshot.retained_count, 5000);
        assert!(thin.snapshot.history.len() <= TIMED_HISTORY_LIMIT);
        assert_eq!(thin.snapshot.history.back().unwrap().step, 5000);

        // 6. Parallel ideal inductors reject DC init cleanly with StartError::Initialization.
        let mut parallel_ideal = series_rl_circuit(
            ComponentParams::Voltage { volts: 10.0 },
            100.0,
            ComponentParams::Inductor {
                henries: 0.01,
                winding_ohms: None,
                rated_amperes: None,
            },
        );
        let mut l2 = Component::new(Kind::Inductor, Point(12, 0));
        l2.rotation = 1;
        parallel_ideal.components.push(l2);
        parallel_ideal.connections.terminals.push(vec![7, 8]);
        parallel_ideal.wires.push(Wire(Point(6, -2), Point(12, -2)));
        parallel_ideal.wires.push(Wire(Point(6, 2), Point(12, 2)));
        parallel_ideal.connections.wires.push([4, 7]);
        parallel_ideal.connections.wires.push([5, 8]);
        let bad_init = Settings {
            transient_init: TransientInitialization::DcOperatingPoint,
            mode: Mode::Timed,
            timestep: 10e-6,
            end: 50e-6,
            ..Settings::default()
        };
        let diags = match start_run(parallel_ideal, &bad_init) {
            Ok(_) => panic!("parallel ideal inductors must fail DC initialization"),
            Err(StartError::Initialization(diags)) => diags,
            Err(other) => panic!("expected initialization error, got {other:?}"),
        };
        assert!(diags.iter().any(|d| d.severity == Severity::Serious));

        // 7. Mixed capacitor + inductor circuit solves cleanly under DC init.
        let mut mixed = rl_b;
        let mut cap = Component::new(Kind::Capacitor, Point(12, 0));
        cap.rotation = 1;
        cap.params = ComponentParams::Capacitor { farads: 1e-6 };
        mixed.components.push(cap);
        mixed.connections.terminals.push(vec![7, 8]);
        mixed.wires.push(Wire(Point(6, -2), Point(12, -2)));
        mixed.wires.push(Wire(Point(6, 2), Point(12, 2)));
        mixed.connections.wires.push([4, 7]);
        mixed.connections.wires.push([5, 8]);
        let mixed_settings = Settings {
            transient_init: TransientInitialization::DcOperatingPoint,
            mode: Mode::Timed,
            timestep: 10e-6,
            end: 30e-6,
            ..Settings::default()
        };
        let mut mixed_run = start_run(mixed, &mixed_settings).unwrap();
        await_snapshot(&mut mixed_run, |s| s.state == State::Completed);
        let m_latest = mixed_run.snapshot.latest.as_ref().unwrap();
        assert!((m_latest.solution.readings[2].current.unwrap() - 0.08).abs() < 1e-12);
        assert!((m_latest.solution.readings[4].voltage - 2.0).abs() < 1e-12);

        // 8. Run-retained impulse warning (I-L cutset under Start at zero) survives multi-step Timed run.
        let mut isrc = Component::new(Kind::Current, Point(-6, 0));
        isrc.rotation = 3;
        isrc.params = ComponentParams::Current { amperes: 2.0 };
        let mut ind = Component::new(Kind::Inductor, Point(6, 0));
        ind.rotation = 1;
        let mut gnd = Component::new(Kind::Ground, Point(0, 6));
        gnd.rotation = 1;
        let il_cutset = Circuit {
            connections: Connections {
                terminals: vec![vec![0, 1], vec![2, 3], vec![4]],
                wires: vec![[1, 2], [0, 4], [4, 3]],
                ..Default::default()
            },
            components: vec![isrc, ind, gnd],
            wires: vec![
                Wire(Point(-6, -2), Point(6, -2)),
                Wire(Point(-6, 2), Point(0, 4)),
                Wire(Point(0, 4), Point(6, 2)),
            ],
        };
        let impulse_settings = Settings {
            transient_init: TransientInitialization::Zero,
            mode: Mode::Timed,
            timestep: 1e-3,
            end: 5e-3,
            ..Settings::default()
        };
        let mut imp = start_run(il_cutset, &impulse_settings).unwrap();
        await_snapshot(&mut imp, |s| s.state == State::Completed);
        let warnings: Vec<_> = imp
            .snapshot
            .diagnostics
            .iter()
            .filter(|d| {
                d.severity == Severity::Warning
                    && d.location == Some(Location::Component(1))
                    && d.message.contains("cutset")
                    && d.message.contains("timestep")
            })
            .collect();
        assert_eq!(warnings.len(), 1, "{:?}", imp.snapshot.diagnostics);
    }

    #[test]
    fn rl_timed_failure_after_prior_steps_preserves_samples_and_reports_failed_time() {
        use cirtam_core::diagnostics::Severity;

        // Step 1 (t = 1 s) succeeds with i = 1.5 A; step 2 (t = 2 s) has finite history
        // voltage (0.8e308 * 1.5 = 1.2e308 V) and succeeds with i = 3.0 A; step 3 (t = 3 s)
        // overflows history voltage (0.8e308 * 3.0 = 2.4e308 > f64::MAX) and fails cleanly,
        // retaining steps 1 and 2 intact without recording a failed sample.
        let extreme_rl = series_rl_circuit(
            ComponentParams::Voltage { volts: 1.2e308 },
            1.0,
            ComponentParams::Inductor {
                henries: 0.8e308,
                winding_ohms: None,
                rated_amperes: None,
            },
        );
        let settings = Settings {
            mode: Mode::Timed,
            timestep: 1.0,
            end: 5.0,
            ..Settings::default()
        };
        let mut run = start_run(extreme_rl, &settings).unwrap();
        await_snapshot(&mut run, |s| s.state == State::Failed);
        assert_eq!(run.snapshot.failed_time, Some(3.0));
        assert_eq!(run.snapshot.history.len(), 2);
        assert_eq!(run.snapshot.history[0].step, 1);
        assert_eq!(run.snapshot.history[1].step, 2);
        assert_eq!(run.snapshot.latest.as_ref().unwrap().step, 2);
        assert!(
            (run.snapshot.history[0].solution.readings[2]
                .current
                .unwrap()
                - 1.5)
                .abs()
                < 1e-12
        );
        assert!(
            (run.snapshot.latest.as_ref().unwrap().solution.readings[2]
                .current
                .unwrap()
                - 3.0)
                .abs()
                < 1e-12
        );
        assert!(run
            .snapshot
            .diagnostics
            .iter()
            .any(|d| d.severity == Severity::Serious));
    }
}

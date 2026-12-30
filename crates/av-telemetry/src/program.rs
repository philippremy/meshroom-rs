//! The reporting program's side: one thread that samples resource use, writes the statistics
//! file, and sends progress, samples and logs to the watcher. `av-cli` starts it; the
//! program's `main` finishes it.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

use crate::protocol::{Command, Interval, Level, Machine, PROTOCOL, Report, Task};
use crate::sample::{Sampler, now};
use crate::statistics::StatisticsFile;
use crate::{INTERVAL_VARIABLE, STATISTICS_VARIABLE, TELEMETRY_VARIABLE};

/// How often progress is sent, at most.
const PROGRESS_PERIOD: Duration = Duration::from_millis(250);
/// How long a write to the watcher may take before it is given up.
const WRITE_TIMEOUT: Duration = Duration::from_secs(1);

enum Message {
    Log {
        time: f64,
        level: Level,
        message: String,
    },
    Command(Command),
    Finish,
}

struct Running {
    sender: SyncSender<Message>,
    thread: JoinHandle<()>,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

/// Where to report to: the watcher's address and the token it gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Endpoint {
    pub address: SocketAddr,
    pub token: String,
}

impl Endpoint {
    /// `address/token`, as in [`TELEMETRY_VARIABLE`].
    pub fn parse(text: &str) -> Option<Self> {
        let (address, token) = text.trim().split_once('/')?;
        Some(Self {
            address: address.parse().ok()?,
            token: token.to_owned(),
        })
    }
}

impl std::fmt::Display for Endpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.address, self.token)
    }
}

/// What to report, from the environment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub endpoint: Option<Endpoint>,
    pub statistics: Option<PathBuf>,
    pub interval: Interval,
}

impl Settings {
    pub fn from_environment() -> Self {
        let text = |name| std::env::var(name).ok().filter(|v| !v.trim().is_empty());
        Self {
            endpoint: text(TELEMETRY_VARIABLE).and_then(|v| Endpoint::parse(&v)),
            statistics: text(STATISTICS_VARIABLE).map(PathBuf::from),
            interval: text(INTERVAL_VARIABLE)
                .and_then(|v| Interval::parse(&v))
                .unwrap_or_default(),
        }
    }
}

/// Starts reporting as the environment asks, if it asks for anything. Gives the layer that
/// sends log records, when there is a watcher to send them to.
pub fn start(program: &str) -> Option<LogLayer> {
    start_with(program, Settings::from_environment())
}

/// [`start`], with the settings given.
pub fn start_with(program: &str, settings: Settings) -> Option<LogLayer> {
    if settings.endpoint.is_none() && settings.statistics.is_none() {
        return None;
    }
    let mut running = RUNNING.lock().ok()?;
    if running.is_some() {
        return None;
    }
    let (sender, receiver) = mpsc::sync_channel(4096);
    let program = program.to_owned();
    let watched = settings.endpoint.is_some();
    let commands = sender.clone();
    let thread = thread::Builder::new()
        .name("telemetry".into())
        .spawn(move || report(&program, settings, &receiver, commands))
        .ok()?;
    *running = Some(Running {
        sender: sender.clone(),
        thread,
    });
    watched.then_some(LogLayer { sender })
}

/// Takes a last sample, writes the statistics file and sends what is left; for the end of
/// the program. Nothing happens if reporting was not started.
pub fn finish() {
    let running = RUNNING.lock().ok().and_then(|mut r| r.take());
    if let Some(running) = running {
        let _ = running.sender.send(Message::Finish);
        let _ = running.thread.join();
    }
}

/// The connection to the watcher.
struct Connection {
    stream: TcpStream,
}

impl Connection {
    fn open(
        endpoint: &Endpoint,
        program: &str,
        machine: &Machine,
        commands: SyncSender<Message>,
    ) -> Option<Self> {
        let stream = TcpStream::connect_timeout(&endpoint.address, Duration::from_secs(1)).ok()?;
        stream.set_write_timeout(Some(WRITE_TIMEOUT)).ok()?;
        let _ = stream.set_nodelay(true);
        let reader = stream.try_clone().ok()?;
        thread::Builder::new()
            .name("telemetry commands".into())
            .spawn(move || {
                for line in BufReader::new(reader).lines() {
                    let Ok(line) = line else { break };
                    if let Ok(command) = serde_json::from_str::<Command>(&line)
                        && commands.send(Message::Command(command)).is_err()
                    {
                        break;
                    }
                }
            })
            .ok()?;
        let mut connection = Self { stream };
        connection
            .send(&Report::Hello {
                protocol: PROTOCOL,
                token: endpoint.token.clone(),
                program: program.to_owned(),
                pid: std::process::id(),
                machine: machine.clone(),
            })
            .then_some(connection)
    }

    /// Whether it went through.
    fn send(&mut self, report: &Report) -> bool {
        let Ok(mut line) = serde_json::to_vec(report) else {
            return true;
        };
        line.push(b'\n');
        self.stream.write_all(&line).is_ok()
    }
}

impl Drop for Connection {
    /// Closes it for the thread reading commands too, which holds a clone of the socket.
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

/// Sends to the watcher, and forgets it once a send fails: the program goes on unwatched.
fn send(connection: &mut Option<Connection>, report: &Report) {
    if let Some(open) = connection
        && !open.send(report)
    {
        *connection = None;
    }
}

fn report(
    program: &str,
    settings: Settings,
    receiver: &Receiver<Message>,
    commands: SyncSender<Message>,
) {
    let mut sampler = Sampler::of_this_process();
    let machine = sampler.machine();
    let started = now();
    let mut interval = settings.interval;
    let mut file = settings.statistics.map(|path| {
        let mut file = StatisticsFile::new(path, machine.clone(), started);
        file.set_interval(interval);
        file
    });
    let mut connection = settings
        .endpoint
        .as_ref()
        .and_then(|endpoint| Connection::open(endpoint, program, &machine, commands));
    let period = |interval: Interval, file: &Option<StatisticsFile>| match interval {
        Interval::Auto => Duration::from_secs_f64(file.as_ref().map_or(1.0, |f| f.interval())),
        Interval::Every(every) => every,
    };
    // The first sample measures CPU use since the sampler started.
    let mut next_sample = Instant::now() + Interval::SHORTEST;
    let mut next_progress = Instant::now();
    let mut last_progress: Option<Task> = None;
    loop {
        let wake = match connection {
            Some(_) => next_sample.min(next_progress),
            None => next_sample,
        };
        let finishing = match receiver.recv_timeout(wake.saturating_duration_since(Instant::now()))
        {
            Ok(Message::Log {
                time,
                level,
                message,
            }) => {
                send(
                    &mut connection,
                    &Report::Log {
                        time,
                        level,
                        message,
                    },
                );
                false
            }
            Ok(Message::Command(Command::Interval { interval: asked })) => {
                interval = asked;
                if let Some(file) = &mut file {
                    file.set_interval(asked);
                }
                next_sample = Instant::now() + period(interval, &file).min(Duration::from_secs(1));
                false
            }
            Ok(Message::Finish) | Err(RecvTimeoutError::Disconnected) => true,
            Err(RecvTimeoutError::Timeout) => false,
        };
        let now_instant = Instant::now();
        if connection.is_some() && (finishing || now_instant >= next_progress) {
            let task = Task::from(&av_system::progress::root().snapshot());
            if last_progress.as_ref() != Some(&task) {
                send(&mut connection, &Report::Progress { task: task.clone() });
                last_progress = Some(task);
            }
            next_progress = now_instant + PROGRESS_PERIOD;
        }
        if finishing || now_instant >= next_sample {
            let sample = sampler.sample();
            if let Some(file) = &mut file
                && (file.push(&sample) || finishing)
            {
                file.set_progress(Task::from(&av_system::progress::root().snapshot()));
                let _ = file.write(now());
            }
            send(&mut connection, &Report::Sample { sample });
            next_sample = now_instant + period(interval, &file);
        }
        if finishing {
            return;
        }
    }
}

/// Sends the program's log records to the watcher, besides wherever else they go.
pub struct LogLayer {
    sender: SyncSender<Message>,
}

impl<S: Subscriber> Layer<S> for LogLayer {
    fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
        let mut text = Text::default();
        event.record(&mut text);
        // A watcher too slow to keep up loses records rather than slowing the program.
        let _ = self.sender.try_send(Message::Log {
            time: now(),
            level: (*event.metadata().level()).into(),
            message: text.0,
        });
    }
}

/// A record's message, then its other fields as `name=value`, as the console shows them.
#[derive(Default)]
struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.0.insert_str(0, &format!("{value:?}"));
        } else {
            self.0.push_str(&format!(" {}={value:?}", field.name()));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.0.insert_str(0, value);
        } else {
            self.0.push_str(&format!(" {}={value}", field.name()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_an_address_and_a_token() {
        let endpoint = Endpoint::parse("127.0.0.1:4000/abc-1").unwrap();
        assert_eq!(endpoint.address.port(), 4000);
        assert_eq!(endpoint.token, "abc-1");
        assert_eq!(endpoint.to_string(), "127.0.0.1:4000/abc-1");
        assert_eq!(Endpoint::parse("127.0.0.1:4000"), None);
        assert_eq!(Endpoint::parse("somewhere/abc"), None);
    }

    #[test]
    fn nothing_asked_starts_nothing() {
        assert!(start_with("p", Settings::default()).is_none());
        assert!(RUNNING.lock().unwrap().is_none());
    }
}

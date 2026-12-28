//! The watcher's side: a socket on the loopback interface that the programs it starts report
//! to, each under the token it was given, and what each has reported.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::program::Endpoint;
use crate::protocol::{Command, Interval, Level, Machine, PROTOCOL, Report, Sample, Task};

/// The most samples and log records kept for one program; the oldest go first.
const KEPT: usize = 100_000;

/// The sampling interval, shared by everything that samples for the watcher.
pub type SharedInterval = Arc<Mutex<Interval>>;

/// What one program has reported so far.
#[derive(Clone, Debug, Default)]
pub struct Live {
    /// Whether it said hello: a program that never does reports nothing.
    pub greeted: bool,
    /// Whether its connection is closed: it ended, or stopped reporting.
    pub closed: bool,
    pub program: String,
    pub pid: u32,
    pub machine: Machine,
    pub progress: Option<Task>,
    pub samples: Vec<Sample>,
    /// The last records, and how many there were in all.
    pub logs: Vec<LogRecord>,
    pub logged: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogRecord {
    pub time: f64,
    pub level: Level,
    pub message: String,
}

type Notify = Box<dyn Fn() + Send + Sync>;

struct Shared {
    programs: Mutex<HashMap<String, Live>>,
    writers: Mutex<HashMap<String, TcpStream>>,
    interval: SharedInterval,
    notify: Notify,
}

impl Shared {
    fn update(&self, token: &str, change: impl FnOnce(&mut Live)) {
        let mut programs = self.programs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(live) = programs.get_mut(token) {
            change(live);
        }
        drop(programs);
        (self.notify)();
    }
}

/// Listens for the programs it is told to [`expect`](Listener::expect).
pub struct Listener {
    address: SocketAddr,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// Listens on a free port of the loopback interface. `notify` is called from the
    /// listener's threads whenever a program reported something.
    pub fn start(
        interval: Interval,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_nonblocking(true)?;
        let address = socket.local_addr()?;
        let shared = Arc::new(Shared {
            programs: Mutex::default(),
            writers: Mutex::default(),
            interval: Arc::new(Mutex::new(interval)),
            notify: Box::new(notify),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (shared, stop) = (shared.clone(), stop.clone());
            thread::Builder::new()
                .name("telemetry listener".into())
                .spawn(move || accept(&socket, &shared, &stop))?
        };
        Ok(Self {
            address,
            shared,
            stop,
            thread: Some(thread),
        })
    }

    /// Lets a program report under `token`; gives what to set [`TELEMETRY_VARIABLE`] to.
    ///
    /// [`TELEMETRY_VARIABLE`]: crate::TELEMETRY_VARIABLE
    pub fn expect(&self, token: &str) -> Endpoint {
        self.shared
            .programs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(token.to_owned(), Live::default());
        Endpoint {
            address: self.address,
            token: token.to_owned(),
        }
    }

    /// Forgets a program and what it reported.
    pub fn forget(&self, token: &str) {
        self.shared
            .programs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(token);
        if let Some(stream) = self
            .shared
            .writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(token)
        {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }

    /// Whether the program said hello.
    pub fn greeted(&self, token: &str) -> bool {
        self.with(token, |live| live.greeted).unwrap_or(false)
    }

    /// Looks at what a program reported.
    pub fn with<R>(&self, token: &str, look: impl FnOnce(&Live) -> R) -> Option<R> {
        let programs = self
            .shared
            .programs
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        programs.get(token).map(look)
    }

    pub fn interval(&self) -> Interval {
        *self
            .shared
            .interval
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The interval, for samplers of the watcher's own.
    pub fn shared_interval(&self) -> SharedInterval {
        self.shared.interval.clone()
    }

    /// Changes the sampling interval, of the programs running too.
    pub fn set_interval(&self, interval: Interval) {
        *self
            .shared
            .interval
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = interval;
        let mut writers = self
            .shared
            .writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        writers.retain(|_, stream| command(stream, &Command::Interval { interval }));
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let writers = self
            .shared
            .writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for stream in writers.values() {
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// Whether it went through.
fn command(stream: &mut TcpStream, command: &Command) -> bool {
    let Ok(mut line) = serde_json::to_vec(command) else {
        return true;
    };
    line.push(b'\n');
    stream.write_all(&line).is_ok()
}

fn accept(socket: &TcpListener, shared: &Arc<Shared>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match socket.accept() {
            Ok((stream, _)) => {
                let shared = shared.clone();
                let _ = thread::Builder::new()
                    .name("telemetry connection".into())
                    .spawn(move || serve(stream, &shared));
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Reads one program's reports, after a hello with a token it was given.
fn serve(stream: TcpStream, shared: &Shared) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut lines = BufReader::new(stream).lines();
    let Some(Ok(first)) = lines.next() else {
        return;
    };
    let Ok(Report::Hello {
        protocol: PROTOCOL,
        token,
        program,
        pid,
        machine,
    }) = serde_json::from_str(&first)
    else {
        return;
    };
    let expected = shared
        .programs
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(&token);
    if !expected {
        return;
    }
    let interval = *shared
        .interval
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if command(&mut writer, &Command::Interval { interval }) {
        shared
            .writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(token.clone(), writer);
    }
    shared.update(&token, |live| {
        live.greeted = true;
        live.program = program;
        live.pid = pid;
        live.machine = machine;
    });
    for line in lines {
        let Ok(line) = line else { break };
        // A report of a later kind than this watcher knows is skipped.
        let Ok(report) = serde_json::from_str::<Report>(&line) else {
            continue;
        };
        shared.update(&token, |live| match report {
            Report::Hello { .. } => {}
            Report::Log {
                time,
                level,
                message,
            } => {
                live.logged += 1;
                let record = LogRecord {
                    time,
                    level,
                    message,
                };
                keep(&mut live.logs, record);
            }
            Report::Progress { task } => live.progress = Some(task),
            Report::Sample { sample } => keep(&mut live.samples, sample),
        });
    }
    shared
        .writers
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .remove(&token);
    shared.update(&token, |live| live.closed = true);
}

fn keep<T>(list: &mut Vec<T>, item: T) {
    if list.len() >= KEPT {
        list.drain(..KEPT / 10);
    }
    list.push(item);
}

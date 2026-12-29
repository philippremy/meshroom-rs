//! Computes a project and says how it goes.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use av_telemetry::Interval;
use clap::ArgMatches;
use meshroom_core::{
    Context, Project,
    compute::{Computation, Event, Options, Outcome, Started, plan},
    registry,
};

/// How many lines of the log of a chunk that failed are shown.
const LINES: usize = 20;

/// Computes the project up to `targets`, or all of it.
pub fn graph(
    arguments: &ArgMatches,
    project: &Project,
    cache: &Path,
    targets: &[String],
    options: Options,
) -> Result<(), String> {
    let mut context = crate::context(cache);
    let nodes = plan(project, registry(), &context, targets, options)?;
    if crate::download(arguments, project, &context, &nodes)? {
        context = crate::context(cache);
    }
    if nodes.is_empty() {
        println!("Nothing to compute: it is computed already.");
        return Ok(());
    }
    println!("Nodes to execute: {}", nodes.join(", "));
    run(project, context, nodes, options, false)
}

/// Set by Ctrl+C.
static INTERRUPTED: AtomicBool = AtomicBool::new(false);

/// Has Ctrl+C stop the computation, so that no program goes on and no node stays marked as running.
/// Pressed again, it ends this program as it is.
fn stop_on_interrupt() {
    let handler = || {
        if INTERRUPTED.swap(true, Ordering::Relaxed) {
            std::process::exit(130);
        }
    };
    if let Err(error) = ctrlc::set_handler(handler) {
        tracing::warn!("Ctrl+C will not stop the nodes' programs: {error}");
    }
}

/// Computes these nodes, and with `print` shows their logs as they are written.
pub fn run(
    project: &Project,
    context: Context,
    nodes: Vec<String>,
    options: Options,
    print: bool,
) -> Result<(), String> {
    let begin = Instant::now();
    stop_on_interrupt();
    let (sender, events) = mpsc::channel();
    let computation = Computation::start(
        project.clone(),
        registry(),
        context,
        nodes,
        options,
        Interval::Auto,
        sender,
    );
    let mut current: Option<(Started, Instant)> = None;
    let mut log = Log::default();
    let outcome = loop {
        let event = events.recv_timeout(Duration::from_millis(200));
        if INTERRUPTED.load(Ordering::Relaxed) {
            computation.stop();
        }
        if print {
            log.print();
        }
        match event {
            Ok(Event::Started(chunk)) => {
                finished(&current);
                println!("{}", title(&chunk));
                log = Log::of(&chunk.log);
                current = Some((chunk, Instant::now()));
            }
            Ok(Event::Changed | Event::Reported) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Event::Done(outcome)) => break outcome,
            Err(RecvTimeoutError::Disconnected) => {
                return Err("the computation ended without saying so".into());
            }
        }
    };
    if print {
        log.print();
    }
    match outcome {
        Outcome::Finished => {
            finished(&current);
            println!("Done in {}.", duration(begin.elapsed()));
            Ok(())
        }
        Outcome::Stopped => Err("stopped".into()),
        Outcome::Failed { node, message } => {
            let mut text = format!("{node}: {message}");
            if let Some((chunk, _)) = current.filter(|(c, _)| c.node == node) {
                let last = if print { None } else { tail(&chunk.log) };
                if let Some(last) = last {
                    text = format!("{text}\n\n{last}\n");
                }
                text = format!("{text}\nIts log is {}", chunk.log.display());
            }
            Err(text)
        }
    }
}

/// As upstream: `[2/18] FeatureExtraction`, with the chunk if there are several.
fn title(chunk: &Started) -> String {
    let (node, nodes) = chunk.place;
    let part = match chunk.chunk {
        (_, ..=1) => String::new(),
        (index, count) => format!("({}/{count})", index + 1),
    };
    format!("\n[{}/{nodes}]{part} {}", node + 1, chunk.node_type)
}

fn finished(chunk: &Option<(Started, Instant)>) {
    if let Some((_, since)) = chunk {
        println!("  {}", duration(since.elapsed()));
    }
}

fn duration(time: Duration) -> String {
    let seconds = time.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, _) => format!("{:.1} s", time.as_secs_f64()),
        (0, m, s) => format!("{m} min {s} s"),
        (h, m, _) => format!("{h} h {m} min"),
    }
}

fn tail(log: &Path) -> Option<String> {
    let bytes = std::fs::read(log).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let last = &lines[lines.len().saturating_sub(LINES)..];
    (!last.is_empty()).then(|| last.join("\n"))
}

/// A log that is being written, and how much of it was printed.
#[derive(Default)]
struct Log {
    path: PathBuf,
    printed: u64,
}

impl Log {
    fn of(path: &Path) -> Self {
        Self {
            path: path.into(),
            printed: 0,
        }
    }

    fn print(&mut self) {
        let mut new = Vec::new();
        let read = File::open(&self.path).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.printed))?;
            file.read_to_end(&mut new)
        });
        if read.is_ok() && !new.is_empty() {
            self.printed += new.len() as u64;
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(&new).and_then(|()| out.flush());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_and_times() {
        let mut chunk = Started {
            node: "Meshing_1".into(),
            node_type: "Meshing".into(),
            place: (1, 18),
            chunk: (0, 1),
            log: PathBuf::new(),
        };
        assert_eq!(title(&chunk), "\n[2/18] Meshing");
        chunk.chunk = (2, 3);
        assert_eq!(title(&chunk), "\n[2/18](3/3) Meshing");
        assert_eq!(duration(Duration::from_millis(1240)), "1.2 s");
        assert_eq!(duration(Duration::from_secs(61)), "1 min 1 s");
        assert_eq!(duration(Duration::from_secs(7265)), "2 h 1 min");
    }
}

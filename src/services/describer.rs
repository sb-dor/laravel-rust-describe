use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};

use laravel::config::Section;
use laravel::container::singleton;
use laravel::errors::Status;
use serde::Serialize;
use tokio::sync::oneshot;

use super::brief::{Brief, Language};
use super::llama;
use super::review::Review;

/// How many texts to try before giving up on one with only the right numbers.
const ATTEMPTS: u32 = 5;
/// How many texts to try for one that also mentions all of the data. People are waiting, so this is lower.
const POLISHING_ATTEMPTS: u32 = 3;

#[derive(Clone, Section)]
pub struct DescribeConfig {
    /// The model's file name in `resources/models`.
    #[env("DESCRIBE_MODEL", default = "qwen3.5-2b-q4_k_m.gguf")]
    pub model: String,

    /// How many texts to write at the same time.
    #[env("DESCRIBE_WORKERS", default = 1)]
    pub workers: usize,

    /// How many requests may wait for their turn.
    #[env("DESCRIBE_QUEUE", default = 20)]
    pub queue: usize,

    /// How many texts one person may request per minute.
    #[env("DESCRIBE_PER_MINUTE", default = 10)]
    pub per_minute: u32,
}

/// Where `model:download` puts the model.
pub fn model_path() -> PathBuf {
    let config = laravel::config();
    let name = &config.section::<DescribeConfig>().model;

    config.app.resource_path(format!("models/{name}"))
}

/// Writes one text. The describer checks it and asks again when it doesn't match the data.
pub trait Writer {
    /// The bolder, the more the text may differ from the most likely one. Stop early once `cancelled` returns `true`.
    fn write(
        &mut self,
        brief: &Brief,
        boldness: u32,
        seed: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, DescribeError>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Description {
    pub text: String,
    /// Names that couldn't be found in the data, for the person to double-check.
    pub unverified: Vec<String>,
}

#[derive(Debug, thiserror::Error, Status)]
pub enum DescribeError {
    #[error("Too many texts are being written right now. Please try again in a moment.")]
    #[status(429)]
    Busy,

    #[error("There is too much data for one text.")]
    #[status(422)]
    TooLong,

    #[error("The model couldn't write a text that matches the data.")]
    #[status(502)]
    Unfaithful,

    #[error("The model failed: {0}")]
    Model(String),
}

struct Job {
    brief: Brief,
    reply: oneshot::Sender<Result<Description, DescribeError>>,
}

/// Hands requests to a fixed number of worker threads, so a crowd waits in line instead of overloading the machine.
pub struct Describer {
    jobs: Option<SyncSender<Job>>,
    workers: Vec<JoinHandle<()>>,
}

/// The line of requests, as a worker thread sees it.
#[derive(Clone)]
pub struct Jobs(Arc<Mutex<Receiver<Job>>>);

#[singleton]
async fn describer(config: Section<DescribeConfig>) -> laravel::Result<Describer> {
    let path = model_path();

    if !path.exists() {
        laravel::abort!(
            503,
            "The model is missing. Run `cargo run --release -- model:download` first."
        );
    }

    let (workers, queue) = (config.workers.max(1), config.queue);
    let model = laravel::task::spawn_blocking(move || llama::load(&path)).await??;

    Ok(Describer::start(workers, queue, move |jobs| {
        llama::serve(&model, workers, jobs)
    }))
}

impl Describer {
    /// Start the worker threads. Each one calls `work`, which should pass a [`Writer`] to [`Jobs::serve`].
    pub fn start(workers: usize, queue: usize, work: impl Fn(&Jobs) + Clone + Send + 'static) -> Self {
        let (sender, receiver) = sync_channel(queue);
        let jobs = Jobs(Arc::new(Mutex::new(receiver)));
        let workers = (0..workers)
            .map(|_| {
                let (jobs, work) = (jobs.clone(), work.clone());

                thread::spawn(move || work(&jobs))
            })
            .collect();

        Self {
            jobs: Some(sender),
            workers,
        }
    }

    pub async fn describe(&self, brief: Brief) -> Result<Description, DescribeError> {
        let stopped = || DescribeError::Model("its worker has stopped".to_owned());
        let (reply, answer) = oneshot::channel();

        self.jobs
            .as_ref()
            .ok_or_else(stopped)?
            .try_send(Job { brief, reply })
            .map_err(|error| match error {
                TrySendError::Full(_) => DescribeError::Busy,
                TrySendError::Disconnected(_) => stopped(),
            })?;

        answer.await.map_err(|_| stopped())?
    }
}

impl Drop for Describer {
    /// Metal aborts the process if the model is still in use when the application exits, so wait for the workers.
    fn drop(&mut self) {
        self.jobs.take();

        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

impl Jobs {
    /// Answer requests until the application stops.
    pub fn serve(&self, writer: &mut impl Writer) {
        while let Some(Job { brief, reply }) = self.next() {
            // The person closed the page while waiting, so don't spend time on their text.
            if reply.is_closed() {
                continue;
            }

            let description = describe(writer, &brief, &|| reply.is_closed());
            let _ = reply.send(description);
        }
    }

    fn next(&self) -> Option<Job> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).recv().ok()
    }
}

fn describe(
    writer: &mut impl Writer,
    brief: &Brief,
    cancelled: &dyn Fn() -> bool,
) -> Result<Description, DescribeError> {
    let seed = RandomState::new().build_hasher().finish() as u32;
    let mut best: Option<(Review, String)> = None;

    for attempt in 0..ATTEMPTS {
        if cancelled() || (attempt >= POLISHING_ATTEMPTS && best.is_some()) {
            break;
        }

        // Another variant should look different, so it starts out bolder.
        let boldness = attempt + if brief.except.is_some() { 3 } else { 0 };
        let text = writer.write(brief, boldness, seed.wrapping_add(attempt), cancelled)?;
        let text = text.trim();

        if text.is_empty() || brief.except.as_deref().is_some_and(|except| except.trim() == text) {
            continue;
        }

        let review = Review::of(text, brief);

        if !review.extra_numbers.is_empty() {
            tracing::debug!(attempt, numbers = ?review.extra_numbers, "The text has numbers that aren't in the data.");
            continue;
        }

        let clean = review.is_clean();

        if !clean {
            tracing::debug!(attempt, text, ?review, "The text isn't quite right.");
        }

        if best
            .as_ref()
            .is_none_or(|(other, _)| review.penalty() < other.penalty())
        {
            best = Some((review, text.to_owned()));
        }

        if clean {
            break;
        }
    }

    let (review, mut text) = best.ok_or(DescribeError::Unfaithful)?;

    // Nobody should buy a scratched phone without knowing, so the app adds what the model left out in the person's words.
    if brief.language == Language::Russian {
        for field in brief.fields.iter().filter(|field| field.is_condition()) {
            if review.missing.contains(&field.name) {
                text += &format!(" {}: {}.", field.name, field.value.trim_end_matches('.'));
            }
        }
    }

    Ok(Description {
        text,
        unverified: review.unknown_names,
    })
}

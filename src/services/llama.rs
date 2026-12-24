use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::thread;

use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::session::{LlamaStateSeqFlags, SeqState};
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::{LogOptions, send_logs_to_tracing};

use super::brief::Brief;
use super::describer::{DescribeError, Jobs, Writer};
use super::prompt::Style;

const CONTEXT_TOKENS: u32 = 4096;
/// A listing takes about 60 tokens, so a text this long has gone astray.
const MAX_TOKENS: usize = 300;

/// Turns the model's reasoning off, which would take longer than the text itself.
const ANSWER: &str = "<|im_end|>\n<|im_start|>assistant\n<think>\n\n</think>\n\n";
const QUESTION: &str = "<|im_start|>user\n";

fn backend() -> Result<&'static LlamaBackend, DescribeError> {
    static BACKEND: OnceLock<Result<LlamaBackend, String>> = OnceLock::new();

    BACKEND
        .get_or_init(|| {
            send_logs_to_tracing(LogOptions::default().with_logs_enabled(false));
            LlamaBackend::init().map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| DescribeError::Model(error.clone()))
}

/// Load the model, onto the GPU when the build supports one. This blocks, so call it from a blocking task.
pub fn load(path: &Path) -> Result<Arc<LlamaModel>, DescribeError> {
    let params = LlamaModelParams::default().with_n_gpu_layers(u32::MAX >> 1);

    LlamaModel::load_from_file(backend()?, path, &params)
        .map(Arc::new)
        .map_err(failed)
}

/// Write texts on the current thread until the application stops.
pub fn serve(model: &LlamaModel, workers: usize, jobs: &Jobs) {
    match LlamaWriter::new(model, workers) {
        Ok(mut writer) => jobs.serve(&mut writer),
        Err(error) => tracing::error!(%error, "A worker couldn't start."),
    }
}

struct LlamaWriter<'model> {
    model: &'model LlamaModel,
    context: LlamaContext<'model>,
    /// The instructions take longer to read than a short text takes to write, so the model reads each style's once.
    prepared: HashMap<Style, Prepared>,
}

#[derive(Clone)]
struct Prepared {
    state: Arc<SeqState>,
    tokens: usize,
}

impl<'model> LlamaWriter<'model> {
    fn new(model: &'model LlamaModel, workers: usize) -> Result<Self, DescribeError> {
        let threads = thread::available_parallelism().map_or(4, usize::from) / workers;
        let threads = i32::try_from(threads.max(1)).unwrap_or(4);
        let params = LlamaContextParams::default()
            .with_n_ctx(NonZeroU32::new(CONTEXT_TOKENS))
            .with_n_batch(CONTEXT_TOKENS)
            .with_n_threads(threads)
            .with_n_threads_batch(threads);

        Ok(Self {
            model,
            context: model.new_context(backend()?, params).map_err(failed)?,
            prepared: HashMap::new(),
        })
    }

    /// Only our own text may contain the model's special tokens. In a person's data they're plain characters.
    fn trusted(&self, text: &str) -> Vec<LlamaToken> {
        self.model.vocab().tokenize(text.as_bytes(), false, true)
    }

    fn untrusted(&self, text: &str) -> Vec<LlamaToken> {
        self.model.vocab().tokenize(text.as_bytes(), false, false)
    }

    /// Leave the context right after the style's instructions and examples, and return how many tokens they took.
    fn prepare(&mut self, style: Style) -> Result<usize, DescribeError> {
        self.context.clear_kv_cache();

        if let Some(Prepared { state, tokens }) = self.prepared.get(&style).cloned() {
            self.context.state_seq_set(&state, 0).map_err(failed)?;

            return Ok(tokens);
        }

        let mut prompt = format!("<|im_start|>system\n{}<|im_end|>\n", style.instructions());

        for example in style.examples() {
            prompt += &format!("{QUESTION}{}{ANSWER}{}<|im_end|>\n", example.request, example.answer);
        }

        let tokens = self.trusted(&prompt);
        self.read(&tokens, 0)?;

        let state = self
            .context
            .state_seq_get(0, LlamaStateSeqFlags::empty())
            .map_err(failed)?;
        let prepared = Prepared {
            state: Arc::new(state),
            tokens: tokens.len(),
        };
        self.prepared.insert(style, prepared);

        Ok(tokens.len())
    }

    fn read(&mut self, tokens: &[LlamaToken], position: usize) -> Result<(), DescribeError> {
        let mut batch = LlamaBatch::new(tokens.len(), 1);

        for (index, token) in tokens.iter().enumerate() {
            let position = i32::try_from(position + index).map_err(failed)?;
            batch
                .add(*token, position, &[0], index + 1 == tokens.len())
                .map_err(failed)?;
        }

        self.context.decode(&mut batch).map_err(failed)
    }
}

impl Writer for LlamaWriter<'_> {
    fn write(
        &mut self,
        brief: &Brief,
        boldness: u32,
        seed: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<String, DescribeError> {
        let mut position = self.prepare(Style::of(brief))?;
        let opening = brief.opening();
        let question = [
            self.trusted(QUESTION),
            self.untrusted(&brief.request()),
            self.trusted(ANSWER),
            self.untrusted(opening),
        ]
        .concat();

        if position + question.len() + MAX_TOKENS > CONTEXT_TOKENS as usize {
            return Err(DescribeError::TooLong);
        }

        self.read(&question, position)?;
        position += question.len();

        let mut sampler = LlamaSampler::chain_simple([
            LlamaSampler::top_k(20),
            LlamaSampler::top_p(0.8, 1),
            LlamaSampler::temp(0.4 + 0.1 * boldness as f32),
            LlamaSampler::dist(seed),
        ]);
        let mut text = opening.as_bytes().to_vec();

        for _ in 0..MAX_TOKENS {
            if cancelled() {
                break;
            }

            let token = sampler.sample(&self.context, -1);

            if self.model.vocab().is_eog(token) {
                return Ok(String::from_utf8_lossy(&text).into_owned());
            }

            text.extend(self.model.vocab().token_to_piece(token, false, None));
            self.read(&[token], position)?;
            position += 1;
        }

        // A text without an ending is cut off mid-sentence, so it counts as a failed attempt.
        Ok(String::new())
    }
}

fn failed(error: impl std::fmt::Display) -> DescribeError {
    DescribeError::Model(error.to_string())
}

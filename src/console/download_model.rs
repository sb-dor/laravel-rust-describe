use laravel::console::{Console, command};
use laravel::http::client;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use sha2::{Digest, Sha256};
use tokio::fs::{self, File};
use tokio::io::AsyncWriteExt;

use crate::services::describer;

/// Pinned to a commit, so the file always matches the checksum.
const URL: &str = "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf";
const SHA256: &str = "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223";

/// Download the language model.
#[command("model:download")]
async fn download_model(
    /// Download the model again, even if it's already here.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let path = describer::model_path();

    if path.exists() && !force {
        console.info("The model is already downloaded.");

        return Ok(0);
    }

    console.info("Downloading the model (1.28 GB)...");

    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).await?;
    }

    // An interrupted download never looks like a finished one, because the model only gets its name at the end.
    let partial = path.with_extension("part");
    let mut file = File::create(&partial).await?;
    let mut hasher = Sha256::new();
    let mut chunks = client::get(URL)
        .timeout(60.minutes())
        .ensure_successful()
        .stream()
        .await?
        .chunks();

    while let Some(chunk) = chunks.try_next().await? {
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
    }

    file.flush().await?;
    drop(file);

    let checksum: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();

    if checksum != SHA256 {
        fs::remove_file(&partial).await?;
        console.error("The downloaded file doesn't match the expected checksum, so it was deleted. Please try again.");

        return Ok(1);
    }

    fs::rename(&partial, &path).await?;
    console.success("Model downloaded.");

    Ok(0)
}

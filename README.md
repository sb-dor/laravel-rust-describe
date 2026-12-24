# laravel-rust-describe

Turns a few facts about anything, such as a car, an apartment, a phone, or a job, into the text of a listing. Built with [Laravel for Rust](https://laravel.com/rust), with the Qwen3.5 language model running right inside the app.

<p align="center">
  <img src="docs/screenshot.jpg" width="90%" alt="A form with facts about an apartment on the left, and the finished listing on the right">
</p>

| Facts | Text |
| --- | --- |
| Модель: iPhone 13 · Память: 128 ГБ · Состояние: царапина на корпусе, экран целый · Цена: 38 000 ₽ | Продаю iPhone 13. Память 128 ГБ. На корпусе царапина, экран целый. Цена 38 000 ₽. |
| Model: ThinkPad X1 · RAM: 16 GB · Condition: small dent on the lid · Price: $650 | Offered for sale: ThinkPad X1 laptop. It has 16 GB of RAM. There is a small dent on the lid. The price is $650. |

## Getting started

You need [Rust](https://rustup.rs) 1.99+, [Node.js](https://nodejs.org) 22.18+ or 24.11+, [CMake](https://cmake.org), and a C++ compiler.

```shell
cp .env.example .env
npm install && npm run build
cargo run --release -- key:generate
cargo run --release -- model:download
cargo run --release -- migrate
cargo run --release
```

Open http://127.0.0.1:8000/describe, pick an example or fill in your own facts, and press the button.

## Model

[Qwen3.5-2B](https://huggingface.co/unsloth/Qwen3.5-2B-GGUF) (Q4_K_M, 1.28 GB) is not stored in the repository. This command downloads it, verifies its SHA-256 checksum, and saves it to `resources/models`:

```shell
cargo run --release -- model:download
```

You only need to run it once. Add `--force` to download the model again. Until the model is there, the app starts but answers requests with a `503`.

The model runs through [llama.cpp](https://github.com/ggml-org/llama.cpp): on the GPU with Metal on a Mac, or on the CPU elsewhere. For an NVIDIA card, add `--features cuda` to the `cargo run` commands. Only the Mac build has been tested.

On an Apple M3 Pro, a text takes about a second, the app writes around 70 texts per minute, and it uses about 1.6 GB of memory.

## API

```shell
curl http://127.0.0.1:8000/api/describe \
  -H 'Content-Type: application/json' \
  -d '{
    "type": "laptop for sale",
    "language": "en",
    "tone": "formal",
    "data": { "Model": "ThinkPad X1", "RAM": "16 GB", "Price": "$650" }
  }'
```

```json
{ "text": "Offered for sale: ThinkPad X1 laptop. It has 16 GB of RAM and a price of $650.", "unverified": [] }
```

| Field | Value |
| --- | --- |
| `type` | What the listing is for, in your own words |
| `language` | `ru` or `en` |
| `tone` | `neutral`, `friendly`, or `formal` |
| `data` | Up to 30 facts, as names and values |
| `length` | Optional: `normal` (default) or `short` |
| `except` | Optional: a text you already have, to get a different one |

| Status | Meaning |
| --- | --- |
| `422` | The input is invalid |
| `429` | You sent too many requests, or the line is full |
| `502` | No attempt matched the numbers in the data |
| `503` | The model isn't downloaded yet |

## Accuracy

The app checks every text before returning it:

- **Numbers:** a text with a number that isn't in the data is thrown away and written again, up to 5 times.
- **Names:** names that aren't in the data are listed in `unverified`, and the page shows a warning.
- **Flaws:** when a Russian text leaves out the item's condition, the app adds it.

> [!IMPORTANT]
> These checks don't catch everything. The model can still get the meaning of a fact wrong, so read a text before you publish it.

## Configuration

Set these in `.env`:

| Variable | Default | Meaning |
| --- | --- | --- |
| `DESCRIBE_WORKERS` | `1` | Texts written at the same time |
| `DESCRIBE_QUEUE` | `20` | Requests that may wait for their turn |
| `DESCRIBE_PER_MINUTE` | `10` | Texts per person per minute |

The prompt and its examples are in `src/services/prompt.rs`, and the checks in `src/services/review.rs`.

## Tests

```shell
cargo test
```

The tests don't need the model.

## License

The code is under the [MIT license](LICENSE.md). The model is by [Qwen](https://huggingface.co/Qwen/Qwen3.5-2B), under the Apache 2.0 license.

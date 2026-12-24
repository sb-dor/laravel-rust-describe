use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use app::services::brief::Brief;
use app::services::describer::{DescribeError, Describer, Writer};
use laravel::testing::prelude::*;

/// Returns the given texts one after another, then keeps repeating the last one.
struct ScriptedWriter {
    texts: Vec<&'static str>,
    briefs: Arc<Mutex<Vec<Brief>>>,
    calls: Arc<AtomicUsize>,
}

impl Writer for ScriptedWriter {
    fn write(&mut self, brief: &Brief, _: u32, _: u32, _: &dyn Fn() -> bool) -> Result<String, DescribeError> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        self.briefs.lock().unwrap().push(brief.clone());

        Ok(self.texts[call.min(self.texts.len() - 1)].to_owned())
    }
}

struct Script {
    briefs: Arc<Mutex<Vec<Brief>>>,
    calls: Arc<AtomicUsize>,
}

impl Script {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

fn script(app: &Application, texts: &[&'static str]) -> Script {
    let (briefs, calls) = (Arc::default(), Arc::default());
    let script = Script {
        briefs: Arc::clone(&briefs),
        calls: Arc::clone(&calls),
    };
    let texts = texts.to_vec();

    app.swap(Describer::start(1, 5, move |jobs| {
        jobs.serve(&mut ScriptedWriter {
            texts: texts.clone(),
            briefs: Arc::clone(&briefs),
            calls: Arc::clone(&calls),
        });
    }));

    script
}

fn phone() -> serde_json::Value {
    json!({
        "type": "продажа телефона",
        "language": "ru",
        "tone": "neutral",
        "data": { "Модель": "iPhone 13", "Цена": "38 000 ₽" },
    })
}

#[laravel::test]
async fn it_describes_the_data(app: Application) {
    let script = script(&app, &["Продаю iPhone 13. Цена — 38 000 ₽."]);

    app.post("/api/describe")
        .json(phone())
        .await
        .assert_ok()
        .assert_json(json!({ "text": "Продаю iPhone 13. Цена — 38 000 ₽.", "unverified": [] }));

    assert_eq!(script.calls(), 1);
}

#[laravel::test]
async fn it_writes_the_text_again_when_a_number_is_made_up(app: Application) {
    let script = script(
        &app,
        &["Продаю iPhone 13 за 35 000 ₽.", "Продаю iPhone 13 за 38 000 ₽."],
    );

    app.post("/api/describe")
        .json(phone())
        .await
        .assert_ok()
        .assert_json(json!({ "text": "Продаю iPhone 13 за 38 000 ₽.", "unverified": [] }));

    assert_eq!(script.calls(), 2);
}

#[laravel::test]
async fn it_never_returns_a_text_with_made_up_numbers(app: Application) {
    let script = script(&app, &["Продаю iPhone 14 за 38 000 ₽."]);

    app.post("/api/describe").json(phone()).await.assert_status(502);

    assert_eq!(script.calls(), 5);
}

#[laravel::test]
async fn it_warns_about_names_that_are_not_in_the_data(app: Application) {
    script(&app, &["Продаю iPhone 13 в Туле за 38 000 ₽."]);

    app.post("/api/describe")
        .json(phone())
        .await
        .assert_ok()
        .assert_json(json!({ "text": "Продаю iPhone 13 в Туле за 38 000 ₽.", "unverified": ["Туле"] }));
}

#[laravel::test]
async fn it_adds_flaws_the_model_leaves_out(app: Application) {
    script(&app, &["Продаю iPhone 13 за 38 000 ₽."]);
    let mut input = phone();
    input["length"] = json!("short");
    input["data"]["Состояние"] = json!("царапина на корпусе");

    app.post("/api/describe")
        .json(input)
        .await
        .assert_ok()
        .assert_json(json!({
            "text": "Продаю iPhone 13 за 38 000 ₽. Состояние: царапина на корпусе.",
            "unverified": [],
        }));
}

#[laravel::test]
async fn another_variant_differs_from_the_current_text(app: Application) {
    script(
        &app,
        &["Продаю iPhone 13 за 38 000 ₽.", "iPhone 13 продаётся за 38 000 ₽."],
    );
    let mut input = phone();
    input["except"] = json!("Продаю iPhone 13 за 38 000 ₽.");

    app.post("/api/describe")
        .json(input)
        .await
        .assert_ok()
        .assert_json(json!({ "text": "iPhone 13 продаётся за 38 000 ₽.", "unverified": [] }));
}

#[laravel::test]
async fn it_keeps_the_order_of_the_data_and_skips_empty_fields(app: Application) {
    let script = script(&app, &["Продаю Camry 2018 года."]);
    let mut input = phone();
    input["data"] = json!({ "Модель": "Camry", "Год": 2018, "Цвет": "", "Город": null });

    app.post("/api/describe").json(input).await.assert_ok();

    let briefs = script.briefs.lock().unwrap();
    let fields: Vec<_> = briefs[0]
        .fields
        .iter()
        .map(|field| (field.name.as_str(), field.value.as_str()))
        .collect();
    assert_eq!(fields, [("Модель", "Camry"), ("Год", "2018")]);
}

#[laravel::test]
async fn it_rejects_invalid_input(app: Application) {
    script(&app, &["Продаю iPhone 13 за 38 000 ₽."]);

    for (field, value) in [
        ("type", json!("")),
        ("language", json!("xx")),
        ("tone", json!("angry")),
        ("data", json!({})),
        ("data", json!({ "Цена": "" })),
        ("data", json!({ "Цена": ["38 000"] })),
        ("data", json!({ "Цена": "1".repeat(301) })),
    ] {
        let mut input = phone();
        input[field] = value.clone();

        app.post("/api/describe").json(input).await.assert_unprocessable();
    }
}

#[laravel::test]
async fn it_turns_people_away_when_the_line_is_full(app: Application) {
    // The worker never starts, so the only place in line stays taken.
    let (release, wait): (Sender<()>, _) = channel();
    let wait = Arc::new(Mutex::new(wait));
    app.swap(Describer::start(1, 0, move |_| {
        let _ = wait.lock().unwrap().recv();
    }));

    app.post("/api/describe").json(phone()).await.assert_status(429);

    drop(release);
}

#[laravel::test]
async fn it_answers_503_without_the_model(app: Application) {
    app.post("/api/describe").json(phone()).await.assert_status(503);
}

fn one_per_minute() -> Application {
    app::testing::configure().with_env("DESCRIBE_PER_MINUTE", "1").create()
}

#[laravel::test(app = one_per_minute)]
async fn it_limits_how_often_a_person_may_ask(app: Application) {
    script(&app, &["Продаю iPhone 13 за 38 000 ₽."]);

    app.post("/api/describe").json(phone()).await.assert_ok();
    app.post("/api/describe").json(phone()).await.assert_status(429);
}

#[laravel::test]
async fn the_page_renders_without_the_model(app: Application) {
    app.get("/describe")
        .await
        .assert_inertia()
        .component("Descriptions/Create")
        .has("maxFields");
}

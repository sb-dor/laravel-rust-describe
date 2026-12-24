use app::services::brief::{Brief, Field, Language, Length, Tone};
use app::services::review::Review;

fn brief(fields: &[(&str, &str)]) -> Brief {
    Brief {
        kind: "продажа".to_owned(),
        language: Language::Russian,
        tone: Tone::Neutral,
        length: Length::Normal,
        fields: fields
            .iter()
            .map(|(name, value)| Field {
                name: (*name).to_owned(),
                value: (*value).to_owned(),
            })
            .collect(),
        except: None,
    }
}

fn extra(text: &str, fields: &[(&str, &str)]) -> Vec<String> {
    Review::of(text, &brief(fields)).extra_numbers
}

const NONE: Vec<String> = Vec::new();

#[test]
fn it_accepts_the_same_number_written_differently() {
    let price = [("Цена", "2 350 000 ₽"), ("Двигатель", "2,5 л"), ("С", "08:00")];

    for text in [
        "Цена 2350000",
        "Цена 2 350 000 ₽",
        "Цена 2\u{a0}350\u{a0}000 ₽",
        "Price 2,350,000",
        "Цена 2.350.000",
        "Двигатель 2.5 л",
        "Двигатель 2,50 л",
        "С 8:00",
        "С 8 утра",
    ] {
        assert_eq!(extra(text, &price), NONE, "{text}");
    }
}

#[test]
fn it_finds_numbers_that_are_not_in_the_data() {
    let data = [("Цена", "38 000 ₽"), ("Память", "128 ГБ")];

    assert_eq!(extra("Цена 39 000 ₽", &data), ["39 000"]);
    assert_eq!(extra("Цена 38 ₽", &data), ["38"]);
    assert_eq!(extra("Память 128 ГБ, гарантия 12 месяцев", &data), ["12"]);
    assert_eq!(extra("Память 128,5 ГБ", &data), ["128.5"]);
}

#[test]
fn it_tells_neighboring_numbers_from_thousands() {
    let separate = [("Модель", "iPhone 13"), ("Память", "128 ГБ")];
    let together = [("Модель", "iPhone 13 128 ГБ 38 000 ₽")];

    assert_eq!(extra("Продаю iPhone 13 128 ГБ", &separate), NONE);
    assert_eq!(extra("Продаю iPhone 13, 128 ГБ, 38 000 ₽", &together), NONE);
    assert_eq!(extra("Продаю iPhone 13 256 ГБ", &separate), ["13 256"]);
}

#[test]
fn it_reads_numbers_written_as_words() {
    let data = [("Комнат", "2"), ("Владельцев", "1")];

    assert!(Review::of("Две комнаты, один владелец", &brief(&data)).is_clean());
    assert!(
        Review::of("Двухкомнатная, владелец один", &brief(&data))
            .missing
            .is_empty()
    );
    assert_eq!(extra("Три комнаты, один владелец", &data), ["3"]);
}

#[test]
fn it_ignores_the_digit_in_square_meters() {
    assert_eq!(extra("Площадь 54 м2", &[("Площадь", "54 м²")]), NONE);
}

#[test]
fn it_finds_names_that_are_not_in_the_data() {
    let data = brief(&[("Город", "Казань"), ("Метро", "Сокол")]);

    assert!(
        Review::of("Квартира в Казани, рядом с Соколом.", &data)
            .unknown_names
            .is_empty()
    );
    assert_eq!(
        Review::of("Квартира в Туле у метро Сокол.", &data).unknown_names,
        ["Туле"]
    );
}

#[test]
fn it_finds_data_the_text_leaves_out() {
    let data = brief(&[
        ("Состояние", "царапина на корпусе"),
        ("Мебель", "есть"),
        ("Цена", "38 000 ₽"),
    ]);

    assert!(
        Review::of("С мебелью, есть царапина. Цена 38 000 ₽.", &data)
            .missing
            .is_empty()
    );
    assert_eq!(
        Review::of("Отличный вариант.", &data).missing,
        ["Состояние", "Мебель", "Цена"]
    );
}

#[test]
fn a_short_text_may_skip_details_but_not_flaws() {
    let mut data = brief(&[("Состояние", "царапина на корпусе"), ("Память", "128 ГБ")]);
    data.length = Length::Short;

    assert_eq!(Review::of("Продаю телефон.", &data).missing, ["Состояние"]);
    assert!(Review::of("Продаю телефон с царапиной.", &data).missing.is_empty());
}

#[test]
fn a_flaw_does_not_count_as_mentioned_because_of_a_similar_word() {
    let mut data = brief(&[("Состояние", "царапина на корпусе, экран целый"), ("Цена", "38 000 ₽")]);
    data.length = Length::Short;

    assert_eq!(
        Review::of("Продаю телефон. Цена — 38 000 ₽.", &data).missing,
        ["Состояние", "Состояние"]
    );
    assert_eq!(
        Review::of("Продаю телефон, экран целый. Цена — 38 000 ₽.", &data).missing,
        ["Состояние"]
    );
}

#[test]
fn it_recognizes_names_in_an_english_text() {
    let mut data = brief(&[("Город", "Екатеринбург"), ("Метро", "Сокол")]);
    data.kind = "apartment for rent".to_owned();
    data.language = Language::English;

    assert!(Review::of("A flat in Yekaterinburg near Sokol.", &data).is_clean());
    assert_eq!(Review::of("A flat in Tula near Sokol.", &data).unknown_names, ["Tula"]);
}

#[test]
fn it_finds_words_an_english_text_leaves_untranslated() {
    let mut data = brief(&[("Товар", "угловой диван")]);
    data.language = Language::English;

    assert_eq!(
        Review::of("For sale: угловой диван.", &data).untranslated,
        ["угловой", "диван"]
    );
    assert!(Review::of("For sale: corner sofa.", &data).is_clean());
}

#[test]
fn a_short_text_with_every_detail_is_too_long() {
    let mut data = brief(&[("Модель", "iPhone 13"), ("Память", "128 ГБ"), ("Цена", "38 000 ₽")]);
    data.length = Length::Short;
    let long = "Продаю iPhone 13, 128 ГБ, синий цвет, аккумулятор в порядке, в комплекте есть коробка и кабель, самовывоз. Цена — 38 000 ₽.";

    assert!(Review::of(long, &data).too_long);
    assert!(!Review::of("Продаю iPhone 13, 128 ГБ. Цена — 38 000 ₽.", &data).too_long);

    data.length = Length::Normal;
    assert!(!Review::of(long, &data).too_long);
}

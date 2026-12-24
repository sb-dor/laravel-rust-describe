use super::brief::{Brief, Deal, Field, Language, Length, Tone};

/// The part of the prompt that depends only on the chosen language, tone, and length, so it can be prepared once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    pub language: Language,
    pub tone: Tone,
    pub length: Length,
}

/// One round of the conversation the model continues.
pub struct Example {
    pub request: String,
    pub answer: String,
}

struct Sample {
    deal: Deal,
    kind: &'static str,
    data: &'static str,
    /// The part of the data about flaws.
    condition: Option<&'static str>,
    /// What follows "Продаю" or "Ищем", and what follows "Продаётся" or "Требуется". Russian needs both forms.
    object: &'static str,
    subject: &'static str,
    normal: &'static str,
    short: &'static str,
    farewell: &'static str,
}

/// Small models copy names from the samples, so these don't mention any cities.
const RUSSIAN: [Sample; 3] = [
    Sample {
        deal: Deal::Sale,
        kind: "продажа велосипеда",
        data: "Модель: Stels Navigator 500\nРама: 19 дюймов\nСкоростей: 21\nСостояние: потёртости на раме, тормоза исправны\nЦена: 14 000 ₽",
        condition: Some("потёртости на раме, тормоза исправны"),
        object: "велосипед Stels Navigator 500",
        subject: "велосипед Stels Navigator 500",
        normal: ". Рама 19 дюймов, 21 скорость. На раме есть потёртости, тормоза исправны. Цена — 14 000 ₽.",
        short: ", рама 19 дюймов. На раме есть потёртости, тормоза исправны. Цена — 14 000 ₽.",
        farewell: " Пишите, отвечу на вопросы!",
    },
    Sample {
        deal: Deal::Rent,
        kind: "аренда дачи",
        data: "Комнат: 3\nПлощадь: 40 м²\nЭтаж: 1 из 2\nОстановка: 10 минут пешком\nЖивотные: можно\nМебель: есть\nЦена: 20 000 ₽ в месяц\nЗалог: 10 000 ₽",
        condition: None,
        object: "дачу",
        subject: "дача",
        normal: ": 3 комнаты, площадь 40 м², 1 этаж из 2. До остановки 10 минут пешком. Мебель есть, можно с животными. Цена — 20 000 ₽ в месяц, залог — 10 000 ₽.",
        short: ": 3 комнаты, 40 м², можно с животными. Цена — 20 000 ₽ в месяц, залог — 10 000 ₽.",
        farewell: " Пишите, отвечу на вопросы!",
    },
    Sample {
        deal: Deal::Job,
        kind: "вакансия",
        data: "Должность: курьер\nГрафик: 5/2, с 9:00 до 18:00\nЗарплата: от 40 000 ₽\nОпыт: от 1 года\nБонус: оплата проезда",
        condition: None,
        object: "курьера",
        subject: "курьер",
        normal: ". График 5/2, с 9:00 до 18:00. Зарплата от 40 000 ₽. Нужен опыт от 1 года. Бонус — оплата проезда.",
        short: ", график 5/2. Зарплата от 40 000 ₽.",
        farewell: " Пишите, ответим на вопросы!",
    },
];

const ENGLISH: [Sample; 3] = [
    Sample {
        deal: Deal::Sale,
        kind: "bicycle for sale",
        data: "Model: Stels Navigator 500\nFrame: 19 inches\nGears: 21\nCondition: scuffs on the frame, brakes work\nPrice: $140",
        condition: Some("scuffs on the frame, brakes work"),
        object: "a Stels Navigator 500 bicycle",
        subject: "Stels Navigator 500 bicycle",
        normal: ". It has a 19-inch frame and 21 gears. There are scuffs on the frame, and the brakes work. The price is $140.",
        short: ", 19-inch frame. There are scuffs on the frame, and the brakes work. The price is $140.",
        farewell: " Message me with any questions!",
    },
    Sample {
        deal: Deal::Rent,
        kind: "cottage for rent",
        data: "Rooms: 3\nArea: 40 m²\nFloor: 1 of 2\nBus stop: 10 minutes on foot\nPets: allowed\nFurniture: yes\nPrice: $200 a month\nDeposit: $100",
        condition: None,
        object: "a cottage",
        subject: "cottage",
        normal: " with 3 rooms and an area of 40 m², on floor 1 of 2. The bus stop is 10 minutes away on foot. It is furnished, and pets are allowed. The price is $200 a month, with a $100 deposit.",
        short: " with 3 rooms, 40 m², pets allowed. The price is $200 a month, with a $100 deposit.",
        farewell: " Message me with any questions!",
    },
    Sample {
        deal: Deal::Job,
        kind: "job opening",
        data: "Position: courier\nSchedule: 5/2, from 9:00 to 18:00\nSalary: from $400\nExperience: from 1 year\nBonus: paid travel",
        condition: None,
        object: "a courier",
        subject: "a courier",
        normal: ". The schedule is 5/2, from 9:00 to 18:00. The salary starts from $400. You need experience from 1 year. Bonus: paid travel.",
        short: ", schedule 5/2. The salary starts from $400.",
        farewell: " Message us with any questions!",
    },
];

impl Style {
    pub fn of(brief: &Brief) -> Self {
        Self {
            language: brief.language,
            tone: brief.tone,
            length: brief.length,
        }
    }

    pub fn instructions(self) -> String {
        match self.language {
            Language::Russian => {
                let length = match self.length {
                    Length::Normal => "3-5 простых предложений. Упомяни все данные, включая недостатки.",
                    Length::Short => {
                        "1-2 коротких предложения. Только главное: что это, 2-3 важных факта и цена. Недостатки назови обязательно."
                    }
                };

                format!(
                    "Ты переписываешь данные в текст объявления на грамотном русском языке.\n\
                     - Каждое предложение опирается только на данные. Не оценивай и не хвали, не добавляй деталей, которых нет в данных.\n\
                     - Числа и названия переписывай точно, цифрами.\n\
                     - Длина: {length}\n\
                     - Без списков, заголовков и Markdown. Выведи только текст объявления."
                )
            }
            Language::English => {
                let length = match self.length {
                    Length::Normal => "3-5 simple sentences. Mention all of the data, including flaws.",
                    Length::Short => {
                        "1-2 short sentences. Only what matters most: what it is, 2-3 important facts, and the price. Always mention flaws."
                    }
                };

                format!(
                    "You turn data into the text of a listing, in correct English. Translate the data when it's in another language.\n\
                     - Every sentence relies only on the data. Don't judge or praise, and don't add details that aren't in the data.\n\
                     - Copy numbers and names exactly, as digits.\n\
                     - Length: {length}\n\
                     - No lists, headings, or Markdown. Output only the text of the listing."
                )
            }
        }
    }

    pub fn examples(self) -> impl Iterator<Item = Example> {
        let samples = match self.language {
            Language::Russian => RUSSIAN,
            Language::English => ENGLISH,
        };

        samples.into_iter().map(move |sample| {
            let opening = self.opening(sample.deal);
            // "Продаётся" and "For sale:" take the plain form, "Продаю" and "I'm selling" the other one.
            let plain = opening.ends_with("ся") || opening.ends_with(':');
            let noun = if plain { sample.subject } else { sample.object };
            let body = match self.length {
                Length::Normal => sample.normal,
                Length::Short => sample.short,
            };
            let farewell = match (self.tone, self.length) {
                (Tone::Friendly, Length::Normal) => sample.farewell,
                _ => "",
            };

            Example {
                request: request(self, sample.kind, sample.data, sample.condition),
                answer: format!("{opening} {noun}{body}{farewell}"),
            }
        })
    }

    /// How the text starts. Left to itself, the model often offers to rent a home instead of renting it out.
    fn opening(self, deal: Deal) -> &'static str {
        match (self.language, deal, self.tone) {
            (Language::Russian, Deal::Sale, Tone::Neutral) => "Продаю",
            (Language::Russian, Deal::Sale, Tone::Friendly) => "Здравствуйте! Продаю",
            (Language::Russian, Deal::Sale, Tone::Formal) => "Продаётся",
            (Language::Russian, Deal::Rent, Tone::Neutral) => "Сдаю",
            (Language::Russian, Deal::Rent, Tone::Friendly) => "Здравствуйте! Сдаю",
            (Language::Russian, Deal::Rent, Tone::Formal) => "Сдаётся",
            (Language::Russian, Deal::Job, Tone::Friendly) => "Здравствуйте! Ищем",
            (Language::Russian, Deal::Job, Tone::Neutral | Tone::Formal) => "Требуется",
            (Language::English, Deal::Sale, Tone::Neutral) => "For sale:",
            (Language::English, Deal::Sale, Tone::Friendly) => "Hi! I'm selling",
            (Language::English, Deal::Sale, Tone::Formal) => "Offered for sale:",
            (Language::English, Deal::Rent, Tone::Neutral) => "For rent:",
            (Language::English, Deal::Rent, Tone::Friendly) => "Hi! I'm renting out",
            (Language::English, Deal::Rent, Tone::Formal) => "Available for rent:",
            (Language::English, Deal::Job, Tone::Friendly) => "Hi! We're looking for",
            (Language::English, Deal::Job, Tone::Neutral | Tone::Formal) => "We are hiring",
        }
    }
}

impl Brief {
    pub fn opening(&self) -> &'static str {
        Deal::of(&self.kind).map_or("", |deal| Style::of(self).opening(deal))
    }

    pub fn request(&self) -> String {
        let mut fields: Vec<&Field> = self.fields.iter().collect();

        // Asked to be brief, the model covers what comes first, so flaws go right after the item's name.
        if self.length == Length::Short {
            fields[1..].sort_by_key(|field| !field.is_condition());
        }

        let data: Vec<String> = fields
            .iter()
            .map(|field| format!("{}: {}", field.name, field.value))
            .collect();

        let condition = self.fields.iter().find(|field| field.is_condition());

        request(
            Style::of(self),
            &self.kind,
            &data.join("\n"),
            condition.map(|field| field.value.as_str()),
        )
    }
}

fn request(style: Style, kind: &str, data: &str, condition: Option<&str>) -> String {
    let mut request = match style.language {
        Language::Russian => format!("Тип объявления: {kind}\nДанные:\n{data}"),
        Language::English => format!("Type of listing: {kind}\nData:\n{data}"),
    };

    if let (Length::Short, Some(condition)) = (style.length, condition) {
        request += &match style.language {
            Language::Russian => format!("\nОбязательно напиши про состояние: {condition}"),
            Language::English => format!("\nBe sure to mention the condition: {condition}"),
        };
    }

    request
}

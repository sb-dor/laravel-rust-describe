use std::collections::BTreeSet;

use super::brief::{Brief, Language, Length};

/// Shorter words, such as "для" or "with", say nothing about whether a field was mentioned.
const MEANINGFUL_LENGTH: usize = 4;
/// How many characters a short text may have, on top of what it says about flaws.
const SHORT_LENGTH: usize = 120;

/// What comparing a text with the data turned up.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Review {
    /// Numbers that aren't in the data. A text with any of these is never shown.
    pub extra_numbers: Vec<String>,
    /// Names that aren't in the data. Inflections and translations can end up here too, so they're only a warning.
    pub unknown_names: Vec<String>,
    /// Russian words in an English text.
    pub untranslated: Vec<String>,
    /// Data the text leaves out.
    pub missing: Vec<String>,
    /// Whether a short text isn't short.
    pub too_long: bool,
}

impl Review {
    pub fn of(text: &str, brief: &Brief) -> Self {
        let source = source(brief);
        let mut allowed = BTreeSet::new();

        for line in &source {
            allowed.extend(number_words(line));
            allowed.extend(runs(line).iter().flat_map(|run| run.readings()));
        }

        let mut mentioned: BTreeSet<String> = number_words(text).collect();
        // "One owner" and "one of" are too common to count as a made-up number.
        let mut extra_numbers: Vec<String> = mentioned
            .iter()
            .filter(|number| *number != "1" && !allowed.contains(*number))
            .cloned()
            .collect();

        for run in runs(text) {
            match run.split_into(&allowed) {
                Some(numbers) => mentioned.extend(numbers),
                None => extra_numbers.push(run.to_string()),
            }
        }

        Self {
            extra_numbers,
            unknown_names: unknown_names(text, &source),
            untranslated: untranslated(text, brief.language),
            missing: missing(text, &mentioned, brief),
            too_long: too_long(text, brief),
        }
    }

    pub fn is_clean(&self) -> bool {
        self.extra_numbers.is_empty() && self.penalty() == 0
    }

    /// Lower is better. An invented name is worse than any number of omissions.
    pub fn penalty(&self) -> usize {
        self.unknown_names.len() * 100
            + self.untranslated.len() * 10
            + self.missing.len() * 2
            + usize::from(self.too_long)
    }
}

fn source(brief: &Brief) -> Vec<String> {
    let mut source = vec![brief.kind.clone()];

    for field in &brief.fields {
        source.push(field.name.clone());
        source.push(field.value.clone());
    }

    source
}

fn missing(text: &str, mentioned: &BTreeSet<String>, brief: &Brief) -> Vec<String> {
    let text: Vec<String> = words(text).map(|word| word.text.to_lowercase()).collect();

    brief
        .fields
        .iter()
        .filter(|field| brief.length == Length::Normal || field.is_condition())
        .flat_map(|field| {
            // "Scratched, screen intact" has to keep both parts, or the text would hide a flaw.
            let parts: Vec<&str> = if field.is_condition() {
                field.value.split([',', ';', '.']).collect()
            } else {
                vec![&field.value]
            };

            parts
                .into_iter()
                .filter(|part| !mentions(&text, mentioned, &field.name, part))
                .map(|_| field.name.clone())
                .collect::<Vec<_>>()
        })
        .collect()
}

fn too_long(text: &str, brief: &Brief) -> bool {
    let flaws: usize = brief
        .fields
        .iter()
        .filter(|field| field.is_condition())
        .map(|field| field.value.chars().count())
        .sum();

    brief.length == Length::Short && text.chars().count() > SHORT_LENGTH + flaws
}

fn mentions(text: &[String], mentioned: &BTreeSet<String>, name: &str, value: &str) -> bool {
    let numbers = runs(value).iter().all(|run| run.is_covered_by(mentioned));

    let comparable = |value: &str| -> Vec<String> {
        words(value)
            .map(|word| word.text.to_lowercase())
            .filter(|word| word.chars().count() >= MEANINGFUL_LENGTH)
            // A translated word can't be compared with the original.
            .filter(|word| text.iter().any(|other| is_cyrillic(other) == is_cyrillic(word)))
            .collect()
    };

    // "Furnished: yes" has nothing to look for in its value, so look for the field's name.
    let mut expected = comparable(value);

    if expected.is_empty() && runs(value).is_empty() {
        expected = comparable(name);
    }

    numbers
        && (expected.is_empty()
            || expected
                .iter()
                .any(|word| text.iter().any(|other| same_word(word, other))))
}

fn unknown_names(text: &str, source: &[String]) -> Vec<String> {
    let known: Vec<String> = source
        .iter()
        .flat_map(|line| words(line))
        .map(|word| word.text.to_lowercase())
        .flat_map(|word| {
            if is_cyrillic(&word) {
                vec![latin(&word), word]
            } else {
                vec![word]
            }
        })
        .collect();
    let mut names = Vec::new();

    for word in words(text) {
        let capitalized = word.text.chars().next().is_some_and(char::is_uppercase);
        // Skips units and abbreviations such as "ГБ", along with the English "I".
        let abbreviation = word.text.chars().all(char::is_uppercase);

        if !capitalized || abbreviation || word.starts_sentence {
            continue;
        }

        let name = word.text.to_lowercase();

        if !known.iter().any(|other| same_word(other, &name)) && !names.contains(&word.text) {
            names.push(word.text);
        }
    }

    names
}

fn untranslated(text: &str, language: Language) -> Vec<String> {
    match language {
        Language::Russian => Vec::new(),
        Language::English => words(text)
            .map(|word| word.text)
            .filter(|word| is_cyrillic(word))
            .collect(),
    }
}

struct Word {
    text: String,
    starts_sentence: bool,
}

fn words(text: &str) -> impl Iterator<Item = Word> {
    let mut found = Vec::new();
    let mut word = String::new();
    let mut starts_sentence = true;

    for character in text.chars().chain([' ']) {
        if character.is_alphabetic() {
            word.push(character);
            continue;
        }

        if !word.is_empty() {
            found.push(Word {
                text: std::mem::take(&mut word),
                starts_sentence,
            });
            starts_sentence = false;
        }

        if matches!(character, '.' | '!' | '?' | ':' | ';' | '—' | '–' | '«' | '"' | '\n') {
            starts_sentence = true;
        } else if character.is_ascii_digit() {
            starts_sentence = false;
        }
    }

    found.into_iter()
}

fn is_cyrillic(word: &str) -> bool {
    word.chars()
        .any(|character| matches!(character, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'))
}

/// Spell a lowercase Russian name the way English texts do, so "Казань" matches "Kazan".
fn latin(word: &str) -> String {
    let mut latin = String::new();

    for (index, character) in word.chars().enumerate() {
        latin.push_str(match character {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' => "g",
            'д' => "d",
            'е' if index == 0 => "ye",
            'е' | 'э' => "e",
            'ё' => "yo",
            'ж' => "zh",
            'з' => "z",
            'и' => "i",
            'й' | 'ы' => "y",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' => "u",
            'ф' => "f",
            'х' => "kh",
            'ц' => "ts",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "shch",
            'ю' => "yu",
            'я' => "ya",
            _ => "",
        });
    }

    latin
}

/// Whether two lowercase words are the same apart from their endings, like "Казань" and "Казани".
fn same_word(one: &str, other: &str) -> bool {
    let shared = one.chars().zip(other.chars()).take_while(|(a, b)| a == b).count();
    let shorter = one.chars().count().min(other.chars().count());

    // Three-letter names like "Уфа" change their last letter too.
    shared
        >= if shorter <= 3 {
            shorter.min(2)
        } else {
            (shorter - 2).max(3)
        }
}

fn number_words(text: &str) -> impl Iterator<Item = String> {
    words(text).filter_map(|word| number_word(&word.text.to_lowercase()).map(str::to_owned))
}

fn number_word(word: &str) -> Option<&'static str> {
    let number = match word {
        "один" | "одна" | "одно" | "одного" | "одной" | "одному" | "одним" | "одну" | "one" | "single" => {
            "1"
        }
        "два" | "две" | "двух" | "двум" | "двумя" | "two" => "2",
        "три" | "трёх" | "трех" | "трём" | "трем" | "тремя" | "three" => "3",
        "четыре" | "четырёх" | "четырех" | "четырьмя" | "four" => "4",
        "пять" | "пяти" | "пятью" | "five" => "5",
        "шесть" | "шести" | "шестью" | "six" => "6",
        // Not "семью", which is also "family".
        "семь" | "семи" | "seven" => "7",
        "восемь" | "восьми" | "eight" => "8",
        "девять" | "девяти" | "nine" => "9",
        "десять" | "десяти" | "ten" => "10",
        // "Двухкомнатная", "трёхэтажный", and so on.
        _ if word.starts_with("однокомнат") => "1",
        _ if word.starts_with("двух") => "2",
        _ if word.starts_with("трёх") || word.starts_with("трех") => "3",
        _ if word.starts_with("четырёх") || word.starts_with("четырех") => "4",
        _ if word.starts_with("пятикомнат") || word.starts_with("пятиэтаж") => "5",
        _ => return None,
    };

    Some(number)
}

/// Digit groups with only spaces between them. "87 000" is one number, but "iPhone 13 128 GB" holds two.
#[derive(Debug, PartialEq, Eq)]
struct Run {
    groups: Vec<String>,
}

impl Run {
    /// Every number the run could stand for.
    fn readings(&self) -> Vec<String> {
        let groups = &self.groups;

        if let Some(number) = join(groups)
            && (groups.len() == 1 || groups.len() > 2 || groups[1] == "000")
        {
            return vec![number];
        }

        (0..groups.len())
            .flat_map(|start| (start + 1..=groups.len()).filter_map(move |end| join(&groups[start..end])))
            .collect()
    }

    /// Read the run as numbers from the data, or `None` when that's impossible.
    fn split_into(&self, allowed: &BTreeSet<String>) -> Option<Vec<String>> {
        split(&self.groups, allowed)
    }

    fn is_covered_by(&self, mentioned: &BTreeSet<String>) -> bool {
        // The minutes of "8:00" don't have to be repeated, "from 8 to 20" says the same.
        let covered = |number: &String| number == "0" || mentioned.contains(number);

        join(&self.groups).is_some_and(|number| covered(&number))
            || self.groups.iter().all(|group| covered(&normalize(group)))
            || split(&self.groups, mentioned).is_some()
    }
}

impl std::fmt::Display for Run {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.groups.join(" "))
    }
}

fn split(groups: &[String], allowed: &BTreeSet<String>) -> Option<Vec<String>> {
    if groups.is_empty() {
        return Some(Vec::new());
    }

    (1..=groups.len()).rev().find_map(|end| {
        let number = join(&groups[..end]).filter(|number| allowed.contains(number))?;
        let mut numbers = split(&groups[end..], allowed)?;
        numbers.push(number);

        Some(numbers)
    })
}

/// Join groups like "2", "350", "000" into one number, if that's how they could be read.
fn join(groups: &[String]) -> Option<String> {
    let (first, rest) = groups.split_first()?;

    if !rest.is_empty() {
        let thousands = |group: &String| group.split('.').next().is_some_and(|whole| whole.len() == 3);
        let decimals = groups[..groups.len() - 1].iter().any(|group| group.contains('.'));

        if first.len() > 3 || first.starts_with('0') || decimals || !rest.iter().all(thousands) {
            return None;
        }
    }

    Some(normalize(&groups.concat()))
}

fn normalize(number: &str) -> String {
    let number = if number.contains('.') {
        number.trim_end_matches('0').trim_end_matches('.')
    } else {
        number
    };
    let number = number.trim_start_matches('0');

    match number.chars().next() {
        None => "0".to_owned(),
        Some('.') => format!("0{number}"),
        Some(_) => number.to_owned(),
    }
}

fn runs(text: &str) -> Vec<Run> {
    let text: Vec<char> = text.chars().collect();
    let is_digit = |index: usize| text.get(index).is_some_and(char::is_ascii_digit);
    let is_letter = |index: usize| text.get(index).is_some_and(|character| character.is_alphabetic());
    let digits_from = |index: usize| (index..).take_while(|&index| is_digit(index)).count();
    let mut runs = Vec::new();
    let mut index = 0;

    while index < text.len() {
        if !is_digit(index) {
            index += 1;
            continue;
        }

        // The "2" of "54 м2" is a unit, not a number.
        let after_meter = index > 0 && matches!(text[index - 1], 'м' | 'm') && (index == 1 || !is_letter(index - 2));

        if after_meter && matches!(text[index], '2' | '3') && digits_from(index) == 1 {
            index += 1;
            continue;
        }

        let mut groups = Vec::new();

        loop {
            let length = digits_from(index);
            let mut group: String = text[index..index + length].iter().collect();
            index += length;

            // "87,000" and "2.350.000" separate thousands, "2,5" and "2.5" decimals.
            let separator = text
                .get(index)
                .copied()
                .filter(|character| matches!(character, ',' | '.'));

            if let Some(separator) = separator {
                let thousands = (0..)
                    .take_while(|step| {
                        text.get(index + step * 4) == Some(&separator) && digits_from(index + step * 4 + 1) == 3
                    })
                    .count();

                if length <= 3 && !group.starts_with('0') && (thousands > 1 || (thousands == 1 && separator == ',')) {
                    for _ in 0..thousands {
                        group.extend(&text[index + 1..index + 4]);
                        index += 4;
                    }
                } else if is_digit(index + 1) {
                    let decimals = digits_from(index + 1);
                    group.push('.');
                    group.extend(&text[index + 1..index + 1 + decimals]);
                    index += 1 + decimals;
                }
            }

            groups.push(group);

            let is_space = matches!(text.get(index), Some(' ' | '\u{a0}' | '\u{202f}' | '\u{2009}'));

            if !is_space || !is_digit(index + 1) {
                break;
            }

            index += 1;
        }

        runs.push(Run { groups });
    }

    runs
}

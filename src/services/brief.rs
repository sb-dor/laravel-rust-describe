use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// Everything the model may use to write a text.
#[derive(Clone, Debug)]
pub struct Brief {
    pub kind: String,
    pub language: Language,
    pub tone: Tone,
    pub length: Length,
    pub fields: Vec<Field>,
    /// The text the person already has, so they never get the same one twice.
    pub except: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: String,
    pub value: String,
}

impl Field {
    /// Whether the field describes the item's flaws. A short text may skip other details, but never these.
    pub fn is_condition(&self) -> bool {
        let name = self.name.to_lowercase();

        [
            "состоян",
            "дефект",
            "недостат",
            "поврежд",
            "condition",
            "defect",
            "flaw",
            "damage",
        ]
        .iter()
        .any(|stem| name.contains(stem))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
pub enum Language {
    #[serde(rename = "ru")]
    Russian,
    #[serde(rename = "en")]
    English,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Neutral,
    Friendly,
    Formal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Length {
    Normal,
    Short,
}

/// What the text offers, which decides how it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deal {
    Sale,
    Rent,
    Job,
}

impl Deal {
    /// Recognize the deal in what the person typed. Anything else is fine too, the model then opens the text itself.
    pub fn of(kind: &str) -> Option<Self> {
        let kind = kind.to_lowercase();
        let mentions = |stems: &[&str]| stems.iter().any(|stem| kind.contains(stem));

        if mentions(&["прода", "sale", "sell"]) {
            Some(Self::Sale)
        } else if mentions(&["аренд", "сда", "rent", "lease"]) {
            Some(Self::Rent)
        } else if mentions(&["ваканс", "работ", "job", "vacancy", "hiring"]) {
            Some(Self::Job)
        } else {
            None
        }
    }
}

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::{Map, Value};

use crate::services::brief::{Brief, Field, Language, Length, Tone};
use crate::services::describer::{Describer, Description, model_path};

const MAX_FIELDS: usize = 30;
const MAX_NAME: usize = 60;
const MAX_VALUE: usize = 300;

#[laravel::input]
#[validate(anyone)]
pub struct Describe {
    #[serde(rename = "type")]
    #[validate(required, max_length(100))]
    kind: String,
    language: Language,
    tone: Tone,
    #[validate(required, max_items(30))]
    data: Map<String, Value>,
    length: Option<Length>,
    /// The text to replace, when asking for another variant.
    #[validate(max_length(3000))]
    except: Option<String>,
}

pub async fn create() -> Page {
    inertia::render(
        "Descriptions/Create",
        props! {
            maxFields => MAX_FIELDS,
            maxName => MAX_NAME,
            maxValue => MAX_VALUE,
            modelReady => model_path().exists(),
        },
    )
}

pub async fn store(describer: Inject<Describer>, Valid(form): Valid<Describe>) -> laravel::Result<Json<Description>> {
    let brief = Brief {
        kind: form.kind,
        language: form.language,
        tone: form.tone,
        length: form.length.unwrap_or(Length::Normal),
        fields: fields(form.data)?,
        except: form.except,
    };

    Ok(Json(describer.describe(brief).await?))
}

/// Accept `{"Year": 2018}` as well as `{"Year": "2018"}`, and skip fields without a value.
fn fields(data: Map<String, Value>) -> laravel::Result<Vec<Field>> {
    let mut errors = InvalidInput::new();
    let mut fields = Vec::new();

    for (name, value) in data {
        let value = match value {
            Value::Null => continue,
            Value::String(value) => value,
            Value::Number(value) => value.to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Array(_) | Value::Object(_) => {
                errors.add(format!("data.{name}"), "Each value must be text or a number.");
                continue;
            }
        };
        // Line breaks separate the fields in the prompt, so they can't be part of one.
        let [name, value] = [name, value].map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "));

        if value.is_empty() {
            continue;
        }

        if name.is_empty() || name.chars().count() > MAX_NAME {
            errors.add("data", format!("Each name must have 1 to {MAX_NAME} characters."));
        } else if value.chars().count() > MAX_VALUE {
            errors.add(
                format!("data.{name}"),
                format!("Each value must have at most {MAX_VALUE} characters."),
            );
        } else {
            fields.push(Field { name, value });
        }
    }

    if errors.is_empty() && fields.is_empty() {
        errors.add("data", "Fill in at least one field.");
    }

    if errors.is_empty() {
        Ok(fields)
    } else {
        Err(errors.into())
    }
}

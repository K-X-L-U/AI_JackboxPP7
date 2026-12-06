use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;

use anyhow::{bail, ensure, Context, Result};
use serde::Deserialize;
use serde_json::Value;

use super::{Manifest, TreeKind};

const ROUNDS: [&str; 2] = ["Quiplash3Round1Question", "Quiplash3Round2Question"];
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const FIRST_CUSTOM_ID: u32 = 100_000;

pub struct Package {
    pub(super) files: BTreeMap<String, Vec<u8>>,
}

#[derive(Deserialize)]
struct Bundle {
    content: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Question {
    id: String,
    prompt: String,
    safety_quips: Vec<String>,
    x: bool,
    us: bool,
    includes_player_name: bool,
}

#[derive(Deserialize)]
struct QuestionData {
    fields: Vec<Field>,
}

#[derive(Deserialize)]
struct Field {
    n: String,
    t: String,
    v: String,
}

impl Package {
    pub fn load(
        root: &Path,
        backup: &Path,
        check_audio: impl Fn(&[u8]) -> Result<()>,
    ) -> Result<Self> {
        let manifest = Manifest::scan(root, TreeKind::Content)?;
        let mut files = BTreeMap::new();
        let mut expected = BTreeSet::new();

        for round in ROUNDS {
            let bundle = format!("{round}.jet");
            if !manifest.files.contains_key(&bundle) {
                continue;
            }
            let bytes = read_package_file(root, &bundle, &manifest)?;
            let original = fs::read(backup.join(&bundle)).with_context(|| bundle.clone())?;
            let ids = changed_questions(&original, &bytes).with_context(|| bundle.clone())?;
            expected.insert(bundle.clone());
            files.insert(bundle, bytes);

            for question in ids {
                let directory = format!("{round}/{}", question.id);
                let data = format!("{directory}/data.jet");
                let audio = format!("{directory}/prompt.ogg");
                let data_bytes = read_package_file(root, &data, &manifest)?;
                validate_data(&data_bytes, &question).with_context(|| data.clone())?;
                let audio_bytes = read_package_file(root, &audio, &manifest)?;
                check_audio(&audio_bytes).with_context(|| audio.clone())?;
                expected.extend([data.clone(), audio.clone()]);
                files.extend([(data, data_bytes), (audio, audio_bytes)]);
            }
        }

        ensure!(!files.is_empty(), "в пакете нет вопросов R1/R2");
        for path in manifest.files.keys() {
            ensure!(expected.contains(path), "лишний файл в пакете: {path}");
        }
        Ok(Self { files })
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}

fn read_package_file(root: &Path, relative: &str, manifest: &Manifest) -> Result<Vec<u8>> {
    let expected = manifest
        .files
        .get(relative)
        .with_context(|| format!("в пакете отсутствует {relative}"))?;
    let file = root.join(relative);
    let file = fs::File::open(&file).with_context(|| relative.to_owned())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_FILE_BYTES,
        "файл слишком велик: {relative}"
    );
    ensure!(
        super::hash_bytes(&bytes) == *expected,
        "пакет изменился при чтении: {relative}"
    );
    Ok(bytes)
}

fn changed_questions(original: &[u8], packed: &[u8]) -> Result<Vec<Question>> {
    let (original, original_metadata) = parse_bundle(original)?;
    let (packed, packed_metadata) = parse_bundle(packed)?;
    ensure!(
        original_metadata == packed_metadata,
        "изменены служебные поля списка"
    );
    ensure!(
        packed.content.len() >= original.content.len(),
        "из исходного списка удалены вопросы"
    );
    let mut seen = BTreeSet::new();
    let mut changed = Vec::new();
    for (index, row) in packed.content.into_iter().enumerate() {
        let old = original.content.get(index);
        let id = row
            .get("id")
            .and_then(Value::as_str)
            .context("нет строкового ID")?;
        ensure!(seen.insert(id.to_owned()), "дубликат ID {id}");
        if let Some(old) = old {
            ensure!(row["id"] == old["id"], "изменился порядок исходных ID");
            if &row == old {
                continue;
            }
        }
        let question: Question = serde_json::from_value(row)?;
        let id = numeric_id(&question.id)
            .context("ID должен быть десятичным числом без ведущих нулей")?;
        ensure!(
            old.is_some() || id >= FIRST_CUSTOM_ID,
            "новый ID ниже {FIRST_CUSTOM_ID}: {id}"
        );
        ensure!(
            question.x && !question.us && !question.includes_player_name,
            "неподдерживаемые флаги вопроса {id}"
        );
        ensure!(
            !question.prompt.trim().is_empty(),
            "пустой текст вопроса {id}"
        );
        ensure!(
            !question.safety_quips.is_empty()
                && question
                    .safety_quips
                    .iter()
                    .all(|text| !text.trim().is_empty() && !text.contains('|')),
            "некорректные safety quips вопроса {id}"
        );
        changed.push(question);
    }
    ensure!(!changed.is_empty(), "вопросы совпадают с исходными");
    Ok(changed)
}

fn parse_bundle(bytes: &[u8]) -> Result<(Bundle, serde_json::Map<String, Value>)> {
    let mut metadata: serde_json::Map<String, Value> = decode(bytes)?;
    let content = metadata.remove("content").context("нет массива content")?;
    Ok((
        Bundle {
            content: serde_json::from_value(content)?,
        },
        metadata,
    ))
}

fn validate_data(bytes: &[u8], question: &Question) -> Result<()> {
    let document: QuestionData = decode(bytes)?;
    let mut fields = BTreeMap::new();
    for field in document.fields {
        ensure!(
            fields.insert(field.n, (field.t, field.v)).is_none(),
            "дубликат поля data.jet"
        );
    }
    let quips = question.safety_quips.join("|");
    for (name, kind, value) in [
        ("HasPromptAudio", "B", "true"),
        ("HasJokeAudio", "B", "false"),
        ("PromptAudio", "A", "prompt"),
        ("PromptText", "S", question.prompt.as_str()),
        ("SafetyQuips", "S", quips.as_str()),
    ] {
        let Some((field_type, actual)) = fields.get(name) else {
            bail!("отсутствует поле {name}");
        };
        ensure!(
            field_type == kind && actual == value,
            "поле {name} не согласовано с пакетом"
        );
    }
    Ok(())
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(
        bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes),
    )?)
}

fn numeric_id(id: &str) -> Option<u32> {
    id.parse::<u32>()
        .ok()
        .filter(|value| value.to_string() == id)
}

pub(super) fn allowed_path(path: &str) -> bool {
    for round in ROUNDS {
        if path == format!("{round}.jet") {
            return true;
        }
        if let Some(rest) = path
            .strip_prefix(round)
            .and_then(|rest| rest.strip_prefix('/'))
        {
            if let Some((id, file)) = rest.split_once('/') {
                return numeric_id(id).is_some() && matches!(file, "data.jet" | "prompt.ogg");
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_disagreement_between_bundle_and_per_id_data() {
        let question: Question = serde_json::from_value(question("101")).unwrap();
        let data = json!({"fields": [
            {"n": "HasPromptAudio", "t": "B", "v": "true"},
            {"n": "HasJokeAudio", "t": "B", "v": "false"},
            {"n": "PromptAudio", "t": "A", "v": "prompt"},
            {"n": "PromptText", "t": "S", "v": "Different question"},
            {"n": "SafetyQuips", "t": "S", "v": "First|Second"}
        ]});
        let error = validate_data(&serde_json::to_vec(&data).unwrap(), &question).unwrap_err();
        assert!(error.to_string().contains("PromptText"));
    }

    #[test]
    fn rejects_removed_duplicate_and_unsafe_ids() {
        let original = json!({"content": [question("101")]});
        let original = serde_json::to_vec(&original).unwrap();
        for invalid in [
            json!({"content": []}),
            json!({"content": [question("101"), question("101")]}),
            json!({"content": [question("101"), question("../100000")]}),
        ] {
            assert!(changed_questions(&original, &serde_json::to_vec(&invalid).unwrap()).is_err());
        }
        let valid = json!({"content": [question("101"), question("100000")]});
        let changes = changed_questions(&original, &serde_json::to_vec(&valid).unwrap()).unwrap();
        assert_eq!(changes[0].id, "100000");
    }

    fn question(id: &str) -> Value {
        json!({
            "id": id, "prompt": "A new question", "safetyQuips": ["First", "Second"],
            "includesPlayerName": false, "x": true, "us": false
        })
    }
}

//! 离线词典：单词直接查 Open Dictionary 的 SQLite 词库，句子才交给模型。
//!
//! 词库是 Open Dictionary v2.0 的 `distribution_sqlite_v1` 打包（数据 CC BY-SA 4.0），
//! 放在 `glossa.exe` 同级的 `dictionary\openDictionary.sqlite`，只读打开，全程离线。

use std::path::{Path, PathBuf};

use turso::{Builder, Connection};

/// 词库文件名，放在 `glossa.exe` 同级的 `dictionary` 目录。
pub const DATABASE_FILE_NAME: &str = "openDictionary.sqlite";
/// 词库目录名，位于 `glossa.exe` 同级。
const DATABASE_DIR_NAME: &str = "dictionary";
/// 词库只收录英文词条；`entries_lookup_idx` 的第一列就是它，带上才能命中索引。
const HEADWORD_LANGUAGE_CODE: &str = "en";

/// 义项优先级；生僻义在界面上排最后。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Core,
    Common,
    Rare,
}

impl Priority {
    fn from_key(key: &str) -> Self {
        match key {
            "core" => Self::Core,
            "common" => Self::Common,
            _ => Self::Rare,
        }
    }
}

/// 一条释义：中文解释，外加可选的简短义项。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meaning {
    pub priority: Priority,
    /// 简短义项，例如“绳结”；词库允许为空。
    pub gloss: Option<String>,
    /// 中文解释，面板里显示的主要文字。
    pub explanation: String,
}

/// 一个词性下的全部内容。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PosGroup {
    /// 词库里的词性代号，例如 `noun`；显示时翻成中文。
    pub pos: String,
    pub meanings: Vec<Meaning>,
    pub forms: Vec<Form>,
    pub relations: Vec<Relation>,
}

/// 词形变化，例如复数、过去式。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub text: String,
    pub tags: Vec<String>,
}

/// 关系词；`kind` 是 `synonym`、`antonym` 这类代号。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    pub kind: String,
    pub word: String,
}

/// 一条音标；`region` 为 `US` 或 `UK`，认不出地区时为 `None`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pronunciation {
    pub region: Option<String>,
    pub ipa: String,
}

/// 一次查词的完整结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub headword: String,
    pub summary: String,
    pub pos_groups: Vec<PosGroup>,
    /// 英美音标，US 在前、UK 在后；缺失的不占位。
    pub pronunciations: Vec<Pronunciation>,
}

/// 查词失败的原因，直接展示给用户。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LookupError {
    /// 词库文件不存在或不是文件。
    Missing(String),
    /// 打不开词库或读取失败。
    Storage(String),
}

impl LookupError {
    pub fn message(&self) -> String {
        match self {
            Self::Missing(path) => format!(
                "没有找到词典文件 {path}；请把 {DATABASE_FILE_NAME} 放到 glossa.exe 同级的 {DATABASE_DIR_NAME} 目录"
            ),
            Self::Storage(reason) => format!("无法读取词典：{reason}"),
        }
    }
}

/// 词库文件路径：`glossa.exe` 同级的 `dictionary\openDictionary.sqlite`。
pub fn database_path() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|exe| {
        exe.parent()
            .map(|dir| dir.join(DATABASE_DIR_NAME).join(DATABASE_FILE_NAME))
    })
}

/// 判断输入是否该查词典：单个英文单词才查，句子和数字交给模型。
///
/// 允许连字符和撇号（`well-known`、`don't`），不接受空格、数字和汉字。
pub fn is_single_word(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut has_letter = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphabetic() {
            has_letter = true;
        } else if ch != '-' && ch != '\'' {
            return false;
        }
    }
    has_letter
}

/// 查词：打开 `glossa.exe` 同级的词库，取出一个词条；词库里没有时返回 `Ok(None)`。
pub fn lookup(word: &str) -> Result<Option<Entry>, LookupError> {
    let Some(path) = database_path() else {
        return Err(LookupError::Missing(DATABASE_FILE_NAME.to_owned()));
    };
    lookup_in(&path, word)
}

/// 在指定词库里查词；测试直接传临时文件路径。
pub fn lookup_in(path: &Path, word: &str) -> Result<Option<Entry>, LookupError> {
    let normalized = normalize(word);
    if normalized.is_empty() {
        return Ok(None);
    }
    if !path.is_file() {
        return Err(LookupError::Missing(path.display().to_string()));
    }
    // turso 的接口是异步的；查询本身很短，用一个临时单线程运行时跑完就丢。
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| LookupError::Storage(format!("无法启动查询运行时：{error}")))?;
    runtime.block_on(async {
        let database = Builder::new_local(&path.to_string_lossy())
            .read_only(true)
            .build()
            .await
            .map_err(|error| LookupError::Storage(error.to_string()))?;
        let connection = database
            .connect()
            .map_err(|error| LookupError::Storage(error.to_string()))?;
        let Some(entry_id) = find_entry(&connection, &normalized).await? else {
            return Ok(None);
        };
        load_entry(&connection, &entry_id).await.map(Some)
    })
}

/// 查词用的规范化：小写并去掉首尾空白，与词库的 `normalized_headword` 一致。
fn normalize(word: &str) -> String {
    word.trim().to_lowercase()
}

async fn find_entry(
    connection: &Connection,
    normalized: &str,
) -> Result<Option<String>, LookupError> {
    // 必须带上 headword_language_code：entries_lookup_idx 是 (headword_language_code,
    // normalized_headword)，只按后者过滤会退化成全表扫描（84212 行约 46 ms，命中索引约 0.1 ms）。
    let sql = "SELECT entry_id FROM entries WHERE headword_language_code = ?1 AND normalized_headword = ?2 LIMIT 1";
    let mut rows = connection
        .query(sql, [HEADWORD_LANGUAGE_CODE, normalized])
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    match rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        Some(row) => Ok(Some(text_column(&row, 0)?)),
        None => Ok(None),
    }
}

async fn load_entry(connection: &Connection, entry_id: &str) -> Result<Entry, LookupError> {
    let headword = scalar(
        connection,
        "SELECT headword FROM entries WHERE entry_id = ?1",
        entry_id,
    )
    .await?
    .unwrap_or_default();
    let summary = scalar(
        connection,
        "SELECT headword_summary FROM entries WHERE entry_id = ?1",
        entry_id,
    )
    .await?
    .unwrap_or_default();
    Ok(Entry {
        headword,
        summary,
        pos_groups: load_pos_groups(connection, entry_id).await?,
        pronunciations: load_pronunciations(connection, entry_id).await?,
    })
}

/// 取第一行第一列的文本；没有结果时返回 `None`。
async fn scalar(
    connection: &Connection,
    sql: &str,
    param: &str,
) -> Result<Option<String>, LookupError> {
    let mut rows = connection
        .query(sql, [param])
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    match rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        Some(row) => Ok(Some(text_column(&row, 0)?)),
        None => Ok(None),
    }
}

async fn load_pos_groups(
    connection: &Connection,
    entry_id: &str,
) -> Result<Vec<PosGroup>, LookupError> {
    let sql =
        "SELECT pos_group_index, pos FROM pos_groups WHERE entry_id = ?1 ORDER BY pos_group_index";
    let mut rows = connection
        .query(sql, [entry_id])
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    let mut groups = Vec::new();
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        let index = row
            .get::<i64>(0)
            .map_err(|error| LookupError::Storage(error.to_string()))?;
        let pos = text_column(&row, 1)?;
        groups.push(PosGroup {
            meanings: load_meanings(connection, entry_id, index).await?,
            forms: load_forms(connection, entry_id, index).await?,
            relations: load_relations(connection, entry_id, index).await?,
            pos,
        });
    }
    Ok(groups)
}

async fn load_meanings(
    connection: &Connection,
    entry_id: &str,
    pos_group_index: i64,
) -> Result<Vec<Meaning>, LookupError> {
    let sql = "SELECT priority, short_gloss, learner_explanation FROM meanings WHERE entry_id = ?1 AND pos_group_index = ?2 ORDER BY meaning_index";
    let params = [entry_id, &pos_group_index.to_string()];
    let mut rows = connection
        .query(sql, params)
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    let mut meanings = Vec::new();
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        meanings.push(Meaning {
            priority: Priority::from_key(&text_column(&row, 0)?),
            gloss: optional_text(&row, 1)?,
            explanation: text_column(&row, 2)?,
        });
    }
    Ok(meanings)
}

async fn load_forms(
    connection: &Connection,
    entry_id: &str,
    pos_group_index: i64,
) -> Result<Vec<Form>, LookupError> {
    let sql = "SELECT text, tags_json FROM pos_group_forms WHERE entry_id = ?1 AND pos_group_index = ?2 ORDER BY form_index";
    let params = [entry_id, &pos_group_index.to_string()];
    let mut rows = connection
        .query(sql, params)
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    let mut forms = Vec::new();
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        forms.push(Form {
            text: text_column(&row, 0)?,
            tags: parse_tags(&optional_text(&row, 1)?),
        });
    }
    Ok(forms)
}

async fn load_relations(
    connection: &Connection,
    entry_id: &str,
    pos_group_index: i64,
) -> Result<Vec<Relation>, LookupError> {
    let sql = "SELECT type, word FROM pos_group_relations WHERE entry_id = ?1 AND pos_group_index = ?2 ORDER BY relation_index";
    let params = [entry_id, &pos_group_index.to_string()];
    let mut rows = connection
        .query(sql, params)
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    let mut relations = Vec::new();
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        relations.push(Relation {
            kind: text_column(&row, 0)?,
            word: text_column(&row, 1)?,
        });
    }
    Ok(relations)
}

/// 音标按词性分组存放；这里合成一组，US 在前、UK 在后，同一个 IPA 只留一次。
async fn load_pronunciations(
    connection: &Connection,
    entry_id: &str,
) -> Result<Vec<Pronunciation>, LookupError> {
    let sql = "SELECT ipa, text, tags_json FROM pos_group_pronunciations WHERE entry_id = ?1 ORDER BY pos_group_index, pronunciation_index";
    let mut rows = connection
        .query(sql, [entry_id])
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    let mut found: Vec<Pronunciation> = Vec::new();
    while let Some(row) = rows
        .next()
        .await
        .map_err(|error| LookupError::Storage(error.to_string()))?
    {
        let Some(ipa) = optional_text(&row, 0)? else {
            continue;
        };
        let ipa = ipa.trim().to_owned();
        if ipa.is_empty() || found.iter().any(|known| known.ipa == ipa) {
            continue;
        }
        let mut tags = parse_tags(&optional_text(&row, 2)?);
        if let Some(text) = optional_text(&row, 1)? {
            tags.push(text);
        }
        found.push(Pronunciation {
            region: region_from_tags(&tags),
            ipa,
        });
    }
    found.sort_by_key(|item| match item.region.as_deref() {
        Some("US") => 0,
        Some("UK") => 1,
        _ => 2,
    });
    Ok(found)
}

/// 从 tags 里认出 US / UK；词库用 `General American`、`Received Pronunciation` 这类写法。
fn region_from_tags(tags: &[String]) -> Option<String> {
    for tag in tags {
        let lower = tag.to_lowercase();
        if lower.contains("general american") || lower == "us" || lower == "en-us" {
            return Some("US".to_owned());
        }
        if lower.contains("received pronunciation") || lower == "uk" || lower == "en-gb" {
            return Some("UK".to_owned());
        }
    }
    None
}

fn text_column(row: &turso::Row, index: usize) -> Result<String, LookupError> {
    row.get::<String>(index)
        .map_err(|error| LookupError::Storage(error.to_string()))
}

fn optional_text(row: &turso::Row, index: usize) -> Result<Option<String>, LookupError> {
    let value = row
        .get_value(index)
        .map_err(|error| LookupError::Storage(error.to_string()))?;
    Ok(match value {
        turso::Value::Text(text) => Some(text),
        _ => None,
    })
}

fn parse_tags(json: &Option<String>) -> Vec<String> {
    match json {
        Some(text) => parse_json_string_array(text),
        None => Vec::new(),
    }
}

/// 只认形如 `["a","b"]` 的字符串数组，避免为一个字段引入 JSON 依赖。
fn parse_json_string_array(text: &str) -> Vec<String> {
    let trimmed = text.trim();
    let Some(inner) = trimmed
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return Vec::new();
    };
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_string => escaped = true,
            '"' => {
                if in_string {
                    items.push(std::mem::take(&mut current));
                }
                in_string = !in_string;
            }
            _ if in_string => current.push(ch),
            _ => {}
        }
    }
    items
}

/// 词性代号翻成界面上的中文；认不出的原样返回。
pub fn pos_label(pos: &str) -> String {
    let label = match pos {
        "noun" => "名词",
        "verb" => "动词",
        "adj" | "adjective" => "形容词",
        "adv" | "adverb" => "副词",
        "pron" | "pronoun" => "代词",
        "prep" | "preposition" => "介词",
        "conj" | "conjunction" => "连词",
        "det" | "determiner" => "限定词",
        "num" | "numeral" => "数词",
        "intj" | "interjection" => "感叹词",
        "aux" | "auxiliary" => "助动词",
        "particle" => "小品词",
        "article" => "冠词",
        "phrase" => "短语",
        "name" | "proper noun" => "专有名词",
        "abbrev" | "abbreviation" => "缩写",
        "prefix" => "前缀",
        "suffix" => "后缀",
        other => return other.to_owned(),
    };
    label.to_owned()
}

/// 词形变化的标签翻成中文，例如 `plural` → `复数`。
pub fn form_tag_label(tag: &str) -> String {
    let label = match tag {
        "plural" => "复数",
        "singular" => "单数",
        "past" => "过去式",
        "past participle" => "过去分词",
        "present participle" => "现在分词",
        "participle" => "分词",
        "third-person singular" | "third-person-singular" => "第三人称单数",
        "present" => "现在时",
        "comparative" => "比较级",
        "superlative" => "最高级",
        other => return other.to_owned(),
    };
    label.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    /// 按 `distribution_sqlite_v1` 的列建一个最小词库，供查询测试使用。
    fn build_database(path: &Path) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            let database = Builder::new_local(&path.to_string_lossy())
                .build()
                .await
                .expect("create database");
            let connection = database.connect().expect("connect");
            for sql in SCHEMA {
                connection.execute(sql, ()).await.expect("schema");
            }
            connection
                .execute(
                    "INSERT INTO entries (entry_id, headword, normalized_headword, headword_summary, headword_language_code) VALUES ('e1', 'knot', 'knot', '名词：绳结或难题', 'en')",
                    (),
                )
                .await
                .expect("entry");
            connection
                .execute(
                    "INSERT INTO pos_groups (entry_id, pos_group_index, pos) VALUES ('e1', 1, 'noun')",
                    (),
                )
                .await
                .expect("pos group");
            connection
                .execute(
                    "INSERT INTO meanings (entry_id, pos_group_index, sense_id, meaning_index, priority, short_gloss, learner_explanation) VALUES ('e1', 1, 's1', 1, 'core', '绳结', '绳子绕成的结')",
                    (),
                )
                .await
                .expect("meaning");
            connection
                .execute(
                    "INSERT INTO pos_group_forms (entry_id, pos_group_index, form_index, text, tags_json) VALUES ('e1', 1, 1, 'knots', '[\"plural\"]')",
                    (),
                )
                .await
                .expect("form");
            connection
                .execute(
                    "INSERT INTO pos_group_relations (entry_id, pos_group_index, relation_index, type, word) VALUES ('e1', 1, 1, 'synonym', 'tie')",
                    (),
                )
                .await
                .expect("relation");
            connection
                .execute(
                    "INSERT INTO pos_group_pronunciations (entry_id, pos_group_index, pronunciation_index, ipa, tags_json) VALUES ('e1', 1, 1, 'nɑt', '[\"General American\"]')",
                    (),
                )
                .await
                .expect("us ipa");
            connection
                .execute(
                    "INSERT INTO pos_group_pronunciations (entry_id, pos_group_index, pronunciation_index, ipa, tags_json) VALUES ('e1', 1, 2, 'nɒt', '[\"Received Pronunciation\"]')",
                    (),
                )
                .await
                .expect("uk ipa");
        });
    }

    const SCHEMA: [&str; 7] = [
        "CREATE TABLE entries (entry_id TEXT PRIMARY KEY, headword TEXT NOT NULL, normalized_headword TEXT NOT NULL, headword_summary TEXT NOT NULL, headword_language_code TEXT NOT NULL)",
        "CREATE INDEX entries_lookup_idx ON entries (headword_language_code, normalized_headword)",
        "CREATE TABLE pos_groups (entry_id TEXT NOT NULL, pos_group_index INTEGER NOT NULL, pos TEXT NOT NULL)",
        "CREATE TABLE meanings (entry_id TEXT NOT NULL, pos_group_index INTEGER NOT NULL, sense_id TEXT NOT NULL, meaning_index INTEGER NOT NULL, priority TEXT NOT NULL, short_gloss TEXT, learner_explanation TEXT NOT NULL)",
        "CREATE TABLE pos_group_forms (entry_id TEXT NOT NULL, pos_group_index INTEGER NOT NULL, form_index INTEGER NOT NULL, text TEXT NOT NULL, tags_json TEXT NOT NULL)",
        "CREATE TABLE pos_group_relations (entry_id TEXT NOT NULL, pos_group_index INTEGER NOT NULL, relation_index INTEGER NOT NULL, type TEXT NOT NULL, word TEXT NOT NULL)",
        "CREATE TABLE pos_group_pronunciations (entry_id TEXT NOT NULL, pos_group_index INTEGER NOT NULL, pronunciation_index INTEGER NOT NULL, ipa TEXT, text TEXT, tags_json TEXT NOT NULL)",
    ];

    #[test]
    fn only_single_english_words_go_to_the_dictionary() {
        assert!(is_single_word("knot"));
        assert!(is_single_word("  Knot  "));
        assert!(is_single_word("well-known"));
        assert!(is_single_word("don't"));
        assert!(!is_single_word("a knot"));
        assert!(!is_single_word("2024"));
        assert!(!is_single_word("中文"));
        assert!(!is_single_word(""));
        assert!(!is_single_word("--"));
    }

    #[test]
    fn normalization_lowercases_and_trims() {
        assert_eq!(normalize("  Knot "), "knot");
    }

    #[test]
    fn priority_keeps_known_values_and_falls_back_to_rare() {
        assert_eq!(Priority::from_key("core"), Priority::Core);
        assert_eq!(Priority::from_key("common"), Priority::Common);
        assert_eq!(Priority::from_key("rare"), Priority::Rare);
        assert_eq!(Priority::from_key("unknown"), Priority::Rare);
    }

    #[test]
    fn json_string_arrays_are_parsed_without_a_json_dependency() {
        assert_eq!(parse_json_string_array("[]"), Vec::<String>::new());
        assert_eq!(
            parse_json_string_array(r#"["plural","past"]"#),
            vec!["plural".to_owned(), "past".to_owned()]
        );
        assert_eq!(
            parse_json_string_array(r#"["say \"hi\""]"#),
            vec![r#"say "hi""#.to_owned()]
        );
        assert!(parse_json_string_array("not json").is_empty());
    }

    #[test]
    fn region_is_recognized_from_general_american_and_received_pronunciation() {
        assert_eq!(
            region_from_tags(&["General American".to_owned()]),
            Some("US".to_owned())
        );
        assert_eq!(
            region_from_tags(&["Received Pronunciation".to_owned()]),
            Some("UK".to_owned())
        );
        assert_eq!(region_from_tags(&["other".to_owned()]), None);
    }

    #[test]
    fn missing_database_is_reported_as_missing_not_as_storage_error() {
        let error = lookup_in(Path::new("definitely-absent.sqlite"), "knot").unwrap_err();
        assert!(matches!(error, LookupError::Missing(_)), "{error:?}");
        assert!(error.message().contains("openDictionary.sqlite"));
        assert!(
            error.message().contains("dictionary"),
            "{}",
            error.message()
        );
    }

    #[test]
    fn database_path_sits_under_the_dictionary_directory() {
        let exe = std::env::current_exe().expect("current exe");
        let expected = exe
            .parent()
            .expect("exe dir")
            .join("dictionary")
            .join(DATABASE_FILE_NAME);
        assert_eq!(database_path().expect("database path"), expected);
    }

    #[test]
    fn lookup_returns_pos_meanings_forms_relations_and_both_phonetics() {
        let dir = TempDir::new("dict-lookup");
        let path = dir.path().join(DATABASE_FILE_NAME);
        build_database(&path);
        let entry = lookup_in(&path, "Knot")
            .expect("lookup works")
            .expect("knot exists");
        assert_eq!(entry.headword, "knot");
        assert_eq!(entry.pos_groups.len(), 1);
        let group = &entry.pos_groups[0];
        assert_eq!(group.pos, "noun");
        assert_eq!(group.meanings.len(), 1);
        assert_eq!(group.meanings[0].priority, Priority::Core);
        assert_eq!(group.meanings[0].gloss.as_deref(), Some("绳结"));
        assert_eq!(group.meanings[0].explanation, "绳子绕成的结");
        assert_eq!(group.forms.len(), 1);
        assert_eq!(group.forms[0].text, "knots");
        assert_eq!(group.forms[0].tags, vec!["plural".to_owned()]);
        assert_eq!(group.relations.len(), 1);
        assert_eq!(group.relations[0].kind, "synonym");
        assert_eq!(group.relations[0].word, "tie");
        // 英美两种音标都要拿到，US 排在前面。
        assert_eq!(entry.pronunciations.len(), 2);
        assert_eq!(entry.pronunciations[0].region.as_deref(), Some("US"));
        assert_eq!(entry.pronunciations[0].ipa, "nɑt");
        assert_eq!(entry.pronunciations[1].region.as_deref(), Some("UK"));
        assert_eq!(entry.pronunciations[1].ipa, "nɒt");
    }

    #[test]
    fn a_word_missing_from_the_database_is_not_an_error() {
        let dir = TempDir::new("dict-missing-word");
        let path = dir.path().join(DATABASE_FILE_NAME);
        build_database(&path);
        assert_eq!(lookup_in(&path, "absent").expect("lookup works"), None);
    }

    /// 查询条件必须能命中 `entries_lookup_idx`；漏掉语言列会退化成全表扫描。
    #[test]
    fn the_lookup_query_can_use_the_entries_index() {
        let dir = TempDir::new("dict-plan");
        let path = dir.path().join(DATABASE_FILE_NAME);
        build_database(&path);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        let plan = runtime.block_on(async {
            let database = Builder::new_local(&path.to_string_lossy())
                .build()
                .await
                .expect("open");
            let connection = database.connect().expect("connect");
            let sql = "EXPLAIN QUERY PLAN SELECT entry_id FROM entries WHERE headword_language_code = ?1 AND normalized_headword = ?2 LIMIT 1";
            let mut rows = connection
                .query(sql, [HEADWORD_LANGUAGE_CODE, "knot"])
                .await
                .expect("plan");
            let mut text = String::new();
            while let Some(row) = rows.next().await.expect("row") {
                text.push_str(&text_column(&row, 3).expect("detail"));
                text.push('\n');
            }
            text
        });
        assert!(plan.contains("USING INDEX"), "查询计划应命中索引：{plan}");
    }

    #[test]
    fn labels_translate_known_codes_and_pass_through_unknown_ones() {
        assert_eq!(pos_label("noun"), "名词");
        assert_eq!(pos_label("verb"), "动词");
        assert_eq!(pos_label("weird"), "weird");
        assert_eq!(form_tag_label("plural"), "复数");
        assert_eq!(form_tag_label("past participle"), "过去分词");
    }
}

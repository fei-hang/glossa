//! 词典面板：把词性、中文释义、词形变化和近反义词渲染进翻译窗口的输出区。

use rune::{Color, El, TextStyle, col, el, row, text};

use super::theme::{
    DICT_GROUP_GAP, DICT_HEADWORD, DICT_MEANING, DICT_NOTE, DICT_PHONETIC, DICT_POS, Palette,
};
use crate::dictionary::{self, Entry, Form, Meaning, PosGroup, Pronunciation, Relation};

/// 一个词条的全部内容；外层容器沿用 `dict-panel` 这个稳定 key。
pub fn entry_view(entry: &Entry, p: &Palette) -> El {
    let mut body = col().key("dict-panel").w_full().gap(6.0);
    body = body.child(header(entry, p));
    if !entry.summary.trim().is_empty() {
        body = body.child(selectable(
            entry.summary.clone(),
            "dict-summary",
            DICT_NOTE,
            p.t.text_secondary,
            p,
        ));
    }
    for group in &entry.pos_groups {
        body = body.child(pos_group(group, p));
    }
    body
}

/// 可选中复制的文字：输出区里的每一行都能选，包括灰色补充信息。
fn selectable(content: String, key: &str, font: TextStyle, color: Color, p: &Palette) -> El {
    text(content)
        .key(key)
        .font(font)
        .color(color)
        .wrap()
        .selectable(true)
        .selection_color(p.selection())
}

/// 词头一行：单词本身在左，查到的音标紧跟右侧，用灰色小字。
fn header(entry: &Entry, p: &Palette) -> El {
    let mut line = row()
        .key("dict-headword-row")
        .w_full()
        .items_center()
        .gap(8.0)
        .child(
            text(entry.headword.clone())
                .key("dict-headword")
                .font(DICT_HEADWORD)
                .color(p.t.text)
                .selectable(true)
                .selection_color(p.selection()),
        );
    // 音标属于这个词条，跟着词头走，不再单独放到输入与输出之间的那一行。
    if let Some(phonetics) = phonetics(&entry.pronunciations, p) {
        line = line.child(phonetics);
    }
    // 朗读按钮固定在词头行最右侧：音标在它左边，没有音标时也一样靠右。
    line = line
        .child(el().grow(1.0))
        .child(super::speak_button::button(
            "dict-speak",
            format!("朗读 {}", entry.headword),
            entry.headword.clone(),
            crate::speech::US_ENGLISH.to_owned(),
            p,
        ));
    line
}

/// 一个词性分组：标题、释义、词形变化、近反义词。
fn pos_group(group: &PosGroup, p: &Palette) -> El {
    let mut block = col()
        .key("dict-pos-group")
        .w_full()
        .gap(4.0)
        .pt(DICT_GROUP_GAP);
    block = block.child(selectable(
        dictionary::pos_label(&group.pos),
        "dict-pos",
        DICT_POS,
        p.accent,
        p,
    ));
    for (index, meaning) in visible_meanings(&group.meanings).into_iter().enumerate() {
        block = block.child(meaning_line(index + 1, meaning, p));
    }
    if let Some(forms) = forms_line(&group.forms, p) {
        block = block.child(forms);
    }
    if let Some(relations) = relations_line(&group.relations, p) {
        block = block.child(relations);
    }
    block
}

/// 每个词性最多显示这么多条释义；生僻义先折叠，避免面板被释义撑满。
const MAX_MEANINGS_PER_POS: usize = 4;

/// 按契约折叠生僻义：过滤后若一条不剩，就回退显示全部，不能出现空词性。
fn visible_meanings(meanings: &[Meaning]) -> Vec<&Meaning> {
    let mut visible: Vec<&Meaning> = meanings
        .iter()
        .filter(|meaning| meaning.priority != dictionary::Priority::Rare)
        .collect();
    if visible.is_empty() {
        visible = meanings.iter().collect();
    }
    visible.truncate(MAX_MEANINGS_PER_POS);
    visible
}

/// 一条释义：序号 + 简短义项（有则显示）+ 中文解释。
fn meaning_line(index: usize, meaning: &Meaning, p: &Palette) -> El {
    let mut line = row()
        .key("dict-meaning")
        .w_full()
        .gap(6.0)
        .items_start()
        .child(selectable(
            format!("{index}."),
            "dict-meaning-index",
            DICT_MEANING,
            p.t.text_secondary,
            p,
        ));
    let mut body = col().grow(1.0).min_w(0.0).gap(2.0);
    if let Some(gloss) = meaning
        .gloss
        .as_deref()
        .filter(|text| !text.trim().is_empty())
    {
        body = body.child(selectable(
            gloss.to_owned(),
            "dict-gloss",
            DICT_MEANING,
            p.t.text,
            p,
        ));
    }
    body = body.child(selectable(
        meaning.explanation.clone(),
        "dict-explanation",
        DICT_MEANING,
        p.t.text,
        p,
    ));
    line = line.child(body);
    if meaning.priority == dictionary::Priority::Rare {
        line = line.child(selectable(
            "生僻".to_owned(),
            "dict-rare",
            DICT_NOTE,
            p.t.text_secondary,
            p,
        ));
    }
    line
}

/// 词形变化：`复数 knots · 过去式 knotted`。
fn forms_line(forms: &[Form], p: &Palette) -> Option<El> {
    if forms.is_empty() {
        return None;
    }
    let text_line = forms
        .iter()
        .map(|form| {
            let tags = form
                .tags
                .iter()
                .map(|tag| dictionary::form_tag_label(tag))
                .collect::<Vec<_>>();
            if tags.is_empty() {
                form.text.clone()
            } else {
                format!("{} {}", tags.join("/"), form.text)
            }
        })
        .collect::<Vec<_>>()
        .join(" · ");
    Some(selectable(
        format!("词形：{text_line}"),
        "dict-forms",
        DICT_NOTE,
        p.t.text_secondary,
        p,
    ))
}

/// 近义词与反义词，按类型分组显示。
fn relations_line(relations: &[Relation], p: &Palette) -> Option<El> {
    let mut synonyms = Vec::new();
    let mut antonyms = Vec::new();
    let mut related = Vec::new();
    for relation in relations {
        match relation.kind.as_str() {
            "synonym" => synonyms.push(relation.word.clone()),
            "antonym" => antonyms.push(relation.word.clone()),
            "derived_term" | "related_term" => related.push(relation.word.clone()),
            _ => {}
        }
    }
    let mut parts = Vec::new();
    if !synonyms.is_empty() {
        parts.push(format!("近义词 {}", summarize(&synonyms)));
    }
    if !antonyms.is_empty() {
        parts.push(format!("反义词 {}", summarize(&antonyms)));
    }
    if !related.is_empty() {
        parts.push(format!("相关词 {}", summarize(&related)));
    }
    if parts.is_empty() {
        return None;
    }
    Some(selectable(
        parts.join(" · "),
        "dict-relations",
        DICT_NOTE,
        p.t.text_secondary,
        p,
    ))
}

/// 每组最多列 `MAX_RELATIONS` 个，其余折成“等 N 个”，避免面板被派生词刷满。
fn summarize(words: &[String]) -> String {
    const MAX_RELATIONS: usize = 6;
    if words.len() <= MAX_RELATIONS {
        return words.join("、");
    }
    format!(
        "{} 等 {} 个",
        words[..MAX_RELATIONS].join("、"),
        words.len()
    )
}

/// 词头右侧的音标：US、UK 各一条，缺哪个就不显示哪个，统一用灰色小字。
pub fn phonetics(items: &[Pronunciation], p: &Palette) -> Option<El> {
    if items.is_empty() {
        return None;
    }
    let mut line = row().key("dict-phonetics").gap(14.0).items_center();
    for item in items {
        // 词库里的 ipa 自带斜杠，这里只在缺失时补上。
        let phonetic = if item.ipa.starts_with('/') {
            item.ipa.clone()
        } else {
            format!("/{}/", item.ipa)
        };
        let label = match item.region.as_deref() {
            Some(region) => format!("{region} {phonetic}"),
            None => phonetic,
        };
        line = line.child(selectable(
            label,
            &phonetic_key(item.region.as_deref()),
            DICT_PHONETIC,
            p.t.text_secondary,
            p,
        ));
    }
    Some(line)
}

/// 音标元素的稳定 key：`dict-phonetic-US`、`dict-phonetic-UK`，认不出地区时统一为 other。
fn phonetic_key(region: Option<&str>) -> String {
    match region {
        Some(region) => format!("dict-phonetic-{region}"),
        None => "dict-phonetic-other".to_owned(),
    }
}

use std::{
    fs,
    path::{Path, PathBuf},
};

/// Alt klasörler dahil tüm .md dosyaları; gizli klasörler ve sembolik linkler atlanır.
pub fn notes(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|x| x == "md") {
            out.push(path);
        }
    }
}

pub fn name(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// `[[hedef]]`, `[[hedef|takma ad]]`, `[[hedef#başlık]]` içindeki hedefler.
pub fn links(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .split("[[")
        .skip(1)
        .filter_map(|part| part.split_once("]]"))
        .map(|(inner, _)| inner.split(['|', '#']).next().unwrap_or("").trim().to_string())
        .filter(|s| !s.is_empty() && !s.contains('\n'))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Metindeki `#etiket`ler.
pub fn tags(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .split_whitespace()
        .filter_map(|w| w.strip_prefix('#'))
        .map(|w| w.trim_end_matches(|c: char| !c.is_alphanumeric()).to_string())
        .filter(|w| w.starts_with(|c: char| c.is_alphabetic()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Kod blokları dışındaki başlıklar.
pub fn outline(text: &str) -> Vec<String> {
    let mut code = false;
    text.lines()
        .filter(|line| {
            if line.starts_with("```") {
                code = !code;
            }
            !code && line.starts_with('#') && line.trim_start_matches('#').starts_with(' ')
        })
        .map(str::to_string)
        .collect()
}

pub fn rename_links(text: &str, old: &str, new: &str) -> String {
    ["]]", "|", "#"].iter().fold(text.to_string(), |t, end| {
        t.replace(&format!("[[{old}{end}"), &format!("[[{new}{end}"))
    })
}

/// Dosya başındaki `---` bloğundaki özellikler. Listeler virgülle birleştirilir.
pub fn properties(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next() != Some("---") {
        return Vec::new();
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line == "---" {
            return out;
        }
        if let Some(item) = line.trim_start().strip_prefix("- ") {
            if let Some((_, value)) = out.last_mut() {
                if !value.is_empty() {
                    value.push_str(", ");
                }
                value.push_str(item.trim());
            }
        } else if let Some((key, value)) = line.split_once(':') {
            out.push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    // Kapanış yoksa bu bir özellik bloğu değildir.
    Vec::new()
}

#[cfg(test)]
mod tests {
    #[test]
    fn properties() {
        let found = super::properties("---\na: 1\ntags:\n  - x\n  - y\n---\nmetin");
        let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(found, [pair("a", "1"), pair("tags", "x, y")]);
        assert!(super::properties("---\na: 1").is_empty());
    }

    #[test]
    fn wikilinks() {
        let found = super::links("[[B|x]] [[A#y]] [[A]] [[]] [[açık");
        assert_eq!(found, ["A", "B"]);
    }

    #[test]
    fn tags_outline_rename() {
        let text = "# Bir\n#etiket, #2\n```\n# kod\n```";
        assert_eq!(super::tags(text), ["etiket"]);
        assert_eq!(super::outline(text), ["# Bir"]);
        assert_eq!(super::rename_links("[[a|x]] [[ab]]", "a", "c"), "[[c|x]] [[ab]]");
    }
}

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

#[cfg(test)]
mod tests {
    #[test]
    fn wikilinks() {
        let found = super::links("[[B|x]] [[A#y]] [[A]] [[]] [[açık");
        assert_eq!(found, ["A", "B"]);
    }
}

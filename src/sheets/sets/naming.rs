//! Expand fields once, so braces in project or view names remain literal.
use super::{Page, Project, SheetSet};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const DEFAULT: &str = "{page} - {number} - {name}";
pub const PROJECT: &str = "{project}-{number}-{name}";

fn expand(rule: &str, mut value: impl FnMut(&str) -> String) -> Result<String, &'static str> {
    if rule.len() > 256 || rule.chars().any(char::is_control) {
        return Err("Use a single line up to 256 bytes");
    }
    let mut rest = rule;
    let mut out = String::new();
    let mut dynamic = false;
    while let Some((literal, tail)) = rest.split_once('{') {
        if literal.contains('}') {
            return Err("Unexpected } in filename");
        }
        let (field, next) = tail
            .split_once('}')
            .ok_or("Close the filename field with }")?;
        match field {
            "number" | "name" | "page" => dynamic = true,
            "project" | "set" => (),
            _ => return Err("Use {project}, {set}, {number}, {name} or {page}"),
        }
        out.push_str(literal);
        out.push_str(&value(field));
        rest = next;
    }
    if rest.contains('}') {
        return Err("Unexpected } in filename");
    }
    if !dynamic {
        return Err("Include {page}, {number} or {name} in the filename");
    }
    out.push_str(rest);
    Ok(out)
}

pub fn validate(rule: &str) -> Result<(), &'static str> {
    expand(rule, |_| String::new()).map(drop)
}

fn component(value: &str) -> String {
    let mut safe = String::new();
    for c in value.chars() {
        if safe.len() + c.len_utf8() > 200 {
            break;
        }
        safe.push(if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
            '-'
        } else {
            c
        });
    }
    let trimmed = safe.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        "Untitled".into()
    } else {
        trimmed.to_string()
    }
}
fn project_name(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub fn filename(
    project: &Project,
    path: &Path,
    set: &str,
    rule: &str,
    page: Page,
    i: usize,
) -> Result<String, &'static str> {
    let name = expand(rule, |field| match field {
        "project" => project_name(path),
        "set" => set.into(),
        "number" => format!("A-{}", page.number(project)),
        "page" => format!("{:03}", i + 1),
        "name" => match page {
            Page::Plan(level) => project.levels[level].title(level),
            Page::Elevation(d) => format!("{} elevation", d.name()),
            Page::Section(id) => format!("Section S{id}"),
            Page::View(_) => project.views[page.number(project) - 701].name.clone(),
        },
        _ => unreachable!(),
    })?;
    Ok(format!("{}.pdf", component(name.trim_end_matches(".pdf"))))
}

fn unique<T>(
    base: &str,
    ext: &str,
    mut create: impl FnMut(String) -> io::Result<T>,
) -> io::Result<T> {
    for n in 0u64.. {
        let suffix = if n == 0 {
            String::new()
        } else {
            format!(" ({n})")
        };
        match create(format!("{base}{suffix}{ext}")) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            result => return result,
        }
    }
    unreachable!()
}

pub fn export(
    project: &Project,
    set: &SheetSet,
    rule: &str,
    path: &Path,
    dir: &Path,
) -> io::Result<PathBuf> {
    let render = super::renderer(project, set);
    fs::create_dir_all(dir)?;
    let folder = component(&format!("{} - {}", project_name(path), set.name));
    let dest = unique(&folder, "", |name| {
        let p = dir.join(name);
        fs::create_dir(&p)?;
        Ok(p)
    })?;
    let mut created = Vec::new();
    let result = set.pages.iter().enumerate().try_for_each(|(i, &page)| {
        let name = filename(project, path, &set.name, rule, page, i).map_err(io::Error::other)?;
        let mut file = unique(name.strip_suffix(".pdf").unwrap(), ".pdf", |name| {
            let target = dest.join(name);
            let file = fs::File::create_new(&target)?;
            created.push(target);
            Ok(file)
        })?;
        file.write_all(&super::super::document(1, |_| render(i)))
    });
    if let Err(e) = result {
        for file in created {
            let _ = fs::remove_file(file);
        }
        let _ = fs::remove_dir(&dest);
        return Err(e);
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filename_fields_are_literal_safe_and_bounded() {
        let mut p = Project::load("examples/views.json".as_ref()).unwrap();
        p.views[2].name = "../北:{page}/A".into();
        let name =
            |rule| filename(&p, Path::new("Town.json"), "East", rule, Page::View(23), 1).unwrap();
        assert_eq!(name(PROJECT), "Town-A-703-..-北-{page}-A.pdf");
        assert_eq!(name("../../{name}.pdf"), "-..-..-北-{page}-A.pdf");
        assert!(name("{name}").len() <= 204);
        assert_eq!(component(&"北".repeat(120)).len(), 198);
        for rule in ["", "{set}", "{name", "name}", "{file}", "{number}\n"] {
            assert!(validate(rule).is_err());
        }
    }
    #[test]
    fn colliding_names_get_distinct_files() {
        let mut p = Project::load("examples/views.json".as_ref()).unwrap();
        p.views[2].name = "Ground".into();
        let dir = std::env::temp_dir().join(format!("cc-names-{}", std::process::id()));
        let dest = export(&p, &p.sheet_sets[0], "{name}", Path::new("P.json"), &dir).unwrap();
        for (name, reference) in [("Ground.pdf", "A-703"), ("Ground (1).pdf", "A-101")] {
            assert!(
                fs::read_to_string(dest.join(name))
                    .unwrap()
                    .contains(reference)
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }
}

//! Destinations are resolved against the actual print order, never a drawing number.
use super::sets::Page;
use std::fmt::Write;

pub(super) struct Marker {
    target: Page,
    rect: [f64; 4],
}

impl Marker {
    // The name and signed height share one destination.
    pub fn datum(target: Page, x: f64, y: f64) -> Self {
        Self {
            target,
            rect: [x - 1., y - 4.8, x + 35., y + 4.8],
        }
    }

    pub fn label(target: Page, x: f64, y: f64, size: f64, label: &str) -> Self {
        // Widths of Helvetica Bold section/level characters, in ems. Add
        // padding around the baseline for both mouse and touch selection.
        let width = label
            .chars()
            .map(|c| match c {
                ' ' | '.' | '/' | 'i' | 'l' => 0.278,
                '0'..='9' | 'a' | 'c' | 'e' | 's' | 'v' | 'x' | 'y' => 0.556,
                '-' => 0.333,
                'm' | 'M' => 0.833,
                'w' | 'W' => 0.944,
                _ => 0.722,
            })
            .sum::<f64>()
            * size;
        Self {
            target,
            rect: [
                x - 0.8,
                y - size * 0.32 - 0.45,
                (x + width + 0.8).min(420.),
                y + size + 0.45,
            ],
        }
    }
    pub fn annotation(&self, pages: &[Page], files: Option<&[String]>) -> Option<String> {
        let i = pages.iter().position(|p| *p == self.target)?;
        let action = if let Some(files) = files {
            let name = &files[i];
            let mut bytes = String::new();
            for b in name.as_bytes() {
                write!(bytes, "{b:02X}").unwrap();
            }
            let unicode = unicode(name);
            format!(
                "/A << /S /GoToR /F << /Type /Filespec /F <{bytes}> /UF {unicode} >> /D [0 /Fit] >>"
            )
        } else {
            format!("/Dest [{} 0 R /Fit]", page_id(i))
        };
        let [l, b, r, t] = self.rect.map(|mm| mm * 72. / 25.4);
        Some(format!(
            "<< /Type /Annot /Subtype /Link /Rect [{l:.3} {b:.3} {r:.3} {t:.3}] /Border [0 0 0] {action} >>"
        ))
    }
}

fn unicode(value: &str) -> String {
    let mut out = String::from("<FEFF");
    for unit in value.encode_utf16() {
        write!(out, "{unit:04X}").unwrap();
    }
    out.push('>');
    out
}

pub(super) fn page_id(index: usize) -> usize {
    5 + 2 * index
}

pub(super) fn bookmarks(objects: &mut Vec<String>, titles: &[String]) {
    if titles.len() < 2 {
        return;
    }
    let root = objects.len() + 1;
    let first = root + 1;
    let count = titles.len();
    let last = root + count;
    objects[0] = format!("<< /Type /Catalog /Pages 2 0 R /Outlines {root} 0 R >>");
    objects.push(format!(
        "<< /Type /Outlines /First {first} 0 R /Last {last} 0 R /Count {count} >>"
    ));
    for (i, title) in titles.iter().enumerate() {
        let id = first + i;
        let mut item = format!(
            "<< /Title {} /Parent {root} 0 R /Dest [{} 0 R /Fit]",
            unicode(title),
            page_id(i)
        );
        if id > first {
            write!(item, " /Prev {} 0 R", id - 1).unwrap();
        }
        if id < last {
            write!(item, " /Next {} 0 R", id + 1).unwrap();
        }
        item.push_str(" >>");
        objects.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Project, sheets::sets};
    #[test]
    fn markers_follow_print_order_and_skip_missing_targets() {
        let p = Project::load("examples/sections.json".as_ref()).unwrap();
        let mut set = sets::SheetSet {
            id: 22,
            name: "Links".into(),
            file_rule: None,
            pages: vec![
                Page::Section(20),
                Page::Plan(1),
                Page::Plan(0),
                Page::Section(19),
            ],
        };
        let read = |set: &sets::SheetSet| String::from_utf8(sets::pdf(&p, set)).unwrap();
        let all = read(&set);
        assert_eq!(all.matches("/Subtype /Link").count(), 8);
        for id in [5, 7, 9, 11] {
            assert_eq!(
                all.matches(&format!("/Border [0 0 0] /Dest [{id} 0 R /Fit]"))
                    .count(),
                2
            );
        }
        set.pages.truncate(2);
        let partial = read(&set);
        assert_eq!(partial.matches("/Subtype /Link").count(), 2);
        assert!(partial.contains("/Border [0 0 0] /Dest [5 0 R /Fit]"));
        assert!(partial.contains("/Border [0 0 0] /Dest [7 0 R /Fit]"));
        set.pages.remove(0);
        let plan = read(&set);
        assert!(plan.contains("S19 N / A-301"));
        assert!(!plan.contains("/Annots") && !plan.contains("/Outlines"));
    }
}

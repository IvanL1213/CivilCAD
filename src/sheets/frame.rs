//! A3 drawing field and right-hand title block. All dimensions are paper mm.
use super::text;
use crate::metadata::{Logo, Metadata};
const INK: &str = "0 0 0";
use std::fmt::Write;

pub(super) const PLAN_SIZE: [f64; 2] = [322., 230.];
pub(super) const VERTICAL_SIZE: [f64; 2] = [270., 206.];

pub(super) fn start() -> String {
    // Isolate drawing styles and keep imported linework out of the title block.
    format!(
        "q 2.83464567 0 0 2.83464567 0 0 cm\n{INK} RG 0.20 w 10 10 400 277 re S 354 10 m 354 287 l S\nq 10 10 344 277 re W n\n"
    )
}

pub(super) struct Block<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub detail: &'a str,
    pub scale: Option<u32>,
    pub key: &'a [(&'a str, &'a str)],
    pub notes: &'a [&'a str],
}

// Standard PDF Helvetica advances for printable ASCII, in thousandths of an em.
const NORMAL: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];
pub(super) fn width(s: &str, bold: bool) -> f64 {
    let table = if bold { &BOLD } else { &NORMAL };
    s.chars()
        .map(|c| {
            table
                .get((c as usize).wrapping_sub(32))
                .copied()
                .unwrap_or(1000) as f64
                / 1000.
        })
        .sum()
}

// Centre within the cell, compressing horizontally only when the text would overrun.
pub(super) fn cell(o: &mut String, l: f64, r: f64, y: f64, size: f64, bold: bool, s: &str) {
    if s.is_empty() {
        return;
    }
    let w = width(s, bold) * size;
    let fit = ((r - l - 0.8) / w).min(1.);
    let x = (l + r - w * fit) / 2.;
    writeln!(o, "q {fit:.5} 0 0 1 {x:.4} {y:.4} cm").unwrap();
    if s.is_ascii() {
        text(o, 0., 0., size, bold, INK, s);
    } else {
        o.push_str("/Span << /ActualText <FEFF");
        for code in s.encode_utf16() {
            write!(o, "{code:04X}").unwrap();
        }
        let font = if bold { "B" } else { "R" };
        write!(o, "> >> BDC\n0 g BT /{font} {size} Tf <").unwrap();
        for ch in s.chars() {
            let b = match ch {
                ' '..='~' | '\u{a0}'..='ÿ' => ch as u8,
                '–' => 150,
                '—' => 151,
                '’' => 146,
                '‘' => 145,
                '“' => 147,
                '”' => 148,
                '…' => 133,
                _ => b'?',
            };
            write!(o, "{b:02X}").unwrap();
        }
        o.push_str("> Tj ET\nEMC\n");
    }
    o.push_str("Q\n");
}

fn title(o: &mut String, y: f64, size: f64, s: &str) {
    if width(s, false) * size <= 50. {
        cell(o, 357., 407., y, size, false, s);
        return;
    }
    let split = s
        .char_indices()
        .skip(1)
        .map(|(i, _)| s.split_at(i))
        .min_by(|&a, &b| {
            let cost = |(l, r): (&str, &str)| {
                width(l, false).max(width(r, false)) + if r.starts_with(' ') { 0. } else { 3. }
            };
            cost(a).total_cmp(&cost(b))
        });
    if let Some((a, b)) = split {
        cell(o, 357., 407., y + size * 0.6, size, false, a);
        cell(o, 357., 407., y - size * 0.6, size, false, b.trim_start());
    }
}

fn logo(o: &mut String, id: usize, img: &Logo, x: f64, y: f64, w: f64, h: f64) {
    let (iw, ih) = (img.width, img.height);
    let scale = (w / iw as f64).min(h / ih as f64);
    let (a, b) = (scale * iw as f64, scale * ih as f64);
    writeln!(
        o,
        "q {a:.4} 0 0 {b:.4} {:.4} {:.4} cm /Logo{id} Do Q",
        x + (w - a) / 2.,
        y + (h - b) / 2.
    )
    .unwrap();
}
fn rule(o: &mut String, y: f64, weight: f64) {
    writeln!(o, "{weight} w 357 {y} m 407 {y} l S").unwrap();
}
fn label(o: &mut String, y: f64, s: &str) {
    text(o, 357.6, y, 1.75, false, INK, s);
}
fn revisions(o: &mut String, m: &Metadata) {
    let edges = [357., 362.5, 367., 372., 377., 387.5, 407.];
    let row = |o: &mut String, y, values: [&str; 6]| {
        for (pair, s) in edges.windows(2).zip(values) {
            cell(o, pair[0], pair[1], y, 1.75, false, s);
        }
    };
    for i in 0..=6 {
        rule(o, 115. + 4.5 * i as f64, 0.13);
    }
    for x in edges {
        writeln!(o, "{x} 115 m {x} 142 l S").unwrap();
    }
    row(
        o,
        116.6,
        ["Rev", "By", "Chkd", "App", "Date", "Description"],
    );
    for (i, r) in m.revisions.iter().rev().take(5).rev().enumerate() {
        row(
            o,
            121.1 + 4.5 * i as f64,
            [
                &r.code,
                &r.by,
                &r.checked,
                &r.approved,
                &r.date,
                &r.description,
            ],
        );
    }
}

impl Block<'_> {
    pub fn finish(
        &self,
        mut out: String,
        m: &Metadata,
        index: usize,
        count: usize,
        number: usize,
    ) -> String {
        out.push_str("Q\n0 G 0 g\n");
        let o = &mut out;
        let mut top = 281.;
        if !self.key.is_empty() {
            text(o, 357., top, 2.5, true, INK, "Key");
            for &(color, name) in self.key {
                top -= 6.;
                writeln!(o, "{color} rg 357 {top} 7 2 re f").unwrap();
                text(o, 366., top, 2.2, false, INK, name);
            }
            rule(o, top - 4., 0.15);
            top -= 10.;
        }
        text(o, 357., top, 2.5, true, INK, "Notes");
        for (i, note) in self.notes.iter().enumerate() {
            top -= 5.5;
            text(o, 357., top, 2.1, false, INK, &format!("{}.", i + 1));
            text(o, 361., top, 2.1, false, INK, note);
        }
        if let Some(scale) = self.scale {
            text(
                o,
                357.,
                154.,
                2.,
                false,
                INK,
                "Scale in metres at 100% print size",
            );
            o.push_str("0 g 0.15 w 358 150 40 1.5 re S 358 150 10 1.5 re f 378 150 10 1.5 re f\n");
            for i in [0, 1, 2, 4] {
                let x = 358. + 10. * i as f64;
                cell(
                    o,
                    x - 5.,
                    x + 5.,
                    146.5,
                    1.9,
                    false,
                    &format!("{}", f64::from(scale * i) / 100.),
                );
            }
        }
        revisions(o, m);
        rule(o, 112., 0.45);
        label(o, 109., "Client");
        let left = if let Some(img) = &m.logos[0] {
            if m.client.is_empty() && m.contact.is_empty() {
                logo(o, 0, img, 358., 98., 48., 10.);
            } else {
                logo(o, 0, img, 358., 98., 14., 10.);
            }
            373.
        } else {
            357.
        };
        cell(
            o,
            left,
            407.,
            if m.contact.is_empty() { 102. } else { 103.5 },
            3.3,
            true,
            &m.client,
        );
        cell(o, left, 407., 99., 1.95, false, &m.contact);
        rule(o, 96., 0.15);
        label(o, 93., "Consultant");
        if let Some(img) = &m.logos[1] {
            if m.consultant.is_empty() {
                logo(o, 1, img, 358., 82., 48., 10.);
            } else {
                logo(o, 1, img, 384., 82., 22., 10.);
                cell(o, 357., 383., 86., 2.4, true, &m.consultant);
            }
        } else {
            cell(o, 357., 407., 86., 2.8, true, &m.consultant);
        }
        rule(o, 80., 0.15);
        label(o, 77., "Project");
        title(o, 70., 2.8, &m.project.to_uppercase());
        rule(o, 64., 0.15);
        label(o, 61., "Drawing");
        cell(o, 357., 407., 57.5, 2.5, false, self.kind);
        title(o, 51., 3.4, self.title);
        cell(o, 357., 407., 44.5, 2.1, false, self.detail);
        rule(o, 42., 0.15);
        label(o, 39.5, "Suitability");
        cell(o, 357., 367., 35.5, 2.7, false, &m.suitability);
        cell(o, 368., 407., 35.5, 2.7, false, &m.status.to_uppercase());
        let current = m.revisions.last();
        for (i, (name, value)) in [
            ("Drawn by", current.map(|r| &r.by)),
            ("Checked by", current.map(|r| &r.checked)),
            ("Approved by", current.map(|r| &r.approved)),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 34. - 4. * i as f64;
            rule(o, y, 0.13);
            label(o, y - 2.8, name);
            if let Some(s) = value {
                cell(o, 371., 382., y - 2.8, 2., false, s);
            }
        }
        text(o, 384., 31.2, 1.75, false, INK, "Date");
        if let Some(r) = current {
            cell(o, 391., 407., 31.2, 2., false, &r.date);
        }
        rule(o, 22., 0.13);
        let scale = self.scale.map_or_else(
            || "A3   /   Not to scale".into(),
            |v| format!("SCALE   1:{v}   /   A3"),
        );
        cell(o, 357., 382., 19.2, 1.95, false, &scale);
        cell(
            o,
            382.,
            407.,
            19.2,
            1.95,
            false,
            &format!("SHEET {} OF {count}", index + 1),
        );
        rule(o, 18., 0.45);
        o.push_str("0.15 w 396 18 m 396 10 l S\n");
        label(o, 15.6, "Drawing No.");
        text(o, 397., 15.6, 1.75, false, INK, "Revision");
        text(o, 357.6, 11.5, 3.6, false, INK, &format!("A-{number:03}"));
        if let Some(r) = current {
            cell(o, 396., 407., 11.5, 3.3, false, &r.code);
        }
        o.push_str("Q\n");
        out
    }
}

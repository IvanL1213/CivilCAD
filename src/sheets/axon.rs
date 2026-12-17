//! A3 vector views consume the same ordered, clipped surfaces as 3D picking.
//! Selection outlines, temporary controls and handles never reach the page.
use super::{document, sheet_frame, text};
use crate::{
    axon::{Projection, View, VisualStyle},
    model::Project,
    views::SavedView,
};
use glam::Vec2;
use std::fmt::Write;

pub struct Sheet<'a> {
    pub title: &'a str,
    pub projection: &'a Projection,
    pub view: View,
    pub level: usize,
    pub style: VisualStyle,
    pub window: Option<(Vec2, Vec2)>,
}
impl Sheet<'_> {
    fn page(&self, index: usize, count: usize, number: usize) -> String {
        let mut out = sheet_frame();
        let bounds = self.projection.bounds_matching(|_| true);
        if let Some((lo, hi)) = self.window.or(bounds) {
            let size = (hi - lo).max(Vec2::splat(0.0001));
            let scale = (376. / size.x).min(224. / size.y);
            let center = (lo + hi) * 0.5;
            let map = |p: Vec2| {
                (Vec2::new(210., 164.) + (p - center) * Vec2::new(scale, -scale)).to_array()
            };
            let [x, y] = map(Vec2::new(lo.x, hi.y));
            let w = size.x * scale;
            let h = size.y * scale;
            // A visible-window export preserves the viewport aspect ratio.
            out.push_str("q 1 J 1 j\n");
            if self.window.is_some() {
                writeln!(out, "{x:.4} {y:.4} {w:.4} {h:.4} re W n").unwrap();
            }
            if self.style == VisualStyle::Xray {
                out.push_str("/XR gs\n");
            }
            for face in &self.projection.faces {
                let active = face.level == self.level;
                let shade = if self.style == VisualStyle::HiddenLine {
                    1.
                } else if active {
                    [0.72, 0.51, 0.95, 0.43, 0.79][face.shade]
                } else {
                    [0.82, 0.69, 0.97, 0.65, 0.88][face.shade]
                };
                writeln!(out, "{shade:.2} g").unwrap();
                for ring in &face.rings {
                    for (i, &p) in ring.iter().enumerate() {
                        let [x, y] = map(p);
                        let op = if i == 0 { "m" } else { "l" };
                        writeln!(out, "{x:.4} {y:.4} {op}").unwrap();
                    }
                    out.push_str("h\n");
                }
                out.push_str("f\n");
                let weight = if self.style == VisualStyle::Shaded {
                    0.12
                } else {
                    0.24
                };
                let ink = if active { 0.12 } else { 0.38 };
                writeln!(out, "{weight} w {ink} G").unwrap();
                for (a, b) in face.edges() {
                    let [x, y] = map(a);
                    let [u, v] = map(b);
                    writeln!(out, "{x:.4} {y:.4} m {u:.4} {v:.4} l").unwrap();
                }
                out.push_str("S\n");
            }
            out.push_str("Q\n");
        }
        let ink = "0.08 0.08 0.08";
        let muted = "0.3 0.3 0.3";
        if bounds.is_none() {
            text(
                &mut out,
                186.,
                164.,
                4.,
                false,
                muted,
                "No visible geometry",
            );
        }
        out.push_str("0.15 G 0.2 w 246 10 m 246 41 l S 334 10 m 334 41 l S\n");
        text(
            &mut out,
            18.,
            32.,
            3.,
            true,
            muted,
            "CIVILCAD    /    3D VIEW",
        );
        if self.title.is_ascii() {
            text(&mut out, 18., 17., 5.6, true, ink, self.title);
        } else {
            // Preserve the complete name for searching and copying. Base PDF
            // Helvetica supports only the WinAnsi subset for display.
            out.push_str("/Span << /ActualText <FEFF");
            for code in self.title.encode_utf16() {
                write!(out, "{code:04X}").unwrap();
            }
            write!(out, "> >> BDC\n{ink} rg BT /B 5.6 Tf 18 17 Td <").unwrap();
            for ch in self.title.chars() {
                let byte = match ch {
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
                write!(out, "{byte:02X}").unwrap();
            }
            out.push_str("> Tj ET\nEMC\n");
        }
        let style = VisualStyle::CHOICES
            .iter()
            .find(|(style, _)| *style == self.style)
            .unwrap()
            .1;
        let scope = if self.view.only.is_some() {
            format!("Level {}", self.level + 1)
        } else {
            "All levels".to_owned()
        };
        let crop = if self.view.section.is_some() {
            "   /   Section box"
        } else {
            ""
        };
        text(
            &mut out,
            254.,
            32.,
            3.,
            true,
            muted,
            &format!("{style}   /   {scope}{crop}"),
        );
        let extent = if self.window.is_some() {
            "Visible window"
        } else {
            "Fit to page"
        };
        text(
            &mut out,
            254.,
            17.,
            3.3,
            false,
            ink,
            &format!("{extent}   /   A3   /   Not to scale"),
        );
        text(
            &mut out,
            342.,
            32.,
            3.,
            true,
            muted,
            &format!("SHEET {} OF {}", index + 1, count),
        );
        text(
            &mut out,
            342.,
            17.,
            7.,
            true,
            ink,
            &format!("A-{number:03}"),
        );
        out.push_str("Q\n");
        out
    }
    pub fn pdf(&self) -> Vec<u8> {
        document(1, |_| self.page(0, 1, 701))
    }
}

pub fn saved(project: &Project, views: &[&SavedView]) -> Vec<u8> {
    let titles = views
        .iter()
        .enumerate()
        .map(|(i, v)| format!("A-{}   3D · {}", 701 + i, v.name))
        .collect::<Vec<_>>();
    super::titled_document(&titles, |i| {
        saved_page(project, views[i], i, views.len(), 701 + i)
    })
}
pub(super) fn saved_page(
    project: &Project,
    saved: &SavedView,
    index: usize,
    count: usize,
    number: usize,
) -> String {
    let view = View {
        orientation: saved.orientation,
        section: saved.section_box,
        only: saved.level_only.then_some(saved.level),
    };
    let geometry = Projection::new(project, view, |id| !saved.hidden.contains(&id));
    Sheet {
        title: &saved.name,
        view,
        projection: &geometry,
        level: saved.level,
        style: saved.style,
        window: None,
    }
    .page(index, count, number)
}

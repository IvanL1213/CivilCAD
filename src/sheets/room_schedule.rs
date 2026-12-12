//! Print in the screen sort order. Summarize levels after the detail rows
//! because sorting by name, number or area can interleave floors.
use super::{ACCENT, INK, document, sheet_frame, text};
use crate::{
    model::Project,
    schedule::{Options, Row, Status, totals},
};
use std::{collections::BTreeMap, fmt::Write};

const CAPACITY: usize = 22;
const X: [f64; 7] = [20., 91., 127., 215., 257., 305., 357.];

enum Line<'a> {
    Detail(&'a Row),
    Subtotal(usize, usize, f64, usize),
    Total(usize, f64, usize),
    Empty,
}
fn pages(rows: &[Row]) -> Vec<Vec<Line<'_>>> {
    let mut result = vec![vec![]];
    let mut groups = BTreeMap::<usize, (usize, f64, usize)>::new();
    for row in rows {
        let group = groups.entry(row.level).or_default();
        if let Some(area) = row.area {
            group.0 += 1;
            group.1 += area;
        } else {
            group.2 += 1;
        }
        if result.last().unwrap().len() == CAPACITY {
            result.push(vec![]);
        }
        result.last_mut().unwrap().push(Line::Detail(row));
    }
    if rows.is_empty() {
        result[0].push(Line::Empty);
    }
    let remaining = CAPACITY - result.last().unwrap().len();
    if groups.len() < CAPACITY && remaining < groups.len() + 1 {
        result.push(vec![]);
    }
    let count = groups.len();
    for (i, (level, (rooms, area, pending))) in groups.into_iter().enumerate() {
        let remaining = CAPACITY - result.last().unwrap().len();
        if remaining == 0 || (i + 1 == count && remaining == 1) {
            result.push(vec![]);
        }
        result
            .last_mut()
            .unwrap()
            .push(Line::Subtotal(level, rooms, area, pending));
    }
    let (rooms, area, pending) = totals(rows);
    result
        .last_mut()
        .unwrap()
        .push(Line::Total(rooms, area, pending));
    result
}

fn band(out: &mut String, y: f64, color: &str) {
    writeln!(out, "{color} rg 16 {:.2} 388 9.5 re f", y - 3.5).unwrap();
}
fn cell(out: &mut String, col: usize, y: f64, value: &str, bold: bool, color: &str) {
    let width = X.get(col + 1).copied().unwrap_or(406.) - X[col] - 4.;
    let size = (width / value.len().max(1) as f64).min(3.7);
    text(out, X[col], y, size, bold, color, value);
}
fn quantity(v: Option<f64>) -> String {
    v.map_or_else(|| "-".into(), |v| format!("{v:.3}"))
}

pub fn room_schedule(project: &Project, options: &Options, current: usize) -> Vec<u8> {
    let rows = options.rows(project, current);
    let pages = pages(&rows);
    let scope = if options.current_only {
        project.levels[current].title(current)
    } else {
        "All levels".into()
    };
    let filter = options.filter.map_or("All statuses", Status::label);
    document(pages.len(), |i| {
        let mut out = sheet_frame();
        text(&mut out, 17., 273., 7.5, true, INK, "Room schedule");
        text(
            &mut out,
            214.,
            274.,
            4.,
            true,
            ACCENT,
            &format!("{scope}   /   {filter}"),
        );
        if !options.query.trim().is_empty() {
            let query: String = options
                .query
                .trim()
                .chars()
                .take(40)
                .map(|c| {
                    if c.is_ascii_graphic() || c == ' ' {
                        c
                    } else {
                        '?'
                    }
                })
                .collect();
            let suffix = if options.query.trim().chars().count() > 40 {
                "..."
            } else {
                ""
            };
            text(
                &mut out,
                214.,
                268.,
                3.,
                false,
                INK,
                &format!("Search: {query}{suffix}"),
            );
        }
        band(&mut out, 259., INK);
        for (k, name) in [
            "LEVEL",
            "NUMBER",
            "ROOM NAME",
            "AREA (m2)",
            "PERIMETER (m)",
            "ELEVATION (m)",
            "STATUS",
        ]
        .iter()
        .enumerate()
        {
            cell(&mut out, k, 259., name, true, "1 1 1");
        }
        for (j, line) in pages[i].iter().enumerate() {
            let y = 249. - 9.5 * j as f64;
            match line {
                Line::Detail(row) => {
                    if j % 2 == 1 {
                        band(&mut out, y, "0.95 0.97 0.98");
                    }
                    let floor = &project.levels[row.level];
                    let name = row.display_name();
                    for (k, v) in [
                        floor.title(row.level),
                        row.number.clone(),
                        name,
                        quantity(row.area),
                        quantity(row.perimeter),
                        format!("{:+.2}", floor.metres()),
                        row.status.label().to_owned(),
                    ]
                    .iter()
                    .enumerate()
                    {
                        let color = if k != 6 {
                            INK
                        } else if row.status == Status::Review {
                            "0.68 0.28 0.03"
                        } else {
                            ACCENT
                        };
                        cell(&mut out, k, y, v, k == 2 || k == 6, color);
                    }
                }
                Line::Empty => cell(&mut out, 2, y, "No rooms match this view", false, INK),
                Line::Total(n, area, pending) | Line::Subtotal(_, n, area, pending) => {
                    let (title, fill, color) = match line {
                        Line::Subtotal(level, ..) => {
                            (project.levels[*level].title(*level), "0.86 0.93 0.94", INK)
                        }
                        _ => ("Grand total".into(), ACCENT, "1 1 1"),
                    };
                    band(&mut out, y, fill);
                    cell(&mut out, 0, y, &title, true, color);
                    if matches!(line, Line::Subtotal(..)) {
                        cell(&mut out, 1, y, "Subtotal", true, color);
                    }
                    cell(
                        &mut out,
                        2,
                        y,
                        &format!("{n} room{}", if *n == 1 { "" } else { "s" }),
                        true,
                        color,
                    );
                    cell(&mut out, 3, y, &quantity(Some(*area)), true, color);
                    cell(&mut out, 6, y, &format!("{pending} unplaced"), true, color);
                }
            }
        }
        out.push_str("0.25 w 0.1 0.18 0.24 RG 116 10 m 116 41 l 333 10 m 333 41 l S\n");
        text(
            &mut out,
            17.,
            32.,
            3.,
            true,
            ACCENT,
            "CIVILCAD    /    ROOM SCHEDULE",
        );
        text(&mut out, 17., 17., 6., true, INK, "Areas and perimeters");
        text(
            &mut out,
            124.,
            32.,
            3.4,
            true,
            ACCENT,
            "A3   /   NOT TO SCALE",
        );
        text(
            &mut out,
            124.,
            23.,
            3.4,
            false,
            INK,
            "Measurements follow wall centrelines. Unplaced labels have no quantities.",
        );
        text(
            &mut out,
            124.,
            15.,
            3.4,
            false,
            INK,
            "Totals use unrounded areas. Check rows marked Review before issue.",
        );
        text(
            &mut out,
            340.,
            32.,
            3.,
            true,
            ACCENT,
            &format!("SHEET {} OF {}", i + 1, pages.len()),
        );
        text(
            &mut out,
            340.,
            17.,
            8.,
            true,
            INK,
            &format!("A-{}", 601 + i),
        );
        out.push_str("Q\n");
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Plan, schedule::Column};
    use std::path::Path;
    fn sample() -> Plan {
        Plan {
            project: Project::load(Path::new("examples/named-rooms.json")).unwrap(),
            ..Plan::default()
        }
    }

    #[test]
    fn repeated_headers_and_totals_across_sheets() {
        let mut p = sample();
        for _ in 1..9 {
            p.add_level(true);
        }
        let pdf = String::from_utf8(room_schedule(&p.project, &Options::default(), 0)).unwrap();
        for (label, count) in [
            ("ROOM NAME", 3),
            ("Subtotal", 9),
            ("Studio", 9),
            ("140.000", 9),
            ("1260.000", 1),
            ("Grand total", 1),
            ("A-603", 1),
        ] {
            assert_eq!(pdf.matches(&format!("({label})")).count(), count, "{label}");
        }
    }

    #[test]
    fn print_current_filter_and_order_including_empty_review() {
        let mut p = sample();
        p.add_level(true);
        let mut options = Options {
            filter: Some(Status::Placed),
            current_only: true,
            sort: Column::Name,
            ..Options::default()
        };
        let pdf = String::from_utf8(room_schedule(&p.project, &options, 1)).unwrap();
        assert!(pdf.find("(Meeting)").unwrap() < pdf.find("(Studio)").unwrap());
        assert!(!pdf.contains("(Level 1)"));
        assert!(pdf.contains("(2 rooms)"));
        options.filter = Some(Status::Review);
        let pdf = String::from_utf8(room_schedule(&p.project, &options, 0)).unwrap();
        assert!(pdf.contains("(No rooms match this view)"));
        assert!(pdf.contains("(0 rooms)"));
        p.project.levels[0].walls.retain(|w| w.id != 9);
        let pdf = String::from_utf8(room_schedule(&p.project, &options, 0)).unwrap();
        assert!(pdf.contains("(1 room)"));
        assert!(pdf.contains("(2 unplaced)"));
        assert_eq!(pdf.matches("(80.000)").count(), 3);
    }

    #[test]
    fn pagination_keeps_final_subtotal_with_grand_total() {
        let project = sample().project;
        let mut rows = Options::default().rows(&project, 0);
        rows.truncate(1);
        for level in 1..100 {
            let mut row = Options::default().rows(&project, 0).remove(0);
            row.level = level;
            rows.push(row);
            let sheets = pages(&rows);
            assert!(sheets.iter().all(|s| (1..=CAPACITY).contains(&s.len())));
            assert!(matches!(
                sheets.last().unwrap().as_slice(),
                [.., Line::Subtotal(..), Line::Total(..)]
            ));
            assert_eq!(sheets.iter().flatten().count(), 2 * rows.len() + 1);
        }
    }

    #[test]
    fn search_is_printed_with_filtered_quantities() {
        let options = Options {
            query: "sTuD".into(),
            ..Options::default()
        };
        let pdf = String::from_utf8(room_schedule(&sample().project, &options, 0)).unwrap();
        assert!(pdf.contains("(Search: sTuD)"));
        assert!(pdf.contains("(Studio)"));
        assert!(!pdf.contains("(Meeting)"));
        assert!(pdf.contains("(1 room)"));
        assert_eq!(pdf.matches("(40.000)").count(), 3);
    }
}

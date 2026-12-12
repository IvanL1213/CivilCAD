//! One row source for the room table and its exports.
use crate::{
    model::Project,
    rooms::{Assignments, detect},
};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Status {
    Placed,
    Unnamed,
    Review,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Placed => "Placed",
            Self::Unnamed => "Unnamed",
            Self::Review => "Review",
        }
    }
}
pub struct Row {
    pub level: usize,
    pub room: Option<usize>,
    pub area: Option<f64>,
    pub perimeter: Option<f64>,
    pub number: String,
    pub name: String,
    pub status: Status,
}
#[derive(Default, Clone, Copy, PartialEq)]
pub enum Column {
    #[default]
    Level,
    Number,
    Name,
    Area,
    Perimeter,
    Status,
}
impl Row {
    pub fn display_name(&self) -> String {
        if self.name.is_empty() {
            self.room
                .map(|i| format!("Room {}", i + 1))
                .unwrap_or_default()
        } else {
            self.name.clone()
        }
    }
}
#[derive(Default, Clone)]
pub struct Options {
    pub query: String,
    pub current_only: bool,
    pub filter: Option<Status>,
    pub sort: Column,
    pub reverse: bool,
}
impl Options {
    pub fn rows(&self, project: &Project, current: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        let query = self.query.trim().to_ascii_lowercase();
        for (level, floor) in project.levels.iter().enumerate() {
            if self.current_only && level != current {
                continue;
            }
            let level_matches =
                query.is_empty() || floor.title(level).to_ascii_lowercase().contains(&query);
            let rooms = detect(&floor.walls);
            let assignments = Assignments::new(&rooms, &floor.tags);
            let mut push = |room: Option<usize>, tag: Option<usize>, status: Status| {
                if self.filter.is_some_and(|f| f != status) {
                    return;
                }
                let (number, name) = tag
                    .map(|i| (floor.tags[i].number.clone(), floor.tags[i].name.clone()))
                    .unwrap_or_default();
                let row = Row {
                    level,
                    room,
                    area: room.map(|i| rooms[i].area),
                    perimeter: room.map(|i| rooms[i].perimeter()),
                    number,
                    name,
                    status,
                };
                if level_matches
                    || row.number.to_ascii_lowercase().contains(&query)
                    || row.display_name().to_ascii_lowercase().contains(&query)
                {
                    rows.push(row);
                }
            };
            for (i, &slot) in assignments.slots.iter().enumerate() {
                let status = if assignments.conflict[i] {
                    Status::Review
                } else if slot.is_some() {
                    Status::Placed
                } else {
                    Status::Unnamed
                };
                push(Some(i), slot, status);
            }
            for j in assignments.unresolved {
                push(None, Some(j), Status::Review);
            }
        }
        rows.sort_by(|a, b| {
            let order = match self.sort {
                Column::Level => a.level.cmp(&b.level),
                Column::Number => match (a.number.parse::<u64>(), b.number.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                    (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                    _ => a.number.cmp(&b.number),
                },
                Column::Name => a
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase()),
                Column::Area => a
                    .area
                    .partial_cmp(&b.area)
                    .unwrap_or(std::cmp::Ordering::Equal),
                Column::Perimeter => a
                    .perimeter
                    .partial_cmp(&b.perimeter)
                    .unwrap_or(std::cmp::Ordering::Equal),
                Column::Status => a.status.cmp(&b.status),
            };
            if self.reverse { order.reverse() } else { order }
        });
        rows
    }
}
pub fn totals(rows: &[Row]) -> (usize, f64, usize) {
    (
        rows.iter().filter(|r| r.room.is_some()).count(),
        rows.iter().filter_map(|r| r.area).sum(),
        rows.iter().filter(|r| r.room.is_none()).count(),
    )
}

pub fn csv(project: &Project, rows: &[Row]) -> String {
    let named = project.levels.iter().any(|l| !l.tags.is_empty());
    let mut out = "Level,Elevation_m,Room,CentrelineArea_m2,CentrelinePerimeter_m".to_string();
    if named {
        out.push_str(",RoomNumber,RoomName,Status");
    }
    out.push('\n');
    let suffixes: Vec<_> = project
        .schedule_levels(&mut out)
        .map(|(_, _, s)| s)
        .collect();
    for r in rows {
        write!(out, "{},{},", r.level + 1, project.levels[r.level].metres()).unwrap();
        if let (Some(i), Some(area), Some(perimeter)) = (r.room, r.area, r.perimeter) {
            write!(out, "{},{area:.3},{perimeter:.3}", i + 1).unwrap();
        } else {
            out.push_str(",,");
        }
        if named {
            write!(
                out,
                ",{},\"{}\",{}",
                r.number,
                r.name.replace('"', "\"\""),
                r.status.label()
            )
            .unwrap();
        }
        writeln!(out, "{}", suffixes[r.level]).unwrap();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Plan;
    use std::path::Path;
    fn project() -> Project {
        let mut plan = Plan {
            project: Project::load(Path::new("examples/named-rooms.json")).unwrap(),
            ..Plan::default()
        };
        plan.add_level(true);
        plan.project.levels[1].name = Some("Office".into());
        plan.project
    }

    #[test]
    fn filtering_and_sorting_retain_room_indices_and_csv_order() {
        let p = project();
        let mut options = Options::default();
        assert_eq!(totals(&options.rows(&p, 0)), (8, 280., 0));
        options.current_only = true;
        options.filter = Some(Status::Placed);
        options.sort = Column::Name;
        let rows = options.rows(&p, 1);
        assert_eq!(totals(&rows), (2, 80., 0));
        assert_eq!(rows[0].name, "Meeting");
        assert_eq!((rows[0].level, rows[0].room), (1, Some(3)));
        let output = csv(&p, &rows);
        assert_eq!(output.lines().count(), 3);
        assert!(
            output
                .lines()
                .nth(1)
                .unwrap()
                .ends_with("102,\"Meeting\",Placed,\"Office\"")
        );
        options.reverse = true;
        assert_eq!(options.rows(&p, 1)[0].name, "Studio");
        options.filter = Some(Status::Review);
        assert!(options.rows(&p, 1).is_empty());
    }

    #[test]
    fn review_totals_count_the_merged_room_once() {
        let mut p = project();
        p.levels[0].walls.retain(|w| w.id != 9);
        let rows = Options {
            filter: Some(Status::Review),
            ..Options::default()
        }
        .rows(&p, 1);
        assert_eq!(totals(&rows), (1, 80., 2));
        assert_eq!(rows.iter().filter(|r| r.area.is_none()).count(), 2);
        assert_eq!(csv(&p, &rows).lines().count(), 4);
    }

    #[test]
    fn numeric_order_and_legacy_exports() {
        let mut p = project();
        p.levels[1].tags[0].number = "20".into();
        p.levels[1].tags[1].number = "3".into();
        let rows = Options {
            sort: Column::Number,
            current_only: true,
            ..Options::default()
        }
        .rows(&p, 1);
        assert_eq!(rows[0].number, "3");
        let legacy = Project::load(Path::new("examples/rooms.json")).unwrap();
        let text = csv(&legacy, &Options::default().rows(&legacy, 0));
        assert!(text.lines().all(|line| line.split(',').count() == 5));
    }

    #[test]
    fn search_includes_display_names_levels_and_numbers() {
        let p = project();
        let mut options = Options::default();
        for (query, expected) in [
            ("  studio ", 2),
            ("OffICe", 4),
            ("Room 3", 2),
            ("102", 2),
            ("  ", 8),
            ("xyz", 0),
        ] {
            options.query = query.into();
            assert_eq!(options.rows(&p, 0).len(), expected, "{query}");
        }
        options.query = "Office".into();
        options.current_only = true;
        assert!(options.rows(&p, 0).is_empty());
        options.filter = Some(Status::Placed);
        let rows = options.rows(&p, 1);
        assert_eq!(totals(&rows), (2, 80., 0));
        assert_eq!(csv(&p, &rows).lines().count(), 3);
    }

    #[test]
    fn searching_unplaced_labels_keeps_quantities_empty() {
        let mut p = project();
        p.levels[0].walls.retain(|w| w.id != 9);
        let options = Options {
            query: "meeting".into(),
            filter: Some(Status::Review),
            ..Options::default()
        };
        assert_eq!(totals(&options.rows(&p, 0)), (0, 0., 1));
    }
}

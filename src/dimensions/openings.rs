//! Opening stations are measured along the host from its first endpoint.
//! Preserve the exact station for lengths, even on a diagonal wall.
use super::*;
use crate::model::Insert;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum OpeningReference {
    Start,
    Centre,
    End,
}

impl OpeningReference {
    pub fn reversed(self) -> Self {
        match self {
            Self::Start => Self::End,
            Self::End => Self::Start,
            Self::Centre => Self::Centre,
        }
    }
    fn station(self, opening: &Insert) -> i32 {
        opening.offset
            + match self {
                Self::Start => -opening.width / 2,
                Self::Centre => 0,
                Self::End => opening.width / 2,
            }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum WallReferences {
    #[default]
    Overall,
    Centres,
    Edges,
}

impl Anchor {
    pub fn opening(self) -> Option<u64> {
        match self {
            Self::Opening { insert, .. } => Some(insert),
            _ => None,
        }
    }
    fn station(self, w: &Wall) -> Option<i32> {
        if self.host() != Some(w.id) {
            return None;
        }
        match self {
            Self::Endpoint { end, .. } => Some(if end { w.length_mm() } else { 0 }),
            Self::Opening {
                insert, reference, ..
            } => Some(reference.station(w.inserts.iter().find(|o| o.id == insert)?)),
            _ => None,
        }
    }
    pub(super) fn opening_point(self, walls: &[Wall]) -> Option<XY> {
        let id = self.host()?;
        let w = walls.iter().find(|w| w.id == id)?;
        let delta = [0, 1].map(|i| f64::from(w.b[i] - w.a[i]));
        let fraction = f64::from(self.station(w)?) / delta[0].hypot(delta[1]);
        Some([0, 1].map(|i| w.a[i] + (delta[i] * fraction).round() as i32))
    }
}

impl Dimension {
    pub fn opening_width(self) -> bool {
        self.anchors[0].opening().is_some()
            && self.anchors[0].opening() == self.anchors[1].opening()
    }
    pub fn label_offset(self, scale: f32, walls: &[Wall]) -> f32 {
        let offset = self.offset as f32 * scale / 1000.;
        if self.opening_width()
            && self
                .length(walls)
                .is_some_and(|l| l * f64::from(scale) < 60.)
        {
            // Stagger short jamb-to-jamb values away from the neighbouring gaps.
            offset + if offset < 0. { -22. } else { 22. }
        } else {
            offset
        }
    }
    pub fn has_opening(self) -> bool {
        self.anchors.iter().any(|a| a.opening().is_some())
    }
    pub(super) fn opening_length(self, walls: &[Wall]) -> Option<u32> {
        if !self.has_opening() {
            return None;
        }
        let id = self.anchors[0].host()?;
        let w = walls.iter().find(|w| w.id == id)?;
        Some(
            self.anchors[0]
                .station(w)?
                .abs_diff(self.anchors[1].station(w)?),
        )
    }
    pub fn wall_segments(self, walls: &[Wall], mode: WallReferences) -> Vec<Self> {
        let Some(i) = self
            .wall_index(walls)
            .filter(|_| self.id == 0 && mode != WallReferences::Overall)
        else {
            return vec![self];
        };
        let w = &walls[i];
        let mut openings = w.inserts.iter().collect::<Vec<_>>();
        openings.sort_by_key(|o| o.offset);
        let mut anchors = vec![self.anchors[0]];
        for o in openings {
            let at = |reference| Anchor::Opening {
                wall: w.id,
                insert: o.id,
                reference,
            };
            if mode == WallReferences::Centres {
                anchors.push(at(OpeningReference::Centre));
            } else {
                anchors.extend([at(OpeningReference::Start), at(OpeningReference::End)]);
            }
        }
        anchors.push(self.anchors[1]);
        anchors
            .windows(2)
            .map(|pair| Self {
                anchors: [pair[0], pair[1]],
                ..self
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Opening, Plan, Property};
    fn add_row(p: &mut Plan, index: usize, mode: WallReferences) {
        let w = &p.project.levels[0].walls;
        let spans = Dimension::wall(&w[index]).wall_segments(w, mode);
        for d in spans {
            p.project.add_dimension(0, d);
        }
    }
    fn values(l: &Level) -> Vec<i32> {
        l.dimensions
            .iter()
            .map(|d| (d.length(&l.walls).unwrap() * 1000.).round() as i32)
            .collect()
    }
    #[test]
    fn diagonal_width_tracks_insert_and_copy_rebinds_ids() {
        let mut p = Plan::default();
        p.project
            .append_wall(0, Wall::between([3000, 4000], [0, 0]).unwrap());
        p.project.place(0, 0, Opening::Door, 2111);
        add_row(&mut p, 0, WallReferences::Edges);
        assert_eq!(values(&p.project.levels[0]), [1661, 900, 2439]);
        p.add_level(true);
        let l = &mut p.project.levels[1];
        let id = l.walls[0].inserts[0].id;
        assert_ne!(id, 2);
        l.walls[0].adjust(id, Property::Width, 102);
        l.walls[0].adjust(id, Property::Offset, 111);
        assert_eq!(values(l), [1721, 1002, 2277]);
        assert_eq!(values(&p.project.levels[0]), [1661, 900, 2439]);
        assert!(p.project.valid());
        p.project.levels[1].delete_wall(0);
        assert!(p.project.levels[1].dimensions.is_empty());
    }
    #[test]
    fn split_then_join_preserves_opening_ids_and_locations() {
        let mut p = Plan::default();
        p.project
            .append_wall(0, Wall::between([0, 0], [8000, 0]).unwrap());
        p.project.place(0, 0, Opening::Window, 6000);
        p.project.place(0, 0, Opening::Door, 1500);
        add_row(&mut p, 0, WallReferences::Centres);
        let expected = p.project.levels[0].dimensions.clone();
        p.selected = Some(0);
        p.split_selected([4000, 0]);
        assert_eq!(p.project.levels[0].walls.len(), 2);
        assert_eq!(values(&p.project.levels[0]), [1500, 4500, 2000]);
        assert!(p.project.valid());
        p.selected = Some(0);
        p.join_selected(1);
        assert_eq!(p.project.levels[0].dimensions, expected);
        assert!(p.project.valid());
    }
    #[test]
    fn reversed_join_keeps_the_physical_jamb() {
        let mut p = Plan::default();
        p.project
            .append_wall(0, Wall::between([0, 0], [4000, 0]).unwrap());
        p.project
            .append_wall(0, Wall::between([8000, 0], [4000, 0]).unwrap());
        p.project.place(0, 1, Opening::Door, 1500);
        add_row(&mut p, 1, WallReferences::Edges);
        let l = &mut p.project.levels[0];
        let d = l.dimensions[1];
        let points = d.points(&l.walls);
        l.dimensions = vec![d];
        p.selected = Some(0);
        p.join_selected(1);
        let l = &p.project.levels[0];
        assert_eq!(l.walls.len(), 1);
        assert_eq!(l.dimensions[0].points(&l.walls), points);
        assert!(p.project.valid());
    }
}

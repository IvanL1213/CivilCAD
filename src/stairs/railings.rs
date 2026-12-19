//! Tread-hosted railings. Left and right are relative to ascending the flight.
use super::*;
use crate::roofs::Panel;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sides {
    None,
    Left,
    Right,
    Both,
}
impl Sides {
    pub const ALL: [Self; 4] = [Self::None, Self::Left, Self::Right, Self::Both];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Both => "Both sides",
        }
    }
    pub fn active(self) -> impl Iterator<Item = Self> {
        [Self::Left, Self::Right]
            .into_iter()
            .filter(move |&side| self == Self::Both || self == side)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    Posts,
    Balusters,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Railing {
    pub sides: Sides,
    pub style: Style,
    pub height: u16,
    pub inset: u16,
}
impl Default for Railing {
    fn default() -> Self {
        Self {
            sides: Sides::None,
            style: Style::Balusters,
            height: 950,
            inset: 60,
        }
    }
}
impl Railing {
    pub fn valid(self) -> bool {
        (500..=1800).contains(&self.height) && (30..=200).contains(&self.inset)
    }
}
const RAIL_HALF: f64 = 25.;
const POST_HALF: f64 = 16.;
impl Stair {
    fn offset(self, side: Sides) -> f64 {
        let d = f64::from(self.width) * 0.5 - f64::from(self.railing.inset);
        if side == Sides::Left { d } else { -d }
    }
    pub(super) fn rail_lines(self, gap: i32) -> impl Iterator<Item = [[f64; 2]; 2]> {
        self.railing.sides.active().map(move |side| {
            let d = self.offset(side);
            [self.at(0., d), self.at(self.length(gap), d)]
        })
    }
    pub fn rail_panels(self, gap: i32, side: Sides) -> Vec<Panel> {
        let offset = self.offset(side);
        let n = self.count(gap);
        let rise = f64::from(gap) / f64::from(n);
        let going = f64::from(self.going);
        let slope = self.unit() * (rise / going);
        let origin = DVec2::from_array(self.start.map(f64::from));
        // Plane at the underside of the 50 mm top rail, in metres.
        let intercept = (rise + f64::from(self.railing.height) - 50. - slope.dot(origin)) / 1000.;
        let plane = [slope.x, slope.y, intercept];
        let ring = |a, b, half: f64| {
            let lo = offset - half;
            let hi = offset + half;
            [
                self.at(a, lo),
                self.at(b, lo),
                self.at(b, hi),
                self.at(a, hi),
            ]
            .map(|p| p.map(|x| x / 1000.))
            .to_vec()
        };
        let mut panels = vec![Panel::rail(
            ring(0., self.length(gap), RAIL_HALF),
            plane,
            None,
        )];
        for i in 0..n - 1 {
            let mut add = |fraction: f64| {
                let x = (f64::from(i) + fraction) * going;
                let base = f64::from(i + 1) * rise / 1000.;
                panels.push(Panel::rail(
                    ring(x - POST_HALF, x + POST_HALF, POST_HALF),
                    plane,
                    Some(base),
                ));
            };
            match self.railing.style {
                Style::Balusters => {
                    add(0.25);
                    add(0.75);
                }
                Style::Posts => {
                    if i % 3 == 0 {
                        add(0.25);
                    }
                    if i == n - 2 {
                        add(0.75);
                    }
                }
            }
        }
        panels
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn posts_contact_treads_and_sloping_rail_on_skew_flights() {
        let mut s = Stair {
            direction: [3, -4],
            start: [-1230, 5400],
            ..Default::default()
        };
        for gap in [300, 3000, 3600] {
            for style in [Style::Posts, Style::Balusters] {
                s.railing.style = style;
                for side in s.railing.sides.active() {
                    let panels = s.rail_panels(gap, side);
                    let rail = &panels[0];
                    let u = s.unit();
                    for post in &panels[1..] {
                        for &p in &post.ring {
                            let d = DVec2::from_array(p) * 1000.
                                - DVec2::from_array(s.start.map(f64::from));
                            let step = (d.dot(u) / f64::from(s.going)).floor() as usize;
                            assert!(
                                (post.bottom(p) - s.steps(gap).nth(step).unwrap().top).abs() < 1e-8
                            );
                            assert!((post.top(p) - rail.bottom(p)).abs() < 1e-8);
                            assert!(post.top(p) > post.bottom(p));
                        }
                    }
                    assert!(
                        (rail.top(rail.ring[1]) - (f64::from(gap) + 950.) / 1000.).abs() < 1e-8
                    );
                }
            }
        }
    }
    #[test]
    fn legacy_stairs_are_bare_and_invalid_rail_dimensions_rejected() {
        let mut p = Project::load(std::path::Path::new("examples/stairs.json")).unwrap();
        let s = &mut p.levels[0].stairs[0];
        assert_eq!(s.railing.sides, Sides::None);
        s.railing = Stair::default().railing;
        assert!(p.valid());
        p.levels[0].stairs[0].railing.inset = 250;
        assert!(!p.valid());
    }
}

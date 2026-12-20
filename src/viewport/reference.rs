use super::{Bounds, Drawing, Viewport, XY, point, rgb};
use crate::dxf_import::Reference;
use std::path::Path;

impl Viewport {
    pub(super) fn import_dxf(&mut self, path: &Path) {
        match Reference::load(path) {
            Ok((reference, message)) => {
                self.editor
                    .edit(|p| p.project.levels[p.level].reference = Some(reference.into()));
                self.cancel();
                self.fit_plan();
                self.message = message;
            }
            Err(e) => self.message = format!("Import failed · {e}"),
        }
    }

    pub(super) fn paint_reference(&self, drawing: &mut Drawing, area: Bounds) {
        let p = &self.editor.plan;
        let Some(reference) = &p.project.levels[p.level].reference else {
            return;
        };
        let camera = self.camera;
        let at = |[x, y]: XY| {
            camera.origin(area) + point(x as f32, -(y as f32)) * (camera.scale / 1000.)
        };
        let color = rgb(0x829bac);
        for layer in reference.layers.values() {
            let mut path = rune::shape::Path::new();
            for &[a, b] in &layer.lines {
                let (a, b) = (at(a), at(b));
                if a.max(b).cmplt(area.origin).any()
                    || a.min(b).cmpgt(point(area.right(), area.bottom())).any()
                {
                    continue;
                }
                path = path.move_to(a.to_array()).line_to(b.to_array());
            }
            drawing.path(path, Some(1.), color);
            for label in &layer.labels {
                let center = at(label.center);
                let font = (label.height as f32 * camera.scale / 1000.).min(128.);
                if font >= 4. && area.contains(&center) {
                    let offset = point(Drawing::label_width(&label.text, font), font) * 0.5;
                    drawing.label(label.text.clone(), center - offset, font, color);
                }
            }
        }
    }
}

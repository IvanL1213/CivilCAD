//! Portable title block data. Logos are flattened onto white at import.
use serde::{Deserialize, Serialize};
use std::{
    fmt::Write,
    io::{Read, Write as _},
    path::Path,
    sync::Arc,
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    pub project: String,
    pub client: String,
    pub contact: String,
    pub consultant: String,
    pub status: String,
    pub suitability: String,
    pub logos: [Option<Arc<Logo>>; 2],
    pub revisions: Vec<Revision>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision {
    pub code: String,
    pub by: String,
    pub checked: String,
    pub approved: String,
    pub date: String,
    pub description: String,
}
impl Metadata {
    pub fn is_empty(&self) -> bool {
        self == &Self::default()
    }
    pub fn check(&self) -> Result<(), &'static str> {
        let fits = |s: &str, n| !s.chars().any(char::is_control) && s.chars().count() <= n;
        if !fits(&self.project, 64)
            || !fits(&self.client, 40)
            || !fits(&self.contact, 48)
            || !fits(&self.consultant, 40)
            || !fits(&self.status, 32)
            || !fits(&self.suitability, 6)
        {
            return Err("Check the character limits beside each project field");
        }
        let mut codes = std::collections::HashSet::new();
        for r in &self.revisions {
            if r.code.trim().is_empty() || !codes.insert(r.code.trim().to_uppercase()) {
                return Err("Each revision needs a unique code");
            }
            if !fits(&r.code, 5)
                || !fits(&r.by, 4)
                || !fits(&r.checked, 4)
                || !fits(&r.approved, 4)
                || !fits(&r.date, 10)
                || !fits(&r.description, 32)
            {
                return Err(
                    "Use up to 5 characters for revision, 4 for initials, 10 for date and 32 for description",
                );
            }
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "StoredLogo")]
pub struct Logo {
    pub width: u32,
    pub height: u32,
    pub compressed: String,
}
#[derive(Deserialize)]
struct StoredLogo {
    width: u32,
    height: u32,
    compressed: String,
}
impl TryFrom<StoredLogo> for Logo {
    type Error = &'static str;
    fn try_from(s: StoredLogo) -> Result<Self, Self::Error> {
        let bad = "Invalid embedded logo";
        if !(1..=800).contains(&s.width)
            || !(1..=400).contains(&s.height)
            || s.compressed.len() > 2_000_000
            || !s.compressed.bytes().all(|b| b.is_ascii_hexdigit())
            || s.compressed.len() % 2 != 0
        {
            return Err(bad);
        }
        let data = (0..s.compressed.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s.compressed[i..i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let size = u64::from(s.width * s.height * 3);
        let mut stream = flate2::read::ZlibDecoder::new(&data[..]).take(size + 1);
        if std::io::copy(&mut stream, &mut std::io::sink()).map_err(|_| bad)? != size {
            return Err(bad);
        }
        Ok(Self {
            width: s.width,
            height: s.height,
            compressed: s.compressed,
        })
    }
}
impl Logo {
    pub fn load(path: &Path) -> Result<Self, &'static str> {
        let bad = "Choose a valid PNG or JPEG logo up to 8192 pixels per side";
        let mut reader = image::ImageReader::open(path)
            .map_err(|_| bad)?
            .with_guessed_format()
            .map_err(|_| bad)?;
        if !matches!(
            reader.format(),
            Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
        ) {
            return Err(bad);
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(128 << 20);
        reader.limits(limits);
        let img = reader.decode().map_err(|_| bad)?;
        let img = if img.width() > 800 || img.height() > 400 {
            img.thumbnail(800, 400)
        } else {
            img
        };
        let mut rgb = image::RgbImage::from_pixel(img.width(), img.height(), image::Rgb([255; 3]));
        for (p, q) in rgb.pixels_mut().zip(img.to_rgba8().pixels()) {
            let a = u16::from(q[3]);
            for i in 0..3 {
                p[i] = 255 - (((255 - u16::from(q[i])) * a + 127) / 255) as u8;
            }
        }
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
        encoder.write_all(rgb.as_raw()).map_err(|_| bad)?;
        let mut compressed = String::new();
        for b in encoder.finish().map_err(|_| bad)? {
            write!(compressed, "{b:02X}").unwrap();
        }
        Ok(Self {
            width: rgb.width(),
            height: rgb.height(),
            compressed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::Project, sheets};
    #[test]
    fn portable_logos_and_revision_history() {
        let dir = std::env::temp_dir().join(format!("civilcad-metadata-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Project::load(Path::new("examples/views.json")).unwrap();
        assert!(p.metadata.is_empty());
        let mut m = Metadata {
            project: "Westmere Station North Entrance".into(),
            client: "Westmere Transit".into(),
            contact: "Capital Projects, London".into(),
            consultant: "Fold Structures".into(),
            suitability: "S3".into(),
            status: "For review".into(),
            ..Default::default()
        };
        for (i, slot) in m.logos.iter_mut().enumerate() {
            let path = dir.join(if i == 0 {
                "client.png"
            } else {
                "consultant.jpg"
            });
            let mark = image::RgbImage::from_fn(240, 160, |x, y| {
                let dx = (x as i32 - 120).abs();
                let dy = (y as i32 - 80).abs();
                if i == 0 && (dx * dx + dy * dy < 6000 && dy > 12 || dy < 9 && dx < 116) {
                    image::Rgb([0, 80, 125])
                } else if i == 1 && dx < 105 && (20..=55).contains(&(y as i32 - dx * 8 / 10)) {
                    image::Rgb([10, 127, 122])
                } else {
                    image::Rgb([255, 255, 255])
                }
            });
            mark.save(&path).unwrap();
            *slot = Some(Arc::new(Logo::load(&path).unwrap()));
            std::fs::remove_file(path).unwrap();
        }
        for (i, desc) in ["First drawn", "Grid updated", "For review"]
            .into_iter()
            .enumerate()
        {
            m.revisions.push(Revision {
                code: format!("P0{}", i + 1),
                by: "IL".into(),
                checked: "JT".into(),
                approved: "KH".into(),
                date: format!("0{}.12.26", i + 1),
                description: desc.into(),
            });
        }
        p.metadata = m;
        let path = dir.join("test.json");
        p.save(&path).unwrap();
        let restored = Project::load(&path).unwrap();
        assert_eq!(p.metadata, restored.metadata);
        std::fs::remove_dir_all(dir).unwrap();
        let doc = String::from_utf8(sheets::sets::pdf(&restored, &restored.sheet_sets[0])).unwrap();
        for item in [
            "(Westmere Transit)",
            "(First drawn)",
            "(P03)",
            " /Logo0 Do",
            " /Logo1 Do",
        ] {
            assert_eq!(
                doc.matches(item).count(),
                if item == "(P03)" { 8 } else { 4 }
            );
        }
        assert_eq!(doc.matches("/Subtype /Image").count(), 2);
        if let Some(root) = std::env::var_os("CIVILCAD_PDF_TEST_DIR") {
            std::fs::write(Path::new(&root).join("metadata.pdf"), doc).unwrap();
        }
    }
}

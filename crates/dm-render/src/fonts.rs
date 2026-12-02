//! System + user font discovery, fallback and cached glyph outlines.

use parking_lot::RwLock;
use rustybuzz::ttf_parser;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tiny_skia as sk;

pub use fontdb::ID as FontId;

/// Font families tried, in order, for characters missing from the requested font.
const FALLBACK_FAMILIES: &[&str] = &[
    "Segoe UI",
    "Segoe UI Symbol",
    "Segoe UI Emoji",
    "Segoe UI Historic",
    "Nirmala UI",
    "Microsoft YaHei",
    "Yu Gothic",
    "Malgun Gothic",
    "Leelawadee UI",
    "Ebrima",
    "Gadugi",
    "Arial",
    "Tahoma",
    "Arial Unicode MS",
    "PingFang SC",
    "Hiragino Sans",
    "Apple SD Gothic Neo",
    "Geeza Pro",
    "Noto Sans",
    "Noto Sans CJK SC",
    "Noto Sans Arabic",
    "Noto Naskh Arabic",
    "Noto Sans Devanagari",
    "Noto Sans Symbols",
    "Noto Sans Symbols 2",
    "Noto Emoji",
    "DejaVu Sans",
];

/// A loaded font face.
pub struct FaceData {
    pub id: FontId,
    pub data: Vec<u8>,
    pub index: u32,
    pub units_per_em: f64,
    pub ascender: f64,
    pub descender: f64,
    pub line_gap: f64,
}

impl FaceData {
    /// A shaping face borrowing this data.
    pub fn face(&self) -> Option<rustybuzz::Face<'_>> {
        rustybuzz::Face::from_slice(&self.data, self.index)
    }

    pub fn has_glyph(&self, ch: char) -> bool {
        ttf_parser::Face::parse(&self.data, self.index)
            .ok()
            .and_then(|f| f.glyph_index(ch))
            .is_some()
    }
}

type QueryKey = (Vec<String>, u16, bool);
type GlyphCache = HashMap<(FontId, u16), Option<Arc<sk::Path>>>;

/// Thread-safe font database with caches for queries, faces and glyph paths.
pub struct FontSystem {
    db: RwLock<fontdb::Database>,
    faces: RwLock<HashMap<FontId, Option<Arc<FaceData>>>>,
    queries: RwLock<HashMap<QueryKey, Option<FontId>>>,
    fallbacks: RwLock<HashMap<(char, u16, bool), Option<FontId>>>,
    glyphs: RwLock<GlyphCache>,
    loaded_files: RwLock<HashSet<PathBuf>>,
}

impl Default for FontSystem {
    fn default() -> Self {
        FontSystem::new()
    }
}

impl FontSystem {
    /// Create a font system with all system fonts available.
    pub fn new() -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        FontSystem::with_database(db)
    }

    /// Create a font system without system fonts (deterministic, for tests or servers).
    pub fn empty() -> Self {
        FontSystem::with_database(fontdb::Database::new())
    }

    fn with_database(db: fontdb::Database) -> Self {
        FontSystem {
            db: RwLock::new(db),
            faces: RwLock::default(),
            queries: RwLock::default(),
            fallbacks: RwLock::default(),
            glyphs: RwLock::default(),
            loaded_files: RwLock::default(),
        }
    }

    fn invalidate(&self) {
        self.queries.write().clear();
        self.fallbacks.write().clear();
    }

    /// Load a font file (TTF, OTF, TTC). Loading the same file twice is a no-op.
    pub fn load_file(&self, path: &Path) -> anyhow::Result<()> {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        if self.loaded_files.read().contains(&canonical) {
            return Ok(());
        }
        let data = std::fs::read(path)
            .map_err(|e| anyhow::anyhow!("cannot read font {}: {e}", path.display()))?;
        self.db.write().load_font_data(data);
        self.loaded_files.write().insert(canonical);
        self.invalidate();
        Ok(())
    }

    /// Load every font in a directory (recursively).
    pub fn load_dir(&self, dir: &Path) {
        self.db.write().load_fonts_dir(dir);
        self.invalidate();
    }

    /// Load font bytes.
    pub fn load_data(&self, data: Vec<u8>) {
        self.db.write().load_font_data(data);
        self.invalidate();
    }

    /// Number of known faces.
    pub fn len(&self) -> usize {
        self.db.read().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// All family names, sorted and de-duplicated.
    pub fn families(&self) -> Vec<String> {
        let db = self.db.read();
        let mut v: Vec<String> = db
            .faces()
            .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Find the best face for a family list.
    pub fn resolve(&self, families: &[String], weight: u16, italic: bool) -> Option<FontId> {
        let key = (families.to_vec(), weight, italic);
        if let Some(r) = self.queries.read().get(&key) {
            return *r;
        }
        let db = self.db.read();
        let mut fams: Vec<fontdb::Family> = families
            .iter()
            .map(|f| match f.to_ascii_lowercase().as_str() {
                "sans-serif" | "sans" => fontdb::Family::SansSerif,
                "serif" => fontdb::Family::Serif,
                "monospace" | "mono" => fontdb::Family::Monospace,
                "cursive" => fontdb::Family::Cursive,
                "fantasy" => fontdb::Family::Fantasy,
                _ => fontdb::Family::Name(f.as_str()),
            })
            .collect();
        fams.push(fontdb::Family::SansSerif);
        let query = fontdb::Query {
            families: &fams,
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            style: if italic {
                fontdb::Style::Italic
            } else {
                fontdb::Style::Normal
            },
        };
        let mut found = db.query(&query);
        if found.is_none() {
            // Anything at all is better than nothing.
            found = db.faces().next().map(|f| f.id);
        }
        drop(db);
        self.queries.write().insert(key, found);
        found
    }

    /// Load (and cache) a face's data.
    pub fn face(&self, id: FontId) -> Option<Arc<FaceData>> {
        if let Some(f) = self.faces.read().get(&id) {
            return f.clone();
        }
        let loaded = self
            .db
            .read()
            .with_face_data(id, |data, index| {
                let face = ttf_parser::Face::parse(data, index).ok()?;
                Some(Arc::new(FaceData {
                    id,
                    units_per_em: face.units_per_em() as f64,
                    ascender: face.ascender() as f64,
                    descender: face.descender() as f64,
                    line_gap: face.line_gap() as f64,
                    data: data.to_vec(),
                    index,
                }))
            })
            .flatten();
        self.faces.write().insert(id, loaded.clone());
        loaded
    }

    /// A face that can render `ch`, for font fallback.
    pub fn fallback_for(&self, ch: char, weight: u16, italic: bool) -> Option<FontId> {
        let key = (ch, weight, italic);
        if let Some(r) = self.fallbacks.read().get(&key) {
            return *r;
        }
        let mut found = None;
        for fam in FALLBACK_FAMILIES {
            let Some(id) = self.resolve_exact(fam, weight, italic) else {
                continue;
            };
            if self.face(id).is_some_and(|f| f.has_glyph(ch)) {
                found = Some(id);
                break;
            }
        }
        self.fallbacks.write().insert(key, found);
        found
    }

    fn resolve_exact(&self, family: &str, weight: u16, italic: bool) -> Option<FontId> {
        let db = self.db.read();
        let fams = [fontdb::Family::Name(family)];
        db.query(&fontdb::Query {
            families: &fams,
            weight: fontdb::Weight(weight),
            stretch: fontdb::Stretch::Normal,
            style: if italic {
                fontdb::Style::Italic
            } else {
                fontdb::Style::Normal
            },
        })
    }

    /// The outline of a glyph in font units (y up), cached.
    pub fn glyph_path(&self, face: &FaceData, glyph: u16) -> Option<Arc<sk::Path>> {
        let key = (face.id, glyph);
        if let Some(p) = self.glyphs.read().get(&key) {
            return p.clone();
        }
        let path = ttf_parser::Face::parse(&face.data, face.index)
            .ok()
            .and_then(|f| {
                let mut b = OutlineToPath(sk::PathBuilder::new());
                f.outline_glyph(ttf_parser::GlyphId(glyph), &mut b)?;
                b.0.finish()
            })
            .map(Arc::new);
        self.glyphs.write().insert(key, path.clone());
        path
    }
}

struct OutlineToPath(sk::PathBuilder);

impl ttf_parser::OutlineBuilder for OutlineToPath {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

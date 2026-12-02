//! Font requests that are resolved by the renderer.

use serde::{Deserialize, Deserializer, Serialize};
use std::str::FromStr;

/// A Google Fonts family. Deserializes from `"Inter"`, `"Inter:400,700"`,
/// `"Inter:400,700:italic"` or `{ "family": "Inter", "weights": [400, 700], "italic": true }`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct GoogleFont {
    pub family: String,
    /// Weights to download, 100 to 900.
    pub weights: Vec<u16>,
    /// Also download the italic of every weight.
    pub italic: bool,
}

impl GoogleFont {
    /// The regular (400) weight of `family`.
    pub fn new(family: impl Into<String>) -> Self {
        GoogleFont {
            family: family.into(),
            weights: vec![400],
            italic: false,
        }
    }

    pub fn weights(mut self, weights: &[u16]) -> Self {
        if !weights.is_empty() {
            self.weights = weights.to_vec();
        }
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }
}

impl FromStr for GoogleFont {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let mut parts = s.split(':');
        let family = parts.next().unwrap_or_default().trim();
        if family.is_empty() {
            return Err("empty font family".into());
        }
        let mut font = GoogleFont::new(family);
        for part in parts {
            let part = part.trim();
            if part.eq_ignore_ascii_case("italic") || part.eq_ignore_ascii_case("ital") {
                font.italic = true;
                continue;
            }
            let weights: Result<Vec<u16>, _> = part
                .split(',')
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .map(u16::from_str)
                .collect();
            match weights {
                Ok(w) if !w.is_empty() => font.weights = w,
                _ => return Err(format!("invalid font weights {part:?} in {s:?}")),
            }
        }
        Ok(font)
    }
}

impl<'de> Deserialize<'de> for GoogleFont {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Repr {
            Spec(String),
            Full {
                family: String,
                #[serde(default)]
                weights: Vec<u16>,
                #[serde(default)]
                italic: bool,
            },
        }
        match Repr::deserialize(d)? {
            Repr::Spec(s) => s.parse().map_err(serde::de::Error::custom),
            Repr::Full {
                family,
                weights,
                italic,
            } => {
                let mut f = GoogleFont::new(family).weights(&weights);
                f.italic = italic;
                Ok(f)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_specs() {
        assert_eq!("Inter".parse::<GoogleFont>().unwrap().weights, [400]);
        let f: GoogleFont = "Playfair Display:400, 700:italic".parse().unwrap();
        assert_eq!(f.family, "Playfair Display");
        assert_eq!(f.weights, [400, 700]);
        assert!(f.italic);
        assert!("Inter:bold".parse::<GoogleFont>().is_err());
        assert!(":400".parse::<GoogleFont>().is_err());
    }

    #[test]
    fn deserializes_both_forms() {
        let f: GoogleFont = serde_json::from_str(r#""Inter:300,600""#).unwrap();
        assert_eq!(f.weights, [300, 600]);
        let f: GoogleFont =
            serde_json::from_str(r#"{"family": "Inter", "weights": [900], "italic": true}"#)
                .unwrap();
        assert_eq!((f.weights.as_slice(), f.italic), (&[900u16][..], true));
        let f: GoogleFont = serde_json::from_str(r#"{"family": "Inter"}"#).unwrap();
        assert_eq!(f.weights, [400]);
    }
}

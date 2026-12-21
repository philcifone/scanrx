//! The scanner profile (SPEC 4): everything ScanRx knows about one scanner
//! model, in one place, so another SANE film scanner is a second profile
//! rather than edits spread through the code.
//!
//! Profiles are written here, not loaded from files: there is one scanner
//! today, and a file format for profiles waits until someone needs one
//! (ROADMAP, Later).

use serde::Serialize;

/// One scanner model, as `scanimage` drives it.
#[derive(Debug, Serialize)]
pub struct Profile {
    /// Its short name, for messages ("the V600 warms up").
    pub model: &'static str,
    /// The SANE backend whose device to use: the first `scanimage -L` line
    /// naming `BACKEND:...`.
    #[serde(skip)]
    pub backend: &'static str,
    /// What to say when no such device is listed.
    #[serde(skip)]
    pub missing: &'static str,
    /// The options that choose the film unit, and make the scanner hand over
    /// what it sees rather than its own inversion.
    #[serde(skip)]
    pub film: &'static [&'static str],
    /// The options that choose the flatbed.
    #[serde(skip)]
    pub flatbed: &'static [&'static str],
    /// The options that keep all the scanner's data: 16 bits, linear.
    #[serde(skip)]
    pub raw: &'static [&'static str],
    /// The option prefix of a 3x3 color matrix to set to the identity
    /// (`PREFIX1` to `PREFIX9`), if the backend has one.
    #[serde(skip)]
    pub matrix: Option<&'static str>,
    /// The raw settings in words, as the sidecar records them.
    #[serde(skip)]
    pub described: &'static str,
    /// What a film scan failing with the backend's "Invalid argument" most
    /// often means.
    #[serde(skip)]
    pub film_failed: &'static str,
    /// The resolutions offered for scans, low to high, and the default.
    pub dpis: &'static [u32],
    pub default_dpi: u32,
    /// The holder preview's resolution.
    pub preview_dpi: u32,
    /// The film area's size in mm, landscape (strips running across): the
    /// live view's shape before the first rows come.
    pub film_area_mm: [f64; 2],
    /// The flatbed's glass in mm, portrait as it lies: width, height.
    pub flatbed_mm: [f64; 2],
    /// The resolutions offered for a page on the flatbed, low to high, and
    /// the default.
    pub page_dpis: &'static [u32],
    pub page_default_dpi: u32,
    /// The glass preview's resolution.
    pub page_preview_dpi: u32,
    /// How a raw flatbed scan becomes color (flatbed.rs).
    #[serde(skip)]
    pub page_color: PageColor,
}

/// How a raw flatbed scan (linear, identity matrix) becomes a page's
/// color: the sensor's channels mixed into sRGB's, then scaled so the
/// scanner's white is white.
#[derive(Debug, Clone, Copy)]
pub struct PageColor {
    /// Sensor RGB to linear sRGB, row by row. Each row adds up to 1, so a
    /// gray stays gray.
    pub matrix: [f64; 9],
    /// What a white page reads, raw, as linear light (0 to 1): it becomes
    /// white, and whatever is brighter clips.
    pub white: f64,
}

impl PageColor {
    /// A picture already in color (a page opened from a file, SPEC 4.2):
    /// nothing mixed, white as it is.
    pub const PICTURE: PageColor = PageColor {
        matrix: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        white: 1.0,
    };
}

/// The Epson Perfection V600, through iscan's `epkowa` backend and Epson's
/// closed GT-X820 plugin. (`epsonscan2` offers neither the film unit nor
/// 16 bits.)
pub const V600: Profile = Profile {
    model: "V600",
    backend: "epkowa",
    missing: "No V600 found. Is it on and plugged in, and is iscan installed?",
    // Film type Positive: iscan then hands over what it sees. Its Negative
    // mode inverts and adjusts, which ScanRx does itself.
    film: &[
        "--source",
        "Transparency Unit",
        "--film-type",
        "Positive Film",
    ],
    flatbed: &["--source", "Flatbed"],
    raw: &[
        "--mode",
        "Color",
        "--depth",
        "16",
        "--gamma-correction",
        "User defined (Gamma=1.0)",
    ],
    // iscan's default matrix mixes the channels, pulling blue (the weakest,
    // through the orange mask) toward zero (SPEC 4).
    matrix: Some("--cct-"),
    described: "film unit, Positive Film, 16 bits, gamma 1.0, identity color matrix",
    film_failed: "The film unit didn't start. Take the white document mat out of the lid, \
                  and check the holder sits in its slots.",
    // It resolves about 2300 to 2600 dpi: 6400 adds size, not detail.
    dpis: &[1600, 2400, 3200, 6400],
    default_dpi: 3200,
    // A 35 mm frame shows about 1100 px wide, and the whole holder scans
    // in under a minute.
    preview_dpi: 800,
    film_area_mm: [242.0, 68.0],
    // iscan's maximum scan area on the glass (`scanimage -A`).
    flatbed_mm: [215.9, 297.18],
    // The flatbed's square resolutions through --x-resolution and
    // --y-resolution (`resolution_args`). Not 300: the backend rounds it.
    // Not 1200 for now: a 1200 dpi page scan made the V600's firmware
    // report a fatal error after the warm-up and hang until power-cycled
    // (ROADMAP, bug A); the backend accepts it, so the cause is the
    // scanner's, and 1200 comes back once a debug log shows it.
    page_dpis: &[200, 400, 600],
    page_default_dpi: 600,
    // The whole glass in a few seconds, about 1700 x 2340 px.
    page_preview_dpi: 200,
    page_color: PageColor {
        // iscan's own flatbed matrix (its --cct-1 to --cct-9 defaults),
        // applied here instead of in the driver, so every scan stays raw.
        matrix: [
            1.2578, -0.213989, -0.0437927, //
            -0.193893, 1.2856, -0.0916901, //
            -0.0257874, -0.264191, 1.28999,
        ],
        // Just above the brightest paper measured raw on this V600 (a
        // coated magazine page's margin: 0.91, 0.87, 0.81 at most). The
        // lid's white mat reads only 0.47: it is no reference.
        white: 0.92,
    },
};

/// The profile ScanRx drives: the one switch for another model.
pub const ACTIVE: &Profile = &V600;

impl Profile {
    /// The `scanimage` options that keep all the data: `raw`, then the
    /// identity matrix.
    pub fn raw_options(&self) -> Vec<String> {
        let mut a: Vec<String> = self.raw.iter().map(|s| s.to_string()).collect();
        if let Some(prefix) = self.matrix {
            for (i, v) in [1, 0, 0, 0, 1, 0, 0, 0, 1].iter().enumerate() {
                a.push(format!("{prefix}{}", i + 1));
                a.push(v.to_string());
            }
        }
        a
    }

    /// The options that set a scan's resolution. iscan's `--resolution`
    /// list on the flatbed skips 600 and 1200 (it rounds them to 400 and
    /// 800), while `--x-resolution` and `--y-resolution` offer them; the
    /// film unit keeps the plain option, as it has always scanned.
    pub fn resolution_args(&self, film: bool, dpi: u32) -> Vec<String> {
        let dpi = dpi.to_string();
        if film {
            vec!["--resolution".into(), dpi]
        } else {
            vec![
                "--x-resolution".into(),
                dpi.clone(),
                "--y-resolution".into(),
                dpi,
            ]
        }
    }

    /// This backend's device name in `scanimage -L`'s output:
    /// "device `epkowa:interpreter:001:005' is a Epson ...".
    pub fn find_device(&self, listing: &str) -> Option<String> {
        let tag = format!("`{}:", self.backend);
        listing.lines().find_map(|l| {
            let start = l.find(&tag)? + 1;
            let end = start + l[start..].find('\'')?;
            Some(l[start..end].to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_epkowa_device() {
        let listing = "device `epsonscan2:Perfection V600/GT-X820:esci2:usb:ES00A1:314' is a EPSON flatbed scanner\n\
                       device `epkowa:interpreter:001:005' is a Epson Perfection V600 Photo flatbed scanner\n";
        assert_eq!(
            V600.find_device(listing).as_deref(),
            Some("epkowa:interpreter:001:005")
        );
        assert_eq!(V600.find_device("No scanners were identified."), None);
    }

    #[test]
    fn raw_options_keep_all_the_data() {
        let a = V600.raw_options().join(" ");
        assert!(a.contains("--depth 16"));
        assert!(a.contains("Gamma=1.0"));
        assert!(a.contains("--cct-1 1 --cct-2 0"));
        assert!(a.contains("--cct-9 1"));
    }

    #[test]
    fn the_default_is_offered() {
        assert!(V600.dpis.contains(&V600.default_dpi));
        assert!(V600.page_dpis.contains(&V600.page_default_dpi));
    }

    #[test]
    fn the_page_matrix_keeps_gray_gray() {
        for row in V600.page_color.matrix.chunks(3) {
            assert!((row.iter().sum::<f64>() - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn the_flatbed_sets_both_resolutions() {
        assert_eq!(V600.resolution_args(true, 3200), ["--resolution", "3200"]);
        assert_eq!(
            V600.resolution_args(false, 600),
            ["--x-resolution", "600", "--y-resolution", "600"]
        );
    }
}

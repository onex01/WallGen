use wallgen_core::palette::{self, Palette};
use wallgen_core::recipe::{GeneratorKind, PaletteSpec, Recipe};

#[test]
fn default_recipe_is_valid() {
    Recipe::default().validate().unwrap();
}

#[test]
fn preset_roundtrip() {
    for (name, _) in wallgen_core::recipe::PRESETS {
        let r = wallgen_core::recipe::preset(name).unwrap();
        r.validate().unwrap();
        let toml = r.to_toml().unwrap();
        let back = Recipe::from_toml(&toml).unwrap();
        assert_eq!(back.generator.seed, r.generator.seed, "пресет {name}");
    }
}

#[test]
fn set_applies_dotted_path() {
    let mut r = Recipe::default();
    r.set("generator.seed=2137").unwrap();
    r.set("post.bloom=0.75").unwrap();
    r.set("output.width=3840").unwrap();
    r.set("post.dither=false").unwrap();
    r.set("colors.palette=\"cyber\"").unwrap();

    assert_eq!(r.generator.seed, 2137);
    assert!((r.post.bloom - 0.75).abs() < 1e-6);
    assert_eq!(r.output.width, 3840);
    assert!(!r.post.dither);
    match &r.colors.palette {
        PaletteSpec::Name(n) => assert_eq!(n, "cyber"),
        other => panic!("ожидалось имя палитры, получено {other:?}"),
    }
}

#[test]
fn set_rejects_unknown_key() {
    let mut r = Recipe::default();
    assert!(r.set("generator.nope=1").is_err());
    assert!(r.set("broken").is_err());
}

#[test]
fn validate_rejects_bad_sizes() {
    let mut r = Recipe::default();
    r.output.width = 4;
    assert!(r.validate().is_err());

    let mut r = Recipe::default();
    r.output.height = 99_999;
    assert!(r.validate().is_err());

    let mut r = Recipe::default();
    r.blur.radius = -1.0;
    assert!(r.validate().is_err());
}

#[test]
fn generator_names_are_unique() {
    let mut names: Vec<_> = GeneratorKind::ALL.iter().map(|k| k.name()).collect();
    names.sort_unstable();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count);
}

#[test]
fn palettes_have_valid_stops() {
    for p in palette::PALETTES {
        assert!(p.stops.len() >= 2, "палитра {}", p.name);
        for c in p.stops {
            assert_eq!(c & 0xff00_0000, 0, "палитра {} содержит alpha", p.name);
        }
    }
}

#[test]
fn lut_has_256_entries_and_matches_ends() {
    let p = Palette::find("monty").unwrap();
    let lut = p.lut(false);
    assert_eq!(lut.len(), 256 * 4);

    let first = &lut[0..3];
    let last = &lut[255 * 4..255 * 4 + 3];
    let expect_first = [
        ((p.stops[0] >> 16) & 0xff) as u8,
        ((p.stops[0] >> 8) & 0xff) as u8,
        (p.stops[0] & 0xff) as u8,
    ];
    let expect_last = [
        ((p.stops[p.stops.len() - 1] >> 16) & 0xff) as u8,
        ((p.stops[p.stops.len() - 1] >> 8) & 0xff) as u8,
        (p.stops[p.stops.len() - 1] & 0xff) as u8,
    ];
    assert_eq!(first, &expect_first);
    assert_eq!(last, &expect_last);

    // обратный порядок действительно переворачивает
    let rev = p.lut(true);
    assert_eq!(&rev[0..3], &expect_last);
}

#[test]
fn custom_palette_builds_lut() {
    let spec = PaletteSpec::Stops(vec!["#ff0000".into(), "#00ff00".into()]);
    let lut = palette::lut_for(&spec, false).unwrap();
    assert_eq!(lut.len(), 1024);
    assert_eq!(&lut[0..3], &[255, 0, 0]);
    assert_eq!(&lut[255 * 4..255 * 4 + 3], &[0, 255, 0]);
}

#[test]
fn parse_hex_handles_short_and_long_forms() {
    assert_eq!(palette::parse_hex("#fff").unwrap(), 0xffffff);
    assert_eq!(palette::parse_hex("0000ff").unwrap(), 0x0000ff);
    assert!(palette::parse_hex("#12345").is_err());
    assert!(palette::parse_hex("#zzzzzz").is_err());
}

#[test]
fn unknown_palette_reports_error() {
    let spec = PaletteSpec::Name("nope".into());
    let err = palette::lut_for(&spec, false).unwrap_err().to_string();
    assert!(err.contains("нет палитры"), "{err}");
}

//! Проверки шаблонов, вариантов и реакций рецепта.

use wallgen_core::recipe::{AudioSourceKind, GeneratorKind, PowerAction, PowerCondition, Recipe};

#[test]
fn all_generators_have_variants() {
    for kind in GeneratorKind::ALL {
        assert!(
            !kind.variants().is_empty(),
            "у генератора {} нет вариантов",
            kind.name()
        );
        assert!(
            kind.variants().len() <= 8,
            "слишком много вариантов у {}",
            kind.name()
        );
    }
}

#[test]
fn all_templates_parse_and_validate() {
    let templates = wallgen_core::template::all();
    assert_eq!(
        templates.len(),
        wallgen_core::template::TEMPLATES.len(),
        "не все шаблоны разобрались"
    );
    assert!(templates.len() >= 50, "ожидалось не меньше 50 шаблонов");

    for t in &templates {
        t.recipe.validate().unwrap_or_else(|e| {
            panic!("шаблон {}: {e}", t.slug)
        });
        assert!(!t.name.is_empty(), "шаблон {} без названия", t.slug);
        assert!(
            wallgen_core::template::categories().contains(&t.category.as_str()),
            "шаблон {} в неизвестной категории {}",
            t.slug,
            t.category
        );
        // вариант входит в допустимый диапазон генератора
        let count = t.recipe.generator.kind.variants().len() as u32;
        assert!(
            t.recipe.generator.variant < count,
            "шаблон {}: вариант {} вне 0..{}",
            t.slug,
            t.recipe.generator.variant,
            count
        );
    }
}

#[test]
fn template_slugs_are_unique() {
    let mut slugs: Vec<&str> = wallgen_core::template::TEMPLATES
        .iter()
        .map(|(s, _)| *s)
        .collect();
    let total = slugs.len();
    slugs.sort_unstable();
    slugs.dedup();
    assert_eq!(slugs.len(), total, "есть повторяющиеся slug");
}

#[test]
fn every_generator_variant_is_covered_by_templates() {
    for kind in GeneratorKind::ALL {
        for (idx, variant) in kind.variants().iter().enumerate() {
            let found = wallgen_core::template::META.iter().any(|(_slug, _n, _c, k, v, _i)| {
                *k == kind.name() && *v == *variant && *k == kind.name()
            });
            assert!(
                found,
                "нет шаблона для {}[{}] ({variant}) — индекс {idx}",
                kind.name(),
                idx
            );
        }
    }
}

#[test]
fn template_toml_works_as_plain_recipe() {
    // тот же файл годится и как рецепт: секция [template] игнорируется
    let (_slug, src) = wallgen_core::template::TEMPLATES[0];
    let recipe = Recipe::from_toml(src).unwrap();
    recipe.validate().unwrap();
    assert_eq!(
        recipe.generator.kind,
        wallgen_core::template::get(wallgen_core::template::TEMPLATES[0].0)
            .unwrap()
            .recipe
            .generator
            .kind
    );
}

#[test]
fn unknown_template_reports_available() {
    let err = wallgen_core::template::get("nope").unwrap_err().to_string();
    assert!(err.contains("нет шаблона"), "{err}");
}

#[test]
fn variation_index_is_validated() {
    let mut r = Recipe::default();
    r.generator.kind = GeneratorKind::Celestial; // 4 варианта
    r.generator.variant = 3;
    r.validate().unwrap();

    r.generator.variant = 4;
    let err = r.validate().unwrap_err().to_string();
    assert!(err.contains("вариант"), "{err}");
}

#[test]
fn audio_file_source_requires_path() {
    let mut r = Recipe::default();
    r.audio.enabled = true;
    r.audio.source = AudioSourceKind::File;
    r.audio.file.clear();
    assert!(r.validate().is_err());

    r.audio.file = "track.wav".into();
    r.validate().unwrap();
}

#[test]
fn power_defaults_are_sane() {
    let p = wallgen_core::recipe::Power::default();
    assert!(p.fps_active >= p.fps_powersave);
    assert!(p.fps_min <= p.fps_powersave);
    assert!(p.fps_max >= p.fps_active);
    assert!(p.rules.iter().any(|r| matches!(r.action, PowerAction::Pause)));
}

#[test]
fn power_rule_roundtrip_through_toml() {
    let mut r = Recipe::default();
    r.power.rules = vec![
        wallgen_core::recipe::PowerRule {
            when: PowerCondition::FullscreenApp,
            secs: 0.0,
            action: PowerAction::Pause,
        },
        wallgen_core::recipe::PowerRule {
            when: PowerCondition::Silence,
            secs: 45.0,
            action: PowerAction::SetFps(12),
        },
    ];

    let toml = r.to_toml().unwrap();
    let back = Recipe::from_toml(&toml).unwrap();
    assert_eq!(back.power.rules.len(), 2);
    assert_eq!(back.power.rules[0].when, PowerCondition::FullscreenApp);
    assert_eq!(back.power.rules[1].action, PowerAction::SetFps(12));
    assert!((back.power.rules[1].secs - 45.0).abs() < 1e-6);
}

#[test]
fn power_fps_must_be_positive() {
    let mut r = Recipe::default();
    r.power.fps_active = 0;
    assert!(r.validate().is_err());

    let mut r = Recipe::default();
    r.power.rules.push(wallgen_core::recipe::PowerRule {
        when: PowerCondition::Idle,
        secs: 10.0,
        action: PowerAction::SetFps(0),
    });
    assert!(r.validate().is_err());
}

#[test]
fn animation_defaults_to_static() {
    let r = Recipe::default();
    assert!(!r.animation.enabled);
    assert!(r.animation.speed > 0.0);
}

#[test]
fn generators_are_grouped_into_categories() {
    for kind in GeneratorKind::ALL {
        let cat = kind.category();
        assert!(
            wallgen_core::template::categories().contains(&cat),
            "{} в неизвестной категории {cat}",
            kind.name()
        );
    }
}

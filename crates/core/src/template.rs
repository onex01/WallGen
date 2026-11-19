//! Шаблоны: готовые рецепты с названием и категорией.

use anyhow::{Context, Result, bail};

use crate::recipe::Recipe;
pub use crate::template_data::{META, TEMPLATES};

#[derive(Debug, Clone)]
pub struct Template {
    pub slug: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub recipe: Recipe,
}

/// Разобрать TOML шаблона: секция `[template]` — метаданные, остальное — рецепт.
pub fn parse(slug: &str, src: &str) -> Result<Template> {
    let mut value: toml::Value = toml::from_str(src).context("шаблон: неверный TOML")?;
    let meta = value
        .as_table_mut()
        .and_then(|t| t.remove("template"))
        .unwrap_or(toml::Value::Table(Default::default()));

    let get = |key: &str, fallback: &str| -> String {
        meta.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or(fallback)
            .to_string()
    };

    let recipe: Recipe = value.try_into().context("шаблон: неверный рецепт")?;
    recipe.validate()?;

    Ok(Template {
        slug: slug.to_string(),
        name: get("name", slug),
        category: get("category", recipe.generator.kind.category()),
        description: get("description", ""),
        recipe,
    })
}

/// Все шаблоны.
pub fn all() -> Vec<Template> {
    TEMPLATES
        .iter()
        .filter_map(|(slug, src)| parse(slug, src).ok())
        .collect()
}

/// Шаблон по slug.
pub fn get(slug: &str) -> Result<Template> {
    let (_, src) = TEMPLATES
        .iter()
        .find(|(s, _)| *s == slug)
        .with_context(|| format!("нет шаблона `{slug}`; список: wallgen templates"))?;
    parse(slug, src)
}

/// Категории в стабильном порядке.
pub fn categories() -> Vec<&'static str> {
    vec!["flow", "ink", "neon", "space", "pattern"]
}

pub fn category_title(cat: &str) -> &'static str {
    match cat {
        "flow" => "Потоки и градиенты",
        "ink" => "Чернила и жидкость",
        "neon" => "Неон и призма",
        "space" => "Космос и волны",
        "pattern" => "Паттерны",
        _ => "Прочее",
    }
}

/// Проверка целостности встроенных шаблонов.
pub fn validate_all() -> Result<()> {
    if TEMPLATES.is_empty() {
        bail!("нет встроенных шаблонов");
    }
    for (slug, src) in TEMPLATES {
        parse(slug, src).with_context(|| format!("шаблон `{slug}`"))?;
    }
    Ok(())
}

use ai::{Capability, ModelSpec, Provider, is_dated_model, text_generation_support, token_pricing};
use gpui_kit::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _,
        searchable_list::{SearchableGroup, SearchableListItem},
        tooltip::Tooltip,
    },
    div,
};
use unit_prefix::NumberPrefix;

use super::{Choices, Kind};
use crate::translations::Translations;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Choice {
    Default,
    Manual,
    Model(Provider, String),
}

#[derive(Clone, Debug)]
pub struct Item {
    value: Choice,
    title: SharedString,
    detail: String,
    tooltip: String,
}

fn compact_tokens(count: u32) -> String {
    // Round to three significant digits first so 999,999 becomes 1m.
    let digits = count.max(1).ilog10() + 1;
    let step = f64::from(10_u32.pow(digits.saturating_sub(3)));
    let rounded = (f64::from(count) / step).round() * step;
    match NumberPrefix::decimal(rounded) {
        NumberPrefix::Standalone(value) => value.to_string(),
        NumberPrefix::Prefixed(prefix, value) => format!("{value}{prefix}").to_ascii_lowercase(),
    }
}

impl Item {
    const fn simple(value: Choice, title: SharedString) -> Self {
        Self {
            value,
            title,
            detail: String::new(),
            tooltip: String::new(),
        }
    }

    fn model(kind: Kind, provider: Provider, model: &ModelSpec, tr: &Translations) -> Self {
        let mut facts = vec![provider.display_name().to_owned()];
        let mut lines = vec![model.id.clone()];
        if let Some(description) = &model.details.description {
            lines.push(description.clone());
        }
        if kind == Kind::Text {
            if let Some(context) = model.context_window {
                let context = compact_tokens(context);
                facts.push(format!("{context} {}", tr.text("editor-ai-context-short")));
                lines.push(format!("{context} {}", tr.text("editor-ai-context")));
            }
            if let Some(output) = model.max_output_tokens {
                lines.push(format!(
                    "{} {}",
                    compact_tokens(output),
                    tr.text("editor-ai-output")
                ));
            }
            if let Some(price) = token_pricing(model) {
                let rates = format!("${} / ${}", price.input, price.output);
                lines.push(format!("{}  {rates}", tr.text("editor-ai-rates")));
                facts.push(rates);
            }
        }
        let title = if is_dated_model(&model.id) {
            &model.id
        } else {
            &model.display_name
        };
        Self {
            title: title.clone().into(),
            value: Choice::Model(provider, model.id.clone()),
            detail: facts.join(" · "),
            tooltip: lines.join("\n"),
        }
    }
}

impl SearchableListItem for Item {
    type Value = Choice;
    fn title(&self) -> SharedString {
        self.title.clone()
    }
    fn value(&self) -> &Choice {
        &self.value
    }

    fn matches(&self, query: &str) -> bool {
        let query = query.to_lowercase();
        self.title.to_lowercase().contains(&query)
            || self.tooltip.to_lowercase().contains(&query)
            || self.detail.to_lowercase().contains(&query)
    }

    fn render(&self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Choice::Model(provider, id) = &self.value else {
            return self.title().into_any_element();
        };
        let tip = self.tooltip.clone();
        div()
            .id(SharedString::from(format!("{}:{id}", provider.id())))
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(div().min_w_0().flex_1().truncate().child(self.title()))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.detail.clone()),
            )
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .into_any_element()
    }
}

impl Choices {
    pub fn action_groups(&self, kind: Kind, tr: &Translations) -> Vec<SearchableGroup<Item>> {
        self.groups(kind, default_label(self.default_id.as_deref(), tr), tr)
    }

    pub fn groups(
        &self,
        kind: Kind,
        label: SharedString,
        tr: &Translations,
    ) -> Vec<SearchableGroup<Item>> {
        let Some((provider, models)) = &self.server else {
            return model_groups(kind, label, self.models(), tr);
        };
        let mut rows = models
            .iter()
            .filter_map(|model| {
                let support = model.support(Capability::TextGeneration);
                if support.is_unsupported() {
                    return None;
                }
                let detail = if support.is_unknown() {
                    tr.text("editor-ai-server-unverified").to_string()
                } else {
                    provider.display_name().to_owned()
                };
                Some(Item {
                    value: Choice::Model(*provider, model.id.clone()),
                    title: model.name().unwrap_or(&model.id).to_owned().into(),
                    tooltip: model.id.clone(),
                    detail,
                })
            })
            .collect::<Vec<_>>();
        rows.sort_by_cached_key(|row| row.title.to_lowercase());
        let title = if rows.is_empty() {
            "editor-ai-empty"
        } else if *provider == Provider::Ollama {
            "editor-ai-installed-models"
        } else if provider.has_local_model_discovery() {
            "editor-ai-available-models"
        } else {
            "editor-ai-server-models"
        };
        vec![selection(label, tr.text(title), tr).items(rows)]
    }
}

fn selection(label: SharedString, title: SharedString, tr: &Translations) -> SearchableGroup<Item> {
    SearchableGroup::new(title)
        .item(Item::simple(Choice::Default, label))
        .item(Item::simple(Choice::Manual, tr.text("editor-ai-manual")))
}

fn default_label(id: Option<&str>, tr: &Translations) -> SharedString {
    let label = tr.text("editor-ai-default");
    match id {
        Some(id) => format!("{label} · {id}").into(),
        None => label,
    }
}

fn model_groups<'a>(
    kind: Kind,
    default_label: SharedString,
    models: impl Iterator<Item = (Provider, &'a ModelSpec)>,
    tr: &Translations,
) -> Vec<SearchableGroup<Item>> {
    let mut main = selection(default_label, tr.text("editor-ai-selection"), tr);
    let mut regular = Vec::new();
    let mut snapshots = SearchableGroup::new(tr.text("editor-ai-snapshots"));
    for (provider, model) in models {
        let supported = match kind {
            Kind::Text => text_generation_support(model).is_supported(),
            // Mixed output modalities alone can also describe research agents.
            Kind::Image => {
                model.details.kind.as_deref() == Some("image")
                    || (model.details.kind.is_none()
                        && model.input.text
                        && model.details.output.is_some_and(|o| o.image && !o.text))
            }
        };
        if model.deprecated || !kind.supports(provider) || !supported {
            continue;
        }
        let item = Item::model(kind, provider, model, tr);
        if is_dated_model(&model.id) {
            snapshots.items.push(item);
        } else {
            regular.push(item);
        }
    }
    if regular.is_empty() && snapshots.items.is_empty() {
        main.title = tr.text(if kind == Kind::Image {
            "editor-ai-empty-images"
        } else {
            "editor-ai-empty"
        });
    }
    regular.sort_by_cached_key(|i| i.title.to_lowercase());
    let mut groups = vec![main.items(regular)];
    if !snapshots.items.is_empty() {
        snapshots
            .items
            .sort_by_cached_key(|i| i.title.to_lowercase());
        groups.push(snapshots);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_suggestions_exclude_text_models_and_token_rates() {
        let tr = Translations::load(Some("en-US")).unwrap();
        let catalogue = ai::CloudCatalogue::bundled();
        for provider in [Provider::OpenAi, Provider::Gemini, Provider::XAi] {
            let groups = model_groups(
                Kind::Image,
                default_label(None, &tr),
                catalogue.models(provider).map(|spec| (provider, spec)),
                &tr,
            );
            let mut found = false;
            for item in groups.iter().flat_map(|group| &group.items) {
                if let Choice::Model(_, id) = &item.value {
                    let spec = catalogue.models(provider).find(|m| &m.id == id).unwrap();
                    assert!(
                        !spec.deprecated
                            && (spec.details.kind.as_deref() == Some("image")
                                || spec.details.output.is_some_and(|o| o.image && !o.text))
                    );
                    assert_eq!(item.detail, provider.display_name());
                    assert!(!item.tooltip.contains("context tokens"));
                    found = true;
                }
            }
            assert!(found, "empty image picker for {provider:?}");
        }
    }

    #[test]
    fn token_counts_use_compact_decimal_units() {
        for (tokens, label) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1k"),
            (8_192, "8.19k"),
            (16_384, "16.4k"),
            (128_000, "128k"),
            (131_072, "131k"),
            (999_999, "1m"),
            (1_000_000, "1m"),
            (1_048_576, "1.05m"),
            (2_000_000, "2m"),
        ] {
            assert_eq!(compact_tokens(tokens), label);
        }
    }

    #[test]
    fn tooltip_uses_compact_token_limits_without_capability_labels() {
        let tr = Translations::load(Some("en-US")).unwrap();
        let mut model = ai::CloudCatalogue::bundled()
            .models(Provider::OpenAi)
            .find(|model| model.input.image && model.reasoning.supported())
            .unwrap()
            .clone();
        model.details.description = None;
        model.pricing = None;
        model.context_window = Some(1_048_576);
        model.max_output_tokens = Some(16_384);
        let item = Item::model(Kind::Text, Provider::OpenAi, &model, &tr);
        assert_eq!(
            item.tooltip,
            format!(
                "{}\n1.05m context tokens\n16.4k maximum output tokens",
                model.id
            )
        );
    }

    #[test]
    fn zero_rates_hide_the_price_but_keep_the_text_model() {
        let tr = Translations::load(Some("en-US")).unwrap();
        let mut model = ai::CloudCatalogue::bundled()
            .models(Provider::OpenAi)
            .find(|m| m.id == "gpt-4o-mini")
            .unwrap()
            .clone();
        model.details.description = None;
        let price = model.pricing.as_mut().unwrap();
        price.input = 0.0;
        price.output = 0.0;
        let rows = model_groups(
            Kind::Text,
            default_label(None, &tr),
            [(Provider::OpenAi, &model)].into_iter(),
            &tr,
        );
        let item = &rows[0].items[2];
        assert!(!item.detail.contains('$'));
        assert!(!item.tooltip.contains("USD"));

        model.pricing.as_mut().unwrap().output = 2.5;
        let item = Item::model(Kind::Text, Provider::OpenAi, &model, &tr);
        assert!(item.detail.contains("$0 / $2.5"));
        assert!(item.tooltip.contains("$0 / $2.5"));
    }

    #[test]
    fn picker_only_suggests_current_text_models_and_supported_snapshots() {
        let tr = Translations::load(Some("en-US")).unwrap();
        let catalogue = ai::CloudCatalogue::bundled();
        let spec = |id: &str| {
            catalogue
                .models(Provider::OpenAi)
                .find(|m| m.id == id)
                .unwrap()
        };
        let base = spec("gpt-4o-mini");
        let mut snapshot = base.clone();
        snapshot.id = "gpt-4o-mini-2024-07-18".into();
        let mut mixed = base.clone();
        mixed.id = "mixed-output".into();
        mixed.details.output.as_mut().unwrap().audio = true;
        let mut unknown = base.clone();
        unknown.id = "new-model".into();
        unknown.details.output = None;
        let mut deprecated = snapshot.clone();
        deprecated.id = "old-model-2023-01-01".into();
        deprecated.deprecated = true;
        snapshot.pricing = None;
        snapshot.context_window = None;
        let models = [
            spec("text-embedding-3-small"),
            &mixed,
            &unknown,
            &deprecated,
            &snapshot,
            spec("gpt-image-2"),
            base,
        ];
        let rows = model_groups(
            Kind::Text,
            default_label(Some("gpt-4o-mini"), &tr),
            models.into_iter().map(|model| (Provider::OpenAi, model)),
            &tr,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, tr.text("editor-ai-selection"));
        assert_eq!(rows[0].items.len(), 3);
        assert_eq!(rows[0].items[0].value, Choice::Default);
        assert!(rows[0].items[0].title.contains("gpt-4o-mini"));
        assert_eq!(rows[0].items[1].value, Choice::Manual);
        let first = &rows[0].items[2];
        assert!(first.matches("gpt-4o-mini"));
        let price = base.pricing.unwrap();
        assert_eq!(
            first.detail,
            format!(
                "OpenAI · 128k context · ${} / ${}",
                price.input, price.output
            )
        );
        assert!(first.tooltip.contains("128k context tokens"));
        assert_eq!(rows[1].title, tr.text("editor-ai-snapshots"));
        assert_eq!(rows[1].items.len(), 1);
        assert_eq!(rows[1].items[0].detail, "OpenAI");
        assert!(first.tooltip.contains("USD"));
        assert_eq!(
            rows[1].items[0].value,
            Choice::Model(Provider::OpenAi, "gpt-4o-mini-2024-07-18".into())
        );

        let filtered = model_groups(
            Kind::Text,
            default_label(Some(&deprecated.id), &tr),
            [&unknown, &deprecated]
                .into_iter()
                .map(|model| (Provider::OpenAi, model)),
            &tr,
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].title, tr.text("editor-ai-empty"));
        assert_eq!(filtered[0].items[0].value, Choice::Default);
        assert!(filtered[0].items[0].title.contains(&deprecated.id));
        assert_eq!(filtered[0].items[1].value, Choice::Manual);
    }
}

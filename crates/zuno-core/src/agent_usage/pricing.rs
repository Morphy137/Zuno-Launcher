//! The embedded price table (`resources/pricing/agent-models.json`): official API prices per
//! million tokens, updated with the app. On a flat plan the result is what the same tokens would
//! have cost through the API.

use std::sync::LazyLock;

use serde::Deserialize;

use super::Tokens;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rates {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write: f64,
    cache_write_long: f64,
}

#[derive(Clone, Copy, Debug, Deserialize)]
struct LongContext {
    /// Prompt tokens above which a request is priced with these rates.
    over: u64,
    #[serde(flatten)]
    rates: Rates,
}

#[derive(Debug, Deserialize)]
struct Model {
    id: String,
    #[serde(flatten)]
    rates: Rates,
    long: Option<LongContext>,
}

#[derive(Deserialize)]
struct Table {
    models: Vec<Model>,
}

static TABLE: LazyLock<Table> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../../resources/pricing/agent-models.json"))
        .expect("the embedded price table is checked by a test")
});

/// Whether `rest` only dates or tags the id before it. `-6` after `claude-opus-5` is another
/// version with prices of its own, better unpriced than priced as an older model.
fn is_variant(rest: &str) -> bool {
    let Some(tag) = rest.strip_prefix('-') else { return rest.is_empty() || rest.starts_with('[') };
    let word = tag.split(['-', '[']).next().unwrap_or_default();
    word == "0" || word.len() > 2 || !word.bytes().all(|b| b.is_ascii_digit())
}

/// The entry with the longest id that prefixes `model` (dated names carry a suffix).
fn find(model: &str) -> Option<&'static Model> {
    let model = model.to_ascii_lowercase();
    let model = super::model_name(&model);
    TABLE.models.iter().filter(|m| model.strip_prefix(&m.id).is_some_and(is_variant)).max_by_key(|m| m.id.len())
}

/// Price of one request.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub total: f64,
    /// What the cache reads would have cost as plain input, minus what they did cost.
    pub saved: f64,
}

/// `None` for a model the table does not know.
pub fn cost(model: &str, tokens: &Tokens) -> Option<Cost> {
    priced(model, tokens, tokens)
}

/// What the request costs without its cache buckets. The tier still follows the whole prompt,
/// cache included: the request was sent as a long one whether or not the cache is counted.
pub fn cost_without_cache(model: &str, tokens: &Tokens) -> Option<Cost> {
    priced(model, tokens, &tokens.without_cache())
}

/// `counted` priced at the tier that `request` falls in.
fn priced(model: &str, request: &Tokens, counted: &Tokens) -> Option<Cost> {
    let model = find(model)?;
    let rates = match model.long {
        Some(long) if request.prompt() > long.over => long.rates,
        _ => model.rates,
    };
    let tokens = counted;
    let per = |count: u64, price: f64| count as f64 * price / 1_000_000.0;
    Some(Cost {
        total: per(tokens.input, rates.input)
            + per(tokens.output, rates.output)
            + per(tokens.cache_read, rates.cache_read)
            + per(tokens.cache_write, rates.cache_write)
            + per(tokens.cache_write_long, rates.cache_write_long),
        saved: per(tokens.cache_read, rates.input - rates.cache_read),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_parses_and_prices_every_bucket() {
        let tokens = Tokens {
            input: 1_000_000,
            output: 1_000_000,
            reasoning: 800_000,
            cache_read: 1_000_000,
            cache_write: 1_000_000,
            cache_write_long: 1_000_000,
        };
        let opus = cost("claude-opus-5-5", &tokens).unwrap();
        assert!((opus.total - (4.0 + 20.0 + 0.2 + 5.0 + 8.0)).abs() < 1e-9);
        assert!((opus.saved - 3.8).abs() < 1e-9);
    }

    #[test]
    fn names_match_the_longest_known_id() {
        let one = Tokens { input: 1_000_000, ..Tokens::default() };
        let price = |model: &str| cost(model, &one).map(|c| c.total);
        assert_eq!(price("claude-haiku-4-5-20251001"), Some(1.0));
        assert_eq!(price("claude-opus-5"), Some(5.0));
        assert_eq!(price("claude-opus-5-6"), Some(4.0));
        assert_eq!(price("claude-opus-5-6[1m]"), Some(4.0));
        assert_eq!(price("claude-opus-4-1-20250805"), Some(15.0));
        assert_eq!(price("claude-opus-4-20250514"), Some(15.0));
        assert_eq!(price("claude-sonnet-4-5"), Some(3.0));
        assert_eq!(price("gpt-5-codex"), Some(1.25));
        assert_eq!(price("gpt-5.4-mini"), Some(0.75));
        assert_eq!(price("mystery-model"), None);
        assert_eq!(price("deepseek-v4-pro"), Some(1.32));
        assert_eq!(price("GLM-5.3"), Some(1.4));
        assert_eq!(price("glm-5.3-flash"), Some(0.15));
        assert_eq!(price("glm-5.9"), None);
        assert!(price("grok-4.5-build").is_some() && price("kimi-k3").is_some());
        // A version the table does not have yet.
        assert_eq!(price("claude-opus-5-9"), None);
        assert_eq!(price("gpt-55"), None);
        assert_eq!(price("anthropic/claude-sonnet-4.5"), Some(3.0));
        // A million prompt tokens is past the 200k tier.
        assert_eq!(price("gemini-3.1-pro-preview-customtools"), Some(4.0));
        assert_eq!(price("gemini-3.1-flash-lite"), Some(0.25));
        assert_eq!(price("gemini-4-carbon"), Some(4.0));
    }

    #[test]
    fn gemini_long_prompts_use_the_higher_tier() {
        let long = Tokens { input: 300_000, ..Tokens::default() };
        assert!((cost("gemini-3.1-pro-preview", &long).unwrap().total - 1.2).abs() < 1e-9);
    }

    #[test]
    fn leaving_the_cache_out_keeps_the_tier_of_the_whole_prompt() {
        let tokens = Tokens { input: 1_000, cache_read: 150_000, ..Tokens::default() };
        let long = cost("claude-haiku-5-5", &Tokens { input: 1_000, ..Tokens::default() }).unwrap().total;
        let kept = cost_without_cache("claude-haiku-5-5", &tokens).unwrap();
        // 1 000 input tokens at the short tier cost 0.0001; at the long tier 0.0005.
        assert!((kept.total - 0.0005).abs() < 1e-9, "{kept:?}");
        assert!(long < kept.total);
        assert_eq!(kept.saved, 0.0);
    }

    #[test]
    fn long_prompts_use_the_higher_tier() {
        let short = Tokens { input: 100_000, ..Tokens::default() };
        let long = Tokens { input: 200_000, ..Tokens::default() };
        assert!((cost("claude-haiku-5-5", &short).unwrap().total - 0.01).abs() < 1e-9);
        assert!((cost("claude-haiku-5-5", &long).unwrap().total - 0.1).abs() < 1e-9);
    }
}

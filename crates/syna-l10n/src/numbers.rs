// Enable synchronized provider payloads for Fluent’s concurrent memoizer.
use {
    fluent_bundle::FluentValue,
    icu_decimal::{
        DecimalFormatter,
        input::Decimal,
        options::{DecimalFormatterOptions, GroupingStrategy},
    },
    icu_provider as _,
    intl_memoizer::{Memoizable, concurrent::IntlLangMemoizer},
    unic_langid::LanguageIdentifier,
};

struct Numbers(DecimalFormatter);

impl Memoizable for Numbers {
    type Args = bool;
    type Error = ();

    fn construct(language: LanguageIdentifier, grouping: bool) -> Result<Self, ()> {
        let locale: icu_locale_core::Locale = language.to_string().parse().map_err(|_| ())?;
        let mut options = DecimalFormatterOptions::default();
        if !grouping {
            options.grouping_strategy = Some(GroupingStrategy::Never);
        }
        DecimalFormatter::try_new(locale.into(), options)
            .map(Self)
            .map_err(|_| ())
    }
}

/// Keep Fluent's numeric value intact for selectors. Only localize the final display.
pub fn format(value: &FluentValue, memo: &IntlLangMemoizer) -> Option<String> {
    let FluentValue::Number(number) = value else {
        return None;
    };
    let decimal = number.as_string().parse::<Decimal>().ok()?;
    memo.with_try_get::<Numbers, _, _>(number.options.use_grouping, |formatter| {
        formatter.0.format(&decimal).to_string()
    })
    .ok()
}

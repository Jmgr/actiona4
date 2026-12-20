use std::{fmt, str::FromStr, time::Duration};

use const_default::ConstDefault;
use derive_more::Deref;
use jiff::fmt::{
    StdFmtWrite,
    friendly::{Spacing, SpanParser, SpanPrinter},
};
use macros::Parameter;
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, MapAccess, Visitor},
};

use super::ParameterSummary;
use crate::actions::SummaryFormatter;

#[derive(Clone, Copy, Debug, Default, Deref, Eq, Ord, PartialEq, PartialOrd)]
pub struct DurationValue(Duration);

impl DurationValue {
    pub const ZERO: Self = Self(Duration::ZERO);

    #[must_use]
    pub const fn new(duration: Duration) -> Self {
        Self(duration)
    }

    /// Keep a space before each unit in the editor and action summaries.
    #[must_use]
    pub fn display_text(self) -> String {
        SpanPrinter::new()
            .zero_unit(jiff::Unit::Millisecond)
            .spacing(Spacing::BetweenUnitsAndDesignators)
            .unsigned_duration_to_string(&self.0)
    }
}

impl fmt::Display for DurationValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        SpanPrinter::new()
            .print_unsigned_duration(&self.0, StdFmtWrite(f))
            .map_err(|_| fmt::Error)
    }
}

impl FromStr for DurationValue {
    type Err = jiff::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        SpanParser::new()
            .parse_unsigned_duration(value.trim())
            .map(Self)
    }
}

impl From<Duration> for DurationValue {
    fn from(duration: Duration) -> Self {
        Self(duration)
    }
}

impl From<DurationValue> for Duration {
    fn from(duration: DurationValue) -> Self {
        duration.0
    }
}

impl Serialize for DurationValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        if serializer.is_human_readable() {
            serializer.collect_str(self)
        } else {
            (self.0.as_secs(), self.0.subsec_nanos()).serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for DurationValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        if deserializer.is_human_readable() {
            deserializer.deserialize_any(DurationValueVisitor)
        } else {
            let (seconds, nanoseconds) = <(u64, u32)>::deserialize(deserializer)?;
            Ok(Self(Duration::new(seconds, nanoseconds)))
        }
    }
}

struct DurationValueVisitor;

impl<'de> Visitor<'de> for DurationValueVisitor {
    type Value = DurationValue;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(
            "a duration string, a millisecond number, or a { secs, nanos } duration object",
        )
    }

    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        v.parse()
            .map_err(|err| E::custom(format!("failed to parse duration `{v}`: {err}")))
    }

    fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        self.visit_str(&v)
    }

    fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        Ok(DurationValue(Duration::from_millis(v)))
    }

    fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        let milliseconds = u64::try_from(v)
            .map_err(|_| E::custom("duration number must be greater than or equal to 0"))?;
        Ok(DurationValue(Duration::from_millis(milliseconds)))
    }

    fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        duration_from_milliseconds(v).map(DurationValue)
    }

    fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut secs = None;
        let mut nanos = None;

        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "secs" => secs = Some(map.next_value()?),
                "nanos" => nanos = Some(map.next_value()?),
                _ => {
                    let _ = map.next_value::<de::IgnoredAny>()?;
                }
            }
        }

        let secs = secs.ok_or_else(|| de::Error::missing_field("secs"))?;
        let nanos = nanos.ok_or_else(|| de::Error::missing_field("nanos"))?;

        Ok(DurationValue(Duration::new(secs, nanos)))
    }
}

fn duration_from_milliseconds<E>(milliseconds: f64) -> Result<Duration, E>
where
    E: de::Error,
{
    Duration::try_from_secs_f64(milliseconds / 1_000.0)
        .map_err(|_| E::custom("duration number must be finite and greater than or equal to 0"))
}

impl ParameterSummary for DurationValue {
    fn parameter_summary(&self, _format: &SummaryFormatter<'_>) -> Option<String> {
        Some(self.display_text())
    }
}

#[derive(ConstDefault, Debug, Parameter)]
#[parameter(storage = DurationValue)]
pub struct DurationParameter;

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rstest::rstest;
    use serde_json::json;

    use super::DurationValue;

    #[rstest]
    #[case(Duration::ZERO, "0s")]
    #[case(Duration::from_millis(250), "250ms")]
    #[case(Duration::new(1, 500_000_000), "1s 500ms")]
    #[case(Duration::from_hours(25), "25h")]
    fn serializes_as_friendly_duration(#[case] duration: Duration, #[case] expected: &str) {
        let value = DurationValue::new(duration);

        let json = serde_json::to_value(value).expect("serialize duration");

        assert_eq!(json, json!(expected));
    }

    #[rstest]
    #[case(json!("0s"), Duration::ZERO)]
    #[case(json!("250ms"), Duration::from_millis(250))]
    #[case(json!("1.5s"), Duration::from_millis(1_500))]
    #[case(json!("25h"), Duration::from_hours(25))]
    #[case(json!(250), Duration::from_millis(250))]
    #[case(json!(1.5), Duration::from_micros(1_500))]
    #[case(json!({ "secs": 1, "nanos": 500_000_000 }), Duration::new(1, 500_000_000))]
    #[case(
        json!({ "secs": 1, "nanos": 500_000_000, "ignored": true }),
        Duration::new(1, 500_000_000)
    )]
    fn deserializes_supported_wire_formats(
        #[case] json: serde_json::Value,
        #[case] expected: Duration,
    ) {
        let duration: DurationValue = serde_json::from_value(json).expect("deserialize duration");

        assert_eq!(duration, DurationValue::new(expected));
    }

    #[test]
    fn deserializes_large_integer_milliseconds_exactly() {
        let milliseconds = 9_007_199_254_740_993_u64;
        let duration: DurationValue =
            serde_json::from_value(json!(milliseconds)).expect("deserialize duration");

        assert_eq!(
            duration,
            DurationValue::new(Duration::from_millis(milliseconds))
        );
    }

    #[rstest]
    #[case(json!("10q"))]
    #[case(json!(-1))]
    #[case(json!(f64::NAN))]
    #[case(json!({ "secs": 1 }))]
    #[case(json!({ "nanos": 1 }))]
    fn rejects_invalid_wire_formats(#[case] json: serde_json::Value) {
        let result = serde_json::from_value::<DurationValue>(json);

        assert!(result.is_err());
    }

    #[test]
    fn converts_to_and_from_std_duration() {
        let duration = Duration::from_millis(250);
        let value = DurationValue::from(duration);

        assert_eq!(*value, duration);
        assert_eq!(Duration::from(value), duration);
    }

    #[test]
    fn roundtrips_as_seconds_and_nanoseconds_in_binary_formats() {
        let duration = DurationValue::new(Duration::new(1, 500_000_000));

        let bytes = postcard::to_allocvec(&duration).expect("serialize duration");
        let decoded: DurationValue = postcard::from_bytes(&bytes).expect("deserialize duration");

        assert_eq!(decoded, duration);
    }
}

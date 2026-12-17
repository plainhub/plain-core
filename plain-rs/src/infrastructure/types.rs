#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Instant(pub plain_libs::chrono::DateTime<plain_libs::chrono::Utc>);

#[cfg(feature = "graphql")]
#[plain_graphql::Scalar]
impl plain_graphql::ScalarType for Instant {
    fn parse(value: plain_graphql::Value) -> plain_graphql::InputValueResult<Self> {
        if let plain_graphql::Value::String(s) = &value
            && let Ok(instant) = s.parse::<Self>()
        {
            return Ok(instant);
        }
        Err(plain_graphql::InputValueError::expected_type(value))
    }

    fn to_value(&self) -> plain_graphql::Value {
        plain_graphql::Value::String(self.wire())
    }
}

impl std::str::FromStr for Instant {
    type Err = plain_libs::chrono::ParseError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        plain_libs::chrono::DateTime::parse_from_rfc3339(value)
            .map(|date| Self(date.with_timezone(&plain_libs::chrono::Utc)))
    }
}

pub fn optional_instant(value: &plain_libs::serde_json::Value, key: &str) -> Option<Instant> {
    value[key].as_str()?.parse().ok()
}

impl Instant {
    pub fn from_millis(value: i64) -> Option<Self> {
        plain_libs::chrono::DateTime::from_timestamp_millis(value).map(Self)
    }

    pub fn wire(&self) -> String {
        self.0.to_rfc3339_millis()
    }
}
impl serde::Serialize for Instant {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.wire())
    }
}

impl<'de> serde::Deserialize<'de> for Instant {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = <String as serde::Deserialize>::deserialize(deserializer)?;
        value.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Long(pub i64);

#[cfg(feature = "graphql")]
#[plain_graphql::Scalar]
impl plain_graphql::ScalarType for Long {
    fn parse(value: plain_graphql::Value) -> plain_graphql::InputValueResult<Self> {
        if let plain_graphql::Value::Number(n) = &value
            && let Some(i) = n.as_i64()
        {
            return Ok(Long(i));
        }
        Err(plain_graphql::InputValueError::expected_type(value))
    }

    fn to_value(&self) -> plain_graphql::Value {
        plain_graphql::Value::from(self.0)
    }
}

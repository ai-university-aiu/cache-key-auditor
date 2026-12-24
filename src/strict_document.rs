// Import the error helpers - Purpose: A malformed document is exit code two
use crate::error_model::{error_model_configuration, Outcome};
// Import the deserialize traits - Purpose: Build values while checking keys
use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
// Import the value types - Purpose: One value form for JSON and YAML
use serde_json::{Map, Value};

// Define the largest number of values in one document - Purpose: Repeated YAML aliases must not exhaust memory
const MAXIMUM_VALUES: usize = 500_000;

// Define a wrapper value - Purpose: It refuses duplicate keys while reading
struct Strict(Value);

// Define a counter of built values - Purpose: Shared by one parse
struct Seed<'a>(&'a mut usize);

// Implement seeded reading - Purpose: Pass the counter down
impl<'de> serde::de::DeserializeSeed<'de> for Seed<'_> {
    // The built type - Purpose: A plain JSON value
    type Value = Value;
    // Read any value - Purpose: The document decides the shape
    fn deserialize<D: Deserializer<'de>>(self, source: D) -> Result<Value, D::Error> { source.deserialize_any(self) }
}

// Implement the visitor - Purpose: One method per value shape
impl<'de> Visitor<'de> for Seed<'_> {
    // The built type - Purpose: A plain JSON value
    type Value = Value;
    // Describe the expectation - Purpose: Used in error messages
    fn expecting(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result { out.write_str("a JSON or YAML value") }
    // Read a boolean - Purpose: Keep it
    fn visit_bool<E>(self, value: bool) -> Result<Value, E> { Ok(value.into()) }
    // Read a signed number - Purpose: Keep it
    fn visit_i64<E>(self, value: i64) -> Result<Value, E> { Ok(value.into()) }
    // Read an unsigned number - Purpose: Keep it
    fn visit_u64<E>(self, value: u64) -> Result<Value, E> { Ok(value.into()) }
    // Read a fraction - Purpose: Keep it
    fn visit_f64<E>(self, value: f64) -> Result<Value, E> { Ok(value.into()) }
    // Read text - Purpose: Keep it
    fn visit_str<E>(self, value: &str) -> Result<Value, E> { Ok(value.into()) }
    // Read an empty value - Purpose: Null
    fn visit_unit<E>(self) -> Result<Value, E> { Ok(Value::Null) }
    // Read a missing value - Purpose: Null
    fn visit_none<E>(self) -> Result<Value, E> { Ok(Value::Null) }
    // Read a list - Purpose: Each item is counted
    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        // Collect the items - Purpose: The result
        let mut list = Vec::new();
        // Take each item - Purpose: Count as it is built
        while let Some(item) = items.next_element_seed(Seed(&mut *self.0))? {
            // Count the value - Purpose: Bound the total
            *self.0 += 1;
            // Refuse an oversized document - Purpose: Alias expansion attack
            if *self.0 > MAXIMUM_VALUES { return Err(A::Error::custom("the document expands to too many values")); }
            // Keep the item - Purpose: In order
            list.push(item);
        }
        // Return the list - Purpose: Done
        Ok(Value::Array(list))
    }
    // Read a mapping - Purpose: A repeated key is an error
    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Value, A::Error> {
        // Collect the entries - Purpose: The result
        let mut map = Map::new();
        // Take each key - Purpose: Keys must be plain scalars
        while let Some(Strict(raw)) = entries.next_key::<Strict>()? {
            // Turn the key into text - Purpose: YAML allows numbers and booleans as keys
            let key = match raw { Value::String(text) => text, Value::Number(number) => number.to_string(), Value::Bool(flag) => flag.to_string(), Value::Null => "null".into(), _ => return Err(A::Error::custom("a mapping key is not a plain value")) };
            // Read the value - Purpose: Count as it is built
            let value = entries.next_value_seed(Seed(&mut *self.0))?;
            // Count the value - Purpose: Bound the total
            *self.0 += 1;
            // Refuse an oversized document - Purpose: Alias expansion attack
            if *self.0 > MAXIMUM_VALUES { return Err(A::Error::custom("the document expands to too many values")); }
            // Refuse a duplicate - Purpose: Two values for one name hide one of them
            if map.insert(key.clone(), value).is_some() { return Err(A::Error::custom(format!("duplicate key \"{key}\""))); }
        }
        // Return the mapping - Purpose: Done
        Ok(Value::Object(map))
    }
}

// Implement reading for the wrapper - Purpose: Used for keys and whole JSON documents
impl<'de> Deserialize<'de> for Strict {
    // Read with a fresh counter - Purpose: Each use is independent
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        // Start at zero - Purpose: Nothing built yet
        let mut count = 0;
        // Read and wrap - Purpose: Reuse the seeded reader
        source.deserialize_any(Seed(&mut count)).map(Strict)
    }
}

// Define a function that parses one JSON document - Purpose: Strict reading of configuration, waivers and rules
pub fn strict_document_json(text: &str, name: &str) -> Outcome<Value> {
    // Parse and map the failure - Purpose: The library bounds nesting depth
    serde_json::from_str::<Strict>(text).map(|value| value.0).map_err(|error| error_model_configuration(format!("{name} is not valid JSON: {error}")))
}

// Define a function that parses every document of a YAML stream - Purpose: Pipeline files may hold several
pub fn strict_document_yaml(text: &str, name: &str) -> Outcome<Vec<Value>> {
    // Collect the documents - Purpose: The result
    let mut documents = Vec::new();
    // Visit each document - Purpose: The library bounds depth and alias repetition
    for document in serde_yaml_ng::Deserializer::from_str(text) {
        // Parse it strictly - Purpose: Duplicate keys are refused
        let value = Strict::deserialize(document).map_err(|error| error_model_configuration(format!("{name} is not valid YAML: {error}")))?;
        // Keep it - Purpose: In order
        documents.push(value.0);
        // Bound the count - Purpose: A stream of many documents is not a pipeline
        if documents.len() > 100 { return Err(error_model_configuration(format!("{name} holds more than 100 YAML documents"))); }
    }
    // Return the documents - Purpose: Done
    Ok(documents)
}

// Import the error type - Purpose: Bad rule files are exit code two
use crate::error_model::Outcome;
// Import the schema check - Purpose: User rule files are validated
use crate::schema_registry::schema_registry_validate;
// Import the strict parser - Purpose: Refuse duplicate keys
use crate::strict_document::strict_document_json;
// Import serialization - Purpose: Rules are read and listed
use serde::{Deserialize, Serialize};

// Define the built in rules - Purpose: The starter set
pub const HAZARD_RULE_STARTER: &str = include_str!("../rules/hazard_rules.json");

// Derive common behavior - Purpose: Read and listed
#[derive(Debug, Clone, Deserialize, Serialize)]
// Define one rule - Purpose: What to match and how coverage is decided
pub struct HazardRule {
    // Rule name - Purpose: Waivers refer to it
    pub rule_name: String,
    // Hazard kind - Purpose: Reported
    pub hazard_kind: String,
    // Call names to match - Purpose: Exact, prefix.* or *.method
    pub match_patterns: Vec<String>,
    // Which coverage test applies - Purpose: The comparison with declared inputs
    pub coverage_test: String,
    // Plain explanation - Purpose: Shown with every hazard
    pub explanation: String,
    // Match only with at most this many arguments - Purpose: Forms that read now
    #[serde(default)]
    // Argument limit - Purpose: Read by the scanner
    pub maximum_arguments: Option<usize>,
    // Match only without this keyword - Purpose: Missing seeds
    #[serde(default)]
    // Excluding keyword - Purpose: Read by the scanner
    pub without_keyword: Option<String>,
    // Match only with one of these keywords - Purpose: Narrow broad method names
    #[serde(default)]
    // Required keywords - Purpose: Read by the scanner
    pub with_any_keyword: Vec<String>,
    // Generator family - Purpose: Which seed covers it
    #[serde(default)]
    // Family name - Purpose: Read by the scanner
    pub generator_family: Option<String>,
    // Whether the path is the object the method is called on - Purpose: Path objects
    #[serde(default)]
    // Receiver switch - Purpose: Read by the scanner
    pub path_from_receiver: bool,
}

// Derive common behavior - Purpose: Read from JSON
#[derive(Debug, Clone, Deserialize)]
// Define a seeding call - Purpose: It covers later draws of its family
pub struct SeedRule {
    // Call name - Purpose: Matched exactly
    pub pattern: String,
    // Family - Purpose: Matched with draw rules
    pub generator_family: String,
}

// Derive common behavior - Purpose: Read from JSON
#[derive(Debug, Clone, Deserialize)]
// Define a cannot see call - Purpose: Behavior hidden from static reading
pub struct CannotSeeRule {
    // Call name pattern - Purpose: What to match
    pub pattern: String,
    // Kind of blind spot - Purpose: Reported
    pub blind_spot_kind: String,
}

// Derive common behavior - Purpose: Read from JSON
#[derive(Debug, Clone, Deserialize)]
// Define the rule set - Purpose: One file of editable data
pub struct RuleSet {
    // Version label - Purpose: Printed in every report
    pub rule_set_version: String,
    // Hazard rules - Purpose: Matched in order
    pub rules: Vec<HazardRule>,
    // Seeding calls - Purpose: Coverage of randomness
    #[serde(default)]
    // Seeding list - Purpose: Read by the scanner
    pub seed_rules: Vec<SeedRule>,
    // Cannot see calls - Purpose: Blind spots per scan
    #[serde(default)]
    // Hidden behavior list - Purpose: Read by the scanner
    pub cannot_see_rules: Vec<CannotSeeRule>,
}

// Implement rule lookup - Purpose: Used by the scanner and checker
impl RuleSet {
    // Find a rule by name - Purpose: Definition level rules
    pub fn hazard_rule_named(&self, rule_name: &str) -> Option<&HazardRule> { self.rules.iter().find(|r| r.rule_name == rule_name) }
}

// Define a function that loads a rule file - Purpose: Validate, then read
pub fn hazard_rule_load(text: &str, name: &str) -> Outcome<RuleSet> {
    // Parse strictly - Purpose: Refuse duplicate keys
    let document = strict_document_json(text, name)?;
    // Check the schema - Purpose: Unknown fields are mistakes
    schema_registry_validate("hazard_rules", &document)?;
    // Read the rules - Purpose: The schema guarantees the shape
    serde_json::from_value(document).map_err(|_| crate::error_model::error_model_configuration(format!("{name} cannot be read as a rule set")))
}

// Define a function that matches a call name against a pattern - Purpose: Three simple forms
pub fn hazard_rule_matches(pattern: &str, full_name: &str) -> bool {
    // A method on any object - Purpose: *.name
    if let Some(method) = pattern.strip_prefix("*.") { return full_name.rsplit_once('.').is_some_and(|(_, last)| last == method); }
    // Anything under a module - Purpose: prefix.*
    if let Some(prefix) = pattern.strip_suffix(".*") { return full_name.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('.')); }
    // Exact name - Purpose: The common form
    pattern == full_name
}

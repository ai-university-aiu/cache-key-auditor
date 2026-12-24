// Import the records - Purpose: Hazards to mark
use crate::audit::HazardRecord;
// Import the date reader - Purpose: Expiry dates
use crate::clock::clock_parse_date;
// Import the error helper - Purpose: Bad waivers are exit code two
use crate::error_model::{error_model_configuration, Outcome};
// Import the schema check - Purpose: Owner, reason and expiry are required
use crate::schema_registry::schema_registry_validate;
// Import the pattern match - Purpose: Location patterns
use crate::source_locator::source_locator_glob;
// Import the strict parser - Purpose: Refuse duplicate keys
use crate::strict_document::strict_document_json;
// Import the deserializer - Purpose: Read waivers
use serde::Deserialize;

// Derive common behavior - Purpose: Read from JSON
#[derive(Debug, Clone, Deserialize)]
// Define one waiver - Purpose: A written, dated permission
pub struct Waiver {
    // Identifier - Purpose: Shown on the hazard
    pub waiver_identifier: String,
    // Rule - Purpose: Must match
    pub rule_name: String,
    // Step - Purpose: Must match
    pub step_name: String,
    // Location pattern - Purpose: Stars allowed
    pub location_pattern: String,
    // Owner - Purpose: Who answers for it
    pub owner: String,
    // Reason - Purpose: Why
    pub reason: String,
    // Last valid day - Purpose: Waivers end
    pub expires_at: String,
}

// Define a function that loads and checks a waiver file - Purpose: Refuse weak waivers
pub fn waiver_load(text: &str, name: &str, today: i64, maximum_days: i64) -> Outcome<Vec<Waiver>> {
    // Parse strictly - Purpose: Refuse duplicate keys
    let document = strict_document_json(text, name)?;
    // Check the schema - Purpose: Required fields
    schema_registry_validate("waiver_file", &document)?;
    // Read the list - Purpose: The schema guarantees the shape
    let waivers: Vec<Waiver> = serde_json::from_value(document.get("waivers").cloned().unwrap_or_default()).map_err(|_| error_model_configuration(format!("{name} cannot be read as waivers")))?;
    // Check each waiver - Purpose: Dates and blank text
    for waiver in &waivers {
        // Read the date - Purpose: It must exist
        let expires = clock_parse_date(&waiver.expires_at).ok_or_else(|| error_model_configuration(format!("waiver {} has no real expiry date", waiver.waiver_identifier)))?;
        // Refuse a far date - Purpose: Waivers must be looked at again
        if expires - today > maximum_days { return Err(error_model_configuration(format!("waiver {} expires more than {maximum_days} days ahead", waiver.waiver_identifier))); }
        // Refuse blank owner or reason - Purpose: Spaces are not an explanation
        if waiver.owner.trim().is_empty() || waiver.reason.trim().is_empty() { return Err(error_model_configuration(format!("waiver {} has a blank owner or reason", waiver.waiver_identifier))); }
    }
    // Return the waivers - Purpose: Done
    Ok(waivers)
}

// Define a function that marks waived hazards - Purpose: They stay visible; expired names are returned
pub fn waiver_apply(hazards: &mut [HazardRecord], waivers: &[Waiver], today: i64) -> Vec<String> {
    // Collect expired identifiers - Purpose: An expired waiver is a finding
    let mut expired = Vec::new();
    // Visit each waiver - Purpose: Apply or expire
    for waiver in waivers {
        // Past its last day - Purpose: Void
        if clock_parse_date(&waiver.expires_at).is_none_or(|day| day < today) { expired.push(waiver.waiver_identifier.clone()); continue; }
        // Mark matching hazards - Purpose: Rule, step and location
        for hazard in hazards.iter_mut().filter(|h| h.rule_name == waiver.rule_name && h.step_name == waiver.step_name && source_locator_glob(&waiver.location_pattern, &h.location)) { hazard.waived = true; hazard.waiver_reference = Some(waiver.waiver_identifier.clone()); }
    }
    // Sort for stable output - Purpose: Same report every run
    expired.sort();
    // Return them - Purpose: Done
    expired
}

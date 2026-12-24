// Import the error type - Purpose: Damaged data is reported
use crate::error_model::{error_model_configuration, Outcome};
// Import the deserializer - Purpose: Profiles are data
use serde::Deserialize;

// Derive common behavior - Purpose: Read from JSON and passed around
#[derive(Debug, Clone, Deserialize)]
// Define one framework profile - Purpose: What goes into its cache key
pub struct FrameworkProfile {
    // Framework name - Purpose: Lookup key
    pub framework_name: String,
    // Whether fixed environment settings are keyed - Purpose: Coverage of environment reads
    pub environment_in_key: bool,
    // Whether the author writes the key - Purpose: Definition and code are then outside it
    pub key_is_user_written: bool,
    // What was read to confirm this - Purpose: Frameworks change
    pub checked_against: String,
    // When it was read - Purpose: Staleness is visible
    pub checked_on: String,
}

// Derive common behavior - Purpose: Read from JSON
#[derive(Debug, Clone, Deserialize)]
// Define the profile file - Purpose: Profiles plus packages the compiler adds itself
pub struct ProfileSet {
    // Profiles - Purpose: One per framework
    pub profiles: Vec<FrameworkProfile>,
    // Requirements added by the pipeline compiler - Purpose: The author cannot pin them
    pub sdk_added_requirements: Vec<String>,
}

// Define a function that loads the built in profiles - Purpose: One program file is enough
pub fn framework_profile_load() -> Outcome<ProfileSet> {
    // Parse the built in data - Purpose: Fail loudly if damaged
    serde_json::from_str(include_str!("../rules/framework_profiles.json")).map_err(|_| error_model_configuration("the built in framework profiles are damaged"))
}

// Define a function that finds a profile - Purpose: Unknown frameworks get the most cautious one
pub fn framework_profile_find(set: &ProfileSet, framework_name: &str) -> FrameworkProfile {
    // Return the match or a cautious default - Purpose: Never assume more is keyed
    set.profiles.iter().find(|p| p.framework_name == framework_name).cloned().unwrap_or(FrameworkProfile { framework_name: framework_name.into(), environment_in_key: false, key_is_user_written: false, checked_against: "nothing".into(), checked_on: "never".into() })
}

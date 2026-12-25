// Import the serializer - Purpose: Step summaries appear in reports
use serde::Serialize;
// Import the ordered set - Purpose: Stable order
use std::collections::BTreeSet;

// Derive common behavior - Purpose: The state is reported and compared
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
// Write the states in snake case - Purpose: The published spelling
#[serde(rename_all = "snake_case")]
// Define the caching states - Purpose: Steps that are never cached have no stale result
pub enum CachingState {
    // Results are reused - Purpose: Scan the step
    Enabled,
    // The step always runs - Purpose: Skip the step
    Disabled,
    // The definition does not say - Purpose: Scan the step
    Unknown,
}

// Derive common behavior - Purpose: Built by readers and compared in tests
#[derive(Debug, Clone, Default, PartialEq)]
// Define the declared inputs - Purpose: What the definition says the step depends on
pub struct DeclaredInputs {
    // Parameter names - Purpose: Values passed to the step
    pub parameter_names: BTreeSet<String>,
    // File and folder paths or addresses - Purpose: Relative to the definition's folder
    pub input_paths: BTreeSet<String>,
    // Environment variables given a fixed value - Purpose: A value read from elsewhere is not fixed
    pub environment_settings: BTreeSet<String>,
    // Input artifact names - Purpose: Paths taken from them are declared
    pub artifact_names: BTreeSet<String>,
    // Inputs that the cache key leaves out - Purpose: Argo keys are written by hand
    pub unkeyed_names: BTreeSet<String>,
}

// Derive common behavior - Purpose: Embedded code carries its own label
#[derive(Debug, Clone, PartialEq)]
// Define code held inside the definition - Purpose: Compiled files carry the step code
pub struct EmbeddedSource {
    // Where it came from - Purpose: Shown in reports
    pub location: String,
    // The code text - Purpose: Scanned like a file
    pub text: String,
    // Lines before the code in its file - Purpose: Point at the right line
    pub line_offset: usize,
    // Only this function, when set - Purpose: One component among many in a pipeline file
    pub function_name: Option<String>,
}

// Derive common behavior - Purpose: Built by readers and faked in tests
#[derive(Debug, Clone, PartialEq)]
// Define one step - Purpose: The common form of every framework
pub struct StepRecord {
    // Step name - Purpose: Every hazard names it
    pub step_name: String,
    // Caching state - Purpose: Uncached steps are skipped
    pub caching_state: CachingState,
    // Declared inputs - Purpose: The coverage comparison
    pub declared_inputs: DeclaredInputs,
    // Container image - Purpose: Checked for a digest
    pub image_reference: Option<String>,
    // Packages installed at run time - Purpose: Checked for exact versions
    pub package_requirements: Vec<String>,
    // Command words - Purpose: They name the script to scan
    pub command_words: Vec<String>,
    // Working folder relative to the definition - Purpose: Paths in the code start here
    pub working_folder: String,
    // Code held in the definition - Purpose: Scanned when present
    pub embedded_source: Option<EmbeddedSource>,
    // Line where this step is defined - Purpose: Searches start here, zero when unknown
    pub definition_line: usize,
    // Known lines of definition items - Purpose: Keys such as image or input:name
    pub definition_lines: std::collections::BTreeMap<String, usize>,
    // Reason the step cannot be scanned, when known - Purpose: Templated or unsupported steps
    pub unscannable_reason: Option<String>,
}

// Implement the constructor - Purpose: Readers set only what they know
impl StepRecord {
    // Build a step with a name - Purpose: Every other field starts empty
    pub fn pipeline_model_step(step_name: impl Into<String>) -> StepRecord {
        // Return the empty step - Purpose: Caching is unknown until the reader says
        StepRecord { step_name: step_name.into(), caching_state: CachingState::Unknown, declared_inputs: DeclaredInputs::default(), image_reference: None, package_requirements: Vec::new(), command_words: Vec::new(), working_folder: String::new(), embedded_source: None, definition_line: 0, definition_lines: Default::default(), unscannable_reason: None }
    }
}

// Derive common behavior - Purpose: Returned by every reader
#[derive(Debug, Clone, PartialEq)]
// Define the pipeline - Purpose: Framework name and steps
pub struct PipelineModel {
    // Framework name - Purpose: Selects the profile
    pub framework_name: String,
    // Steps - Purpose: Sorted by the audit
    pub steps: Vec<StepRecord>,
}

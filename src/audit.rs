// Import the blind spot forms - Purpose: Part of the report
use crate::blind_spot::{BlindSpotRecord, BLIND_SPOT_PERMANENT};
// Import the clock - Purpose: Waiver expiry
use crate::clock::Clock;
// Import the scanner - Purpose: Code findings
use crate::code_scanner::{code_scanner_scan_events, code_scanner_unscanned, ScanContext};
// Import the settings - Purpose: Limits and maps
use crate::configuration::Configuration;
// Import the definition checker - Purpose: Definition findings
use crate::definition_checker::{definition_checker_check_step, definition_checker_record};
// Import the coverage of paths - Purpose: Declared local files
use crate::coverage_test::coverage_test_path_declared;
// Import the error type - Purpose: Failures keep their exit codes
use crate::error_model::{error_model_configuration, error_model_unreadable, Outcome};
// Import the profiles - Purpose: What each framework keys
use crate::framework_profile::{framework_profile_find, framework_profile_load, FrameworkProfile, ProfileSet};
// Import the rules - Purpose: What to match
use crate::hazard_rule::{hazard_rule_load, RuleSet, HAZARD_RULE_STARTER};
// Import the path helper - Purpose: Source prefix inside the project
use crate::location::location_project_prefix;
// Import the model - Purpose: Steps
use crate::pipeline_model::{CachingState, PipelineModel, StepRecord};
// Import the reader - Purpose: The standard definition reader
use crate::pipeline_reader::pipeline_reader_read;
// Import the parser front - Purpose: Events of each unit
use crate::python_reader::{python_reader_events, python_reader_parse, CodeEvent};
// Import the locator - Purpose: Find the files of a step
use crate::source_locator::{source_locator_entry_scripts, source_locator_find_script, source_locator_imports, SourceTree};
// Import the storage trait - Purpose: The only door to files
use crate::storage_adapter::StorageAdapter;
// Import the waivers - Purpose: Apply them last
use crate::waiver::{waiver_apply, waiver_load};
// Import serialization - Purpose: The report is written
use serde::Serialize;
// Import the ordered set - Purpose: Visit each file once
use std::collections::BTreeSet;

// Define the largest number of files followed for one step - Purpose: Bounded import following
const MAXIMUM_FILES_PER_STEP: usize = 500;

// Derive common behavior - Purpose: Sorted and written
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
// Define one hazard - Purpose: Step, rule, place and reason
pub struct HazardRecord {
    // Step name - Purpose: Where in the pipeline
    pub step_name: String,
    // Rule name - Purpose: Which rule
    pub rule_name: String,
    // Hazard kind - Purpose: Which sort
    pub hazard_kind: String,
    // File or definition - Purpose: Where
    pub location: String,
    // Line - Purpose: Zero when not known
    pub line_number: usize,
    // What matched - Purpose: Shortened and masked
    pub matched_text: String,
    // Why it is not covered - Purpose: Explain every hazard
    pub coverage_reason: String,
    // Whether waived - Purpose: Waived hazards stay visible
    pub waived: bool,
    // Which waiver - Purpose: Trace the permission
    pub waiver_reference: Option<String>,
}

// Derive common behavior - Purpose: Sorted and written
#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
// Define one thing that could not be scanned - Purpose: Never counted as clean
pub struct UnscannedItem {
    // Step name - Purpose: Where in the pipeline
    pub step_name: String,
    // File or word - Purpose: What
    pub location: String,
    // Reason - Purpose: Why
    pub reason: String,
}

// Derive common behavior - Purpose: Written in the report
#[derive(Debug, Clone, Serialize, PartialEq)]
// Define one step summary - Purpose: Show what was looked at
pub struct StepSummary {
    // Step name - Purpose: Identify
    pub step_name: String,
    // Caching state - Purpose: Why it was or was not scanned
    pub caching_state: CachingState,
    // Code scanned - Purpose: Evidence
    pub source_units: Vec<String>,
}

// Derive common behavior - Purpose: Filled during the scan
#[derive(Debug, Default)]
// Define the growing findings - Purpose: Passed to scanner and checker
pub struct AuditFindings {
    // Hazards - Purpose: The main result
    pub hazards: Vec<HazardRecord>,
    // Unscanned items - Purpose: Incompleteness
    pub unscanned_items: Vec<UnscannedItem>,
    // Blind spots met - Purpose: Honesty
    pub cannot_see: Vec<BlindSpotRecord>,
}

// Derive common behavior - Purpose: Written as JSON
#[derive(Debug, Clone, Serialize)]
// Define the report - Purpose: Sorted and without any time stamp
pub struct AuditReport {
    // Report format version - Purpose: Readers can check it
    pub schema_version: String,
    // Tool version - Purpose: Reproducibility
    pub tool_version: String,
    // Rule set version - Purpose: Reproducibility
    pub rule_set_version: String,
    // Framework read - Purpose: Which profile applied
    pub framework_name: String,
    // Verdict - Purpose: Never the word safe
    pub verdict: String,
    // Steps - Purpose: What was looked at
    pub steps: Vec<StepSummary>,
    // Hazards - Purpose: Findings
    pub hazards: Vec<HazardRecord>,
    // Unscanned - Purpose: Gaps
    pub unscanned_items: Vec<UnscannedItem>,
    // Blind spots met - Purpose: Gaps
    pub cannot_see: Vec<BlindSpotRecord>,
    // Expired waivers - Purpose: A finding of their own
    pub expired_waivers: Vec<String>,
    // What can never be seen - Purpose: Printed beside every verdict
    pub permanent_blind_spots: Vec<String>,
}

// Derive common behavior - Purpose: Built by the command line and by tests
#[derive(Debug, Clone, Default)]
// Define what one scan needs - Purpose: Locations and settings
pub struct ScanRequest {
    // Definition location - Purpose: Required
    pub pipeline: String,
    // Source folder - Purpose: Required
    pub source: String,
    // Rule file - Purpose: Replaces the starter rules
    pub rules: Option<String>,
    // Settings - Purpose: Limits and maps
    pub configuration: Configuration,
}

// Define the definition reader trait - Purpose: Tests replace the reader
pub trait DefinitionReader {
    // Turn definition text into steps - Purpose: One method
    fn audit_read_definition(&self, location: &str, text: &str) -> Outcome<PipelineModel>;
}

// Define the standard reader - Purpose: Chooses among the four forms
pub struct StandardReader;

// Implement the standard reader - Purpose: Delegate
impl DefinitionReader for StandardReader {
    // Read the definition - Purpose: Delegate to the reader module
    fn audit_read_definition(&self, location: &str, text: &str) -> Outcome<PipelineModel> { pipeline_reader_read(location, text) }
}

// Define a function that reads a whole text input - Purpose: Bounded and readable as text
pub fn audit_read_text(storage: &dyn StorageAdapter, location: &str, limit: usize) -> Outcome<String> {
    // Read the bytes - Purpose: Bounded
    let bytes = storage.storage_adapter_read_bytes(location, limit)?;
    // Refuse oversize inputs - Purpose: Never work on a cut off document
    if bytes.len() > limit { return Err(error_model_unreadable(format!("{location} is larger than {limit} bytes"))); }
    // Require text - Purpose: Binary files are unreadable input
    String::from_utf8(bytes).map_err(|_| error_model_unreadable(format!("{location} is not UTF-8 text")))
}

// Define a function that chooses the verdict - Purpose: Hazards first, then gaps
pub fn audit_choose_verdict(findings: &AuditFindings) -> &'static str {
    // Any hazard not waived - Purpose: Findings
    if findings.hazards.iter().any(|h| !h.waived) { return "hazards_found"; }
    // Any gap - Purpose: Never call unseen code clean
    if !findings.unscanned_items.is_empty() { return "incomplete_scan"; }
    // Nothing found - Purpose: Not a proof of safety
    "no_hazard_found"
}

// Define the shared parts of one scan - Purpose: Keep the step function small
struct Scan<'a> {
    // Storage - Purpose: Read sources
    storage: &'a dyn StorageAdapter,
    // Request - Purpose: Settings
    request: &'a ScanRequest,
    // Rules - Purpose: Matching
    rules: RuleSet,
    // Profiles - Purpose: Keyed things
    profiles: ProfileSet,
    // Source tree - Purpose: Listed files
    tree: SourceTree,
}

// Define one piece of code waiting to be scanned - Purpose: Embedded or a file
struct Unit {
    // Report location - Purpose: Shown in findings
    location: String,
    // Path under the source root for files - Purpose: Import resolution
    relative: Option<String>,
}

// Implement the scan of steps - Purpose: Follow code and imports
impl Scan<'_> {
    // Scan one step - Purpose: Entry code, then everything it imports
    fn audit_scan_step(&self, step: &StepRecord, profile: &FrameworkProfile, findings: &mut AuditFindings) -> Outcome<Vec<String>> {
        // Make the context - Purpose: Seeds are shared by the units of one step
        let mut context = ScanContext { step, rules: &self.rules, profile, seeded: BTreeSet::new() };
        // Queue the units - Purpose: First in first out keeps entry code first
        let mut queue: std::collections::VecDeque<Unit> = std::collections::VecDeque::new();
        // Remember queued files - Purpose: Each once
        let mut seen: BTreeSet<String> = BTreeSet::new();
        // Note a mapped file - Purpose: The user's word comes first
        let mapped = self.request.configuration.step_source_map.get(&step.step_name);
        // Choose the entry code - Purpose: Mapped, embedded or named by the command
        if let Some(word) = mapped {
            // Resolve the mapped file - Purpose: Report when missing
            match source_locator_find_script(&self.tree, "", word) { Some(found) => { seen.insert(found.clone()); queue.push_back(Unit { location: self.tree.source_locator_location(&found), relative: Some(found) }); } None => code_scanner_unscanned(&step.step_name, word, "source_not_found", findings) }
        // Otherwise use code held in the definition - Purpose: Compiled files carry it
        } else if let Some(embedded) = &step.embedded_source {
            // Queue the embedded code - Purpose: No file to read
            queue.push_back(Unit { location: embedded.location.clone(), relative: None });
        } else {
            // Read the command - Purpose: Find scripts
            let entries = source_locator_entry_scripts(&self.tree, step);
            // Report parts not scanned - Purpose: Nothing silent
            for (reason, word) in &entries.missed { code_scanner_unscanned(&step.step_name, word, reason, findings); }
            // A step naming no code at all - Purpose: The image entry point hides it
            if entries.found.is_empty() && entries.missed.is_empty() { code_scanner_unscanned(&step.step_name, "(no command)", "source_not_found", findings); }
            // Queue the scripts - Purpose: Each once
            for found in entries.found { if seen.insert(found.clone()) { queue.push_back(Unit { location: self.tree.source_locator_location(&found), relative: Some(found) }); } }
        }
        // Collect scanned locations - Purpose: Evidence in the report
        let mut scanned = Vec::new();
        // Scan until the queue is empty - Purpose: Follow imports
        while let Some(unit) = queue.pop_front() {
            // Get the text, offset and function - Purpose: Embedded code or a file
            let (text, offset, function) = match (&unit.relative, &step.embedded_source) {
                // Embedded code - Purpose: Already in memory
                (None, Some(embedded)) => (embedded.text.clone(), embedded.line_offset, embedded.function_name.clone()),
                // A listed file - Purpose: Read it with limits
                (Some(relative), _) => {
                    // Links are not followed - Purpose: They could leave the folder
                    if self.tree.files.get(relative) == Some(&true) { code_scanner_unscanned(&step.step_name, &unit.location, "symbolic_link", findings); continue; }
                    // Read the file - Purpose: A failed read stops the run
                    let bytes = self.storage.storage_adapter_read_bytes(&unit.location, self.request.configuration.maximum_file_bytes)?;
                    // Too large files are listed - Purpose: Bounded work
                    if bytes.len() > self.request.configuration.maximum_file_bytes { code_scanner_unscanned(&step.step_name, &unit.location, "file_too_large", findings); continue; }
                    // Non text files are listed - Purpose: Cannot be parsed
                    let Ok(text) = String::from_utf8(bytes) else { code_scanner_unscanned(&step.step_name, &unit.location, "not_utf8_text", findings); continue };
                    // A local file outside the declared inputs is not keyed - Purpose: Editing it keeps the old result
                    if !coverage_test_path_declared(&step.declared_inputs, &self.tree.source_locator_project_path(relative)) { definition_checker_record(&self.rules, "undeclared_local_import", &step.step_name, &unit.location, 0, relative, findings); }
                    // Hand over the text - Purpose: Whole file
                    (text, 0, None)
                }
                // Nothing to read - Purpose: Unreachable by construction
                (None, None) => continue,
            };
            // Parse the code - Purpose: A failure is listed, never clean
            let module = match python_reader_parse(&text) { Ok(module) => module, Err(reason) => { code_scanner_unscanned(&step.step_name, &unit.location, &reason, findings); continue } };
            // Walk it - Purpose: Events in reading order
            let events = python_reader_events(&module, function.as_deref());
            // Note the unit - Purpose: Evidence
            scanned.push(unit.location.clone());
            // Judge the events - Purpose: Hazards and blind spots
            code_scanner_scan_events(&mut context, &events, &unit.location, offset, findings);
            // Follow local imports - Purpose: Helpers are part of the step
            for event in &events {
                // Only imports matter here - Purpose: Skip other events
                let CodeEvent::Import { module, level, names, .. } = event else { continue };
                // Resolve from the importing file - Purpose: Embedded code searches the root
                for found in source_locator_imports(&self.tree, unit.relative.as_deref().unwrap_or(""), module, *level, names) {
                    // Stop past the limit - Purpose: Say what was left out
                    if seen.len() >= MAXIMUM_FILES_PER_STEP { code_scanner_unscanned(&step.step_name, &found, "too_many_imported_files", findings); continue; }
                    // Queue each new file - Purpose: Once
                    if seen.insert(found.clone()) { queue.push_back(Unit { location: self.tree.source_locator_location(&found), relative: Some(found) }); }
                }
            }
        }
        // Return what was scanned - Purpose: For the step summary
        Ok(scanned)
    }
}

// Define a function that runs one scan - Purpose: Read, scan, waive, judge
pub fn audit_run_scan(request: &ScanRequest, storage: &dyn StorageAdapter, clock: &dyn Clock, reader: &dyn DefinitionReader) -> Outcome<AuditReport> {
    // Shorten the settings name - Purpose: Used often
    let settings = &request.configuration;
    // Set the limit for documents - Purpose: Definitions may be larger than one source file
    let document_limit = settings.maximum_file_bytes.max(4 * 1_048_576);
    // Load the rules - Purpose: Starter rules or the user's file
    let rules = match &request.rules { Some(at) => hazard_rule_load(&audit_read_text(storage, at, document_limit)?, at)?, None => hazard_rule_load(HAZARD_RULE_STARTER, "the built in rules")? };
    // Load the waivers - Purpose: Checked before any work
    let waivers = match &settings.waiver_file_location { Some(at) => waiver_load(&audit_read_text(storage, at, document_limit)?, at, clock.clock_today(), settings.maximum_waiver_days)?, None => Vec::new() };
    // Read the definition - Purpose: Text first
    let definition = audit_read_text(storage, &request.pipeline, document_limit)?;
    // Parse it - Purpose: The common form
    let model = reader.audit_read_definition(&request.pipeline, &definition)?;
    // List the source folder - Purpose: The only files that may be read
    let listed = storage.storage_adapter_list_files(&request.source)?;
    // Build the tree - Purpose: With the project prefix
    let tree = SourceTree::source_locator_tree(&request.source, &location_project_prefix(&request.pipeline, &request.source), listed, &settings.ignore_patterns);
    // Gather the shared parts - Purpose: One scan object
    let scan = Scan { storage, request, rules, profiles: framework_profile_load()?, tree };
    // Pick the profile - Purpose: What this framework keys
    let profile = framework_profile_find(&scan.profiles, &model.framework_name);
    // Start the findings - Purpose: Empty
    let mut findings = AuditFindings::default();
    // Start the summaries - Purpose: Empty
    let mut steps = Vec::new();
    // Visit each step - Purpose: Uncached steps cannot be stale
    for step in &model.steps {
        // Scanned locations - Purpose: Empty for skipped steps
        let mut sources = Vec::new();
        // Scan cached and unknown steps - Purpose: Caution
        if step.caching_state != CachingState::Disabled {
            // Check the definition itself - Purpose: Image, packages, keys
            definition_checker_check_step(step, &scan.rules, &scan.profiles.sdk_added_requirements, &request.pipeline, &definition, &mut findings);
            // Templated or unsupported steps are listed - Purpose: Never guess
            match &step.unscannable_reason { Some(reason) => code_scanner_unscanned(&step.step_name, &request.pipeline, reason, &mut findings), None => sources = scan.audit_scan_step(step, &profile, &mut findings)? }
            // A hand written key cannot follow code or image changes - Purpose: Tell the reader
            if profile.key_is_user_written && step.caching_state == CachingState::Enabled { findings.cannot_see.push(BlindSpotRecord { step_name: step.step_name.clone(), location: request.pipeline.clone(), line_number: 0, blind_spot_kind: "definition_outside_cache_key".into(), message: "the cache key is written by hand, so changes to the script, image or settings may not change it".into() }); }
        }
        // Note compiled files in the source folder once per step - Purpose: Their reads are invisible
        if !sources.is_empty() { for name in scan.tree.files.keys().filter(|n| n.ends_with(".so") || n.ends_with(".pyd")) { findings.cannot_see.push(BlindSpotRecord { step_name: step.step_name.clone(), location: scan.tree.source_locator_location(name), line_number: 0, blind_spot_kind: "native_extension".into(), message: "a compiled file in the source folder is not read".into() }); } }
        // Keep the summary - Purpose: Every step appears
        steps.push(StepSummary { step_name: step.step_name.clone(), caching_state: step.caching_state, source_units: sources });
    }
    // Refuse a definition with no steps - Purpose: An empty scan is not clean
    if model.steps.is_empty() { return Err(error_model_configuration(format!("{} holds no step", request.pipeline))); }
    // Apply the waivers - Purpose: After all hazards exist
    let expired_waivers = waiver_apply(&mut findings.hazards, &waivers, clock.clock_today());
    // Sort the steps - Purpose: Stable output
    steps.sort_by(|a, b| a.step_name.cmp(&b.step_name));
    // Sort the hazards - Purpose: Step, place, line, rule
    findings.hazards.sort_by(|a, b| (&a.step_name, &a.location, a.line_number, &a.rule_name, &a.matched_text).cmp(&(&b.step_name, &b.location, b.line_number, &b.rule_name, &b.matched_text)));
    // Drop repeats - Purpose: One line reported once
    findings.hazards.dedup();
    // Sort the gaps - Purpose: Stable output
    findings.unscanned_items.sort();
    // Drop repeats - Purpose: Listed once
    findings.unscanned_items.dedup();
    // Sort the blind spots - Purpose: Stable output
    findings.cannot_see.sort();
    // Drop repeats - Purpose: Listed once
    findings.cannot_see.dedup();
    // Choose the verdict - Purpose: From the findings
    let verdict = audit_choose_verdict(&findings).to_string();
    // Return the report - Purpose: Done
    Ok(AuditReport { schema_version: "1".into(), tool_version: env!("CARGO_PKG_VERSION").into(), rule_set_version: scan.rules.rule_set_version.clone(), framework_name: model.framework_name, verdict, steps, hazards: findings.hazards, unscanned_items: findings.unscanned_items, cannot_see: findings.cannot_see, expired_waivers, permanent_blind_spots: BLIND_SPOT_PERMANENT.iter().map(|s| s.to_string()).collect() })
}

// Define a function that gives the exit code of a report - Purpose: One rule for every caller
pub fn audit_exit_code(report: &AuditReport, fail_on_cannot_see: bool) -> i32 {
    // A finding, an expired waiver, or a strict blind spot - Purpose: Code one
    i32::from(report.verdict != "no_hazard_found" || !report.expired_waivers.is_empty() || (fail_on_cannot_see && !report.cannot_see.is_empty()))
}

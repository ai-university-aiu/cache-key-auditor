// Import the record types - Purpose: What the scanner produces
use crate::audit::{AuditFindings, HazardRecord, UnscannedItem};
// Import the blind spot record - Purpose: Things seen but not followed
use crate::blind_spot::BlindSpotRecord;
// Import the coverage tests - Purpose: The comparison with declared inputs
use crate::coverage_test::{coverage_test_file_covered, coverage_test_fixed_revision, coverage_test_has_digest, coverage_test_path_declared, coverage_test_seed_covers};
// Import the profile - Purpose: What the framework keys
use crate::framework_profile::FrameworkProfile;
// Import the rules - Purpose: What to match
use crate::hazard_rule::{hazard_rule_matches, HazardRule, RuleSet};
// Import the step - Purpose: Declared inputs
use crate::pipeline_model::StepRecord;
// Import the events - Purpose: What the code does
use crate::python_reader::{CodeCall, CodeEvent, CodeValue};
// Import the ordered set - Purpose: Seeded families
use std::collections::BTreeSet;

// Define the scan context of one step - Purpose: Shared by every unit of the step
pub struct ScanContext<'a> {
    // The step - Purpose: Declared inputs
    pub step: &'a StepRecord,
    // The rules - Purpose: What to match
    pub rules: &'a RuleSet,
    // The profile - Purpose: What is keyed
    pub profile: &'a FrameworkProfile,
    // Generator families seeded so far - Purpose: Reading order
    pub seeded: BTreeSet<String>,
}

// Define a function that hides secrets in shown text - Purpose: Reports must not leak passwords or tokens
pub fn code_scanner_mask(text: &str) -> String {
    // Drop query strings - Purpose: They often carry keys
    let mut shown = match text.split_once('?') { Some((head, _)) if head.contains("://") => format!("{head}?***"), _ => text.to_string() };
    // Hide user and password in addresses - Purpose: scheme://user:secret@host
    if let Some((scheme, rest)) = shown.clone().split_once("://") && let Some(at) = rest.split('/').next().and_then(|authority| authority.rfind('@')) { shown = format!("{scheme}://***{}", &rest[at..]); }
    // Hide long unbroken words - Purpose: They look like keys
    let shown: String = shown.split_inclusive(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '=')).map(|piece| { let word = piece.trim_end_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '=')); if word.len() >= 24 && word.bytes().any(|b| b.is_ascii_digit()) { format!("***{}", &piece[word.len()..]) } else { piece.to_string() } }).collect();
    // Shorten - Purpose: One line in a report
    shown.chars().filter(|c| !c.is_control()).take(100).collect()
}

// Define a function that says whether a rule's extra conditions hold - Purpose: Argument count and keywords
fn code_scanner_conditions(rule: &HazardRule, call: &CodeCall) -> bool {
    // Look for a keyword - Purpose: Shared test
    let has = |name: &str| call.keywords.iter().any(|(k, _)| k == name);
    // All conditions must hold - Purpose: Narrow matches
    rule.maximum_arguments.is_none_or(|most| call.arguments.len() <= most) && !rule.without_keyword.as_deref().is_some_and(has) && (rule.with_any_keyword.is_empty() || rule.with_any_keyword.iter().any(|k| has(k)))
}

// Define a function that picks the path argument of a call - Purpose: First argument or a path keyword
fn code_scanner_argument(call: &CodeCall, keywords: &[&str]) -> Option<CodeValue> {
    // Take the first argument or a named one - Purpose: Both styles
    call.arguments.first().cloned().or_else(|| call.keywords.iter().find(|(k, _)| keywords.contains(&k.as_str())).map(|(_, v)| v.clone()))
}

// Define a function that records one hazard - Purpose: One place builds records
fn code_scanner_record(context: &ScanContext, rule: &HazardRule, location: &str, line: usize, matched: &str, findings: &mut AuditFindings) {
    // Push the record - Purpose: Not yet waived
    findings.hazards.push(HazardRecord { step_name: context.step.step_name.clone(), rule_name: rule.rule_name.clone(), hazard_kind: rule.hazard_kind.clone(), location: location.into(), line_number: line, matched_text: code_scanner_mask(matched), coverage_reason: rule.explanation.clone(), waived: false, waiver_reference: None });
}

// Define a function that records one blind spot - Purpose: One place builds records
fn code_scanner_blind(context: &ScanContext, kind: &str, location: &str, line: usize, message: String, findings: &mut AuditFindings) {
    // Push the record - Purpose: Listed in the report
    findings.cannot_see.push(BlindSpotRecord { step_name: context.step.step_name.clone(), location: location.into(), line_number: line, blind_spot_kind: kind.into(), message });
}

// Define a function that judges one environment read - Purpose: Fixed and keyed settings are covered
fn code_scanner_environment(context: &ScanContext, variable: Option<&str>, location: &str, line: usize, findings: &mut AuditFindings) {
    // Covered only when the framework keys settings and the step fixes this one - Purpose: Otherwise the value can move
    if context.profile.environment_in_key && variable.is_some_and(|v| context.step.declared_inputs.environment_settings.contains(v)) { return; }
    // Record under the environment rule - Purpose: Removed rules stay removed
    if let Some(rule) = context.rules.hazard_rule_named("environment_read") { code_scanner_record(context, rule, location, line, &format!("environment variable {}", variable.unwrap_or("(all or computed)")), findings); }
}

// Define a function that judges one call against one rule - Purpose: Apply its coverage test
fn code_scanner_judge(context: &ScanContext, rule: &HazardRule, call: &CodeCall, location: &str, line: usize, findings: &mut AuditFindings) {
    // Take the declared inputs - Purpose: Short name
    let inputs = &context.step.declared_inputs;
    // Describe the match - Purpose: Name and first constant argument
    let matched = match call.arguments.first() { Some(CodeValue::Text(t)) => format!("{}(\"{}\")", call.full_name, code_scanner_mask(t)), _ => call.full_name.clone() };
    // Choose by coverage test - Purpose: Each kind of declared input
    match rule.coverage_test.as_str() {
        // Environment reads - Purpose: By variable name
        "environment_set" => { let variable = match code_scanner_argument(call, &["key"]) { Some(CodeValue::Text(t)) => Some(t), _ => None }; code_scanner_environment(context, variable.as_deref(), location, line, findings) }
        // File reads - Purpose: Declared paths and artifact paths
        "path_declared" => {
            // Skip writing modes - Purpose: A write is not a hidden input
            if call.full_name.ends_with("open") && matches!(code_scanner_argument_at(call, usize::from(!rule.path_from_receiver), "mode"), Some(CodeValue::Text(m)) if (m.contains('w') || m.contains('a') || m.contains('x')) && !m.contains('+')) { return; }
            // Find the path value - Purpose: Receiver or first argument
            let value = if rule.path_from_receiver { call.receiver.clone() } else { code_scanner_argument(call, &["file", "path", "filepath_or_buffer", "database", "source", "f", "pathname", "top"]) };
            // A listing with no argument reads the working folder - Purpose: os.listdir()
            let value = value.unwrap_or(CodeValue::Text(".".into()));
            // Covered paths are quiet - Purpose: Declared
            if coverage_test_file_covered(inputs, &context.step.working_folder, &value) { return; }
            // Judge what is left - Purpose: Address, constant or computed
            match &value {
                // An address read as a file - Purpose: Report as external
                CodeValue::Text(path) | CodeValue::Computed { start: path, .. } if path.contains("://") => { if !coverage_test_has_digest(path) && let Some(external) = context.rules.hazard_rule_named("external_address") { code_scanner_record(context, external, location, line, &format!("{}(\"{}\")", call.full_name, code_scanner_mask(path)), findings); } }
                // A constant path - Purpose: A hazard
                CodeValue::Text(path) => code_scanner_record(context, rule, location, line, &format!("{}(\"{}\")", call.full_name, code_scanner_mask(path)), findings),
                // A path from a declared string parameter - Purpose: Its content is not keyed
                CodeValue::Computed { root, .. } if inputs.parameter_names.contains(root) => code_scanner_record(context, rule, location, line, &format!("{} of the path in parameter {root}", call.full_name), findings),
                // Unknown paths - Purpose: Say that the tool cannot tell
                _ => code_scanner_blind(context, "unresolved_path", location, line, format!("{} reads a path that is computed while running", call.full_name), findings),
            }
        }
        // External services - Purpose: Digest or declared address
        "reference_has_digest" => { let covered = matches!(code_scanner_argument(call, &["url"]), Some(CodeValue::Text(t)) if coverage_test_has_digest(&t) || coverage_test_path_declared(inputs, &t)); if !covered { code_scanner_record(context, rule, location, line, &matched, findings) } }
        // Models and datasets - Purpose: Fixed revision or declared files
        "reference_has_revision" => {
            // Check the revision keyword - Purpose: Commit or digest
            let pinned = call.keywords.iter().any(|(k, v)| k == "revision" && matches!(v, CodeValue::Text(t) if coverage_test_fixed_revision(t)));
            // Check a declared local folder or digest - Purpose: Not a moving name
            let local = code_scanner_argument(call, &["pretrained_model_name_or_path", "path", "repo_id"]).is_some_and(|v| coverage_test_file_covered(inputs, &context.step.working_folder, &v) || matches!(&v, CodeValue::Text(t) if coverage_test_has_digest(t)));
            // Record when neither holds - Purpose: The content can change
            if !pinned && !local { code_scanner_record(context, rule, location, line, &matched, findings) }
        }
        // Random draws - Purpose: A seed of the same family
        "generator_seeded" => if !rule.generator_family.as_ref().is_some_and(|f| context.seeded.contains(f)) { code_scanner_record(context, rule, location, line, &matched, findings) },
        // Never covered - Purpose: Clocks and unseeded sources
        "never" => code_scanner_record(context, rule, location, line, &matched, findings),
        // Definition level rules match no code - Purpose: Handled by the checker
        _ => {}
    }
}

// Define a function that reads a positional or keyword argument - Purpose: The open mode
fn code_scanner_argument_at(call: &CodeCall, index: usize, keyword: &str) -> Option<CodeValue> {
    // Positional first, then keyword - Purpose: Both styles
    call.arguments.get(index).cloned().or_else(|| call.keywords.iter().find(|(k, _)| k == keyword).map(|(_, v)| v.clone()))
}

// Define a function that scans the events of one unit - Purpose: Seeds, blind spots and hazards in reading order
pub fn code_scanner_scan_events(context: &mut ScanContext, events: &[CodeEvent], location: &str, line_offset: usize, findings: &mut AuditFindings) {
    // Visit each event - Purpose: Reading order
    for event in events {
        // Choose by event - Purpose: Imports are handled by the locator
        match event {
            // Followed elsewhere - Purpose: Nothing to judge
            CodeEvent::Import { .. } => {}
            // Environment reads without a call - Purpose: Subscripts
            CodeEvent::EnvironmentRead { variable, line } => code_scanner_environment(context, variable.as_deref(), location, line + line_offset, findings),
            // Calls - Purpose: Most rules
            CodeEvent::Call(call) => {
                // Place the line - Purpose: Inside the containing file
                let line = call.line + line_offset;
                // Note hidden behavior - Purpose: Cannot see list
                if let Some(blind) = context.rules.cannot_see_rules.iter().find(|r| hazard_rule_matches(&r.pattern, &call.full_name)) { code_scanner_blind(context, &blind.blind_spot_kind, location, line, format!("{} hides what is read", call.full_name), findings); }
                // Note seeding - Purpose: Only constant or declared seeds count
                let seed = call.arguments.first().or_else(|| call.keywords.iter().find(|(k, _)| k == "seed").map(|(_, v)| v));
                // Record each seeded family - Purpose: Later draws are covered
                for rule in &context.rules.seed_rules { if rule.pattern == call.full_name && coverage_test_seed_covers(&context.step.declared_inputs, seed) { context.seeded.insert(rule.generator_family.clone()); } }
                // Find the first matching rule - Purpose: One hazard per call
                if let Some(rule) = context.rules.rules.iter().find(|r| r.match_patterns.iter().any(|p| hazard_rule_matches(p, &call.full_name)) && code_scanner_conditions(r, call)) { code_scanner_judge(context, rule, call, location, line, findings); }
            }
        }
    }
}

// Define a function that records an unscanned item - Purpose: Nothing is silently clean
pub fn code_scanner_unscanned(step_name: &str, location: &str, reason: &str, findings: &mut AuditFindings) {
    // Push the item - Purpose: Listed in the report
    findings.unscanned_items.push(UnscannedItem { step_name: step_name.into(), location: code_scanner_mask(location), reason: reason.into() });
}

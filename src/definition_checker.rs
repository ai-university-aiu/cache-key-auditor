// Import the records - Purpose: What the checker produces
use crate::audit::{AuditFindings, HazardRecord};
// Import the mask - Purpose: Hide secrets in addresses
use crate::code_scanner::code_scanner_mask;
// Import the digest test - Purpose: Images pinned by content
use crate::coverage_test::{coverage_test_fixed_revision, coverage_test_has_digest};
// Import the rules - Purpose: Explanations
use crate::hazard_rule::RuleSet;
// Import the step - Purpose: What to check
use crate::pipeline_model::StepRecord;
// Import the line finder - Purpose: Point at the definition
use crate::definition_lines::definition_lines_find;

// Define a function that records a definition hazard - Purpose: Only when its rule is present
pub fn definition_checker_record(rules: &RuleSet, rule_name: &str, step_name: &str, location: &str, line: usize, matched: &str, findings: &mut AuditFindings) {
    // Skip removed rules - Purpose: Rules are editable data
    let Some(rule) = rules.hazard_rule_named(rule_name) else { return };
    // Push the record - Purpose: Not yet waived
    findings.hazards.push(HazardRecord { step_name: step_name.into(), rule_name: rule.rule_name.clone(), hazard_kind: rule.hazard_kind.clone(), location: location.into(), line_number: line, matched_text: code_scanner_mask(matched), coverage_reason: rule.explanation.clone(), waived: false, waiver_reference: None });
}

// Define a function that says whether a requirement names one exact version - Purpose: Ranges move
pub fn definition_checker_is_pinned(requirement: &str) -> bool {
    // Drop an environment marker - Purpose: It does not choose the version
    let spec = requirement.split(';').next().unwrap_or("").trim();
    // A direct reference must name a commit or digest - Purpose: name @ address
    if spec.contains("://") { return spec.rsplit(['@', '=', '/']).next().is_some_and(coverage_test_fixed_revision) || coverage_test_has_digest(spec); }
    // Otherwise exactly one == without wildcard or other bounds - Purpose: One version
    spec.split_once("==").is_some_and(|(_, version)| !version.trim_start_matches('=').is_empty() && !version.contains(['*', ',', '<', '>', '!', '~']))
}

// Define a function that checks the definition of one step - Purpose: Image, packages and unkeyed inputs
pub fn definition_checker_check_step(step: &StepRecord, rules: &RuleSet, sdk_added: &[String], location: &str, text: &str, findings: &mut AuditFindings) {
    // Give the line of one item - Purpose: The reader's exact line, else a search from the step
    let line_of = |key: String, needle: &str| step.definition_lines.get(&key).copied().unwrap_or_else(|| definition_lines_find(text, step.definition_line, needle));
    // Check the image - Purpose: A tag can move
    if let Some(image) = step.image_reference.as_ref().filter(|i| !coverage_test_has_digest(i)) { definition_checker_record(rules, "floating_image_tag", &step.step_name, location, line_of("image".into(), image), image, findings); }
    // Check each package - Purpose: Exact versions only
    for requirement in &step.package_requirements { if !sdk_added.contains(requirement) && !definition_checker_is_pinned(requirement) { definition_checker_record(rules, "unpinned_library", &step.step_name, location, line_of(format!("requirement:{requirement}"), requirement), requirement, findings); } }
    // Check inputs the key leaves out - Purpose: Hand written keys
    for name in &step.declared_inputs.unkeyed_names { definition_checker_record(rules, "unkeyed_declared_input", &step.step_name, location, line_of(format!("input:{name}"), name), name, findings); }
}

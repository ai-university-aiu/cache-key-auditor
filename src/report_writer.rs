// Import the report - Purpose: What is written
use crate::audit::AuditReport;
// Import the JSON builder - Purpose: SARIF
use serde_json::json;

// Define a function that writes the JSON form - Purpose: The contract for programs
pub fn report_writer_json(report: &AuditReport) -> String {
    // Serialize with indentation - Purpose: A plain struct cannot fail
    serde_json::to_string_pretty(report).map(|text| text + "\n").unwrap_or_default()
}

// Define a function that writes the text form - Purpose: For people
pub fn report_writer_text(report: &AuditReport) -> String {
    // Start with the verdict - Purpose: The answer first
    let mut lines = vec![format!("verdict: {}", report.verdict), format!("framework: {}", report.framework_name)];
    // Count the cached steps - Purpose: A clean verdict over nothing cached must be visible
    lines.push(format!("cached steps: {} of {}", report.steps.iter().filter(|s| s.caching_state == crate::pipeline_model::CachingState::Enabled).count(), report.steps.len()));
    // List the hazards - Purpose: Place, step, rule and reason
    for h in &report.hazards { lines.push(format!("hazard: {} {}:{} {} {} - {}{}", h.step_name, h.location, h.line_number, h.rule_name, h.matched_text, h.coverage_reason, h.waiver_reference.as_ref().map(|w| format!(" (waived by {w})")).unwrap_or_default())); }
    // List the gaps - Purpose: Never silent
    for u in &report.unscanned_items { lines.push(format!("unscanned: {} {} - {}", u.step_name, u.location, u.reason)); }
    // List the blind spots met - Purpose: Honesty
    for c in &report.cannot_see { lines.push(format!("cannot see: {} {}:{} {} - {}", c.step_name, c.location, c.line_number, c.blind_spot_kind, c.message)); }
    // List expired waivers - Purpose: They must be renewed
    for w in &report.expired_waivers { lines.push(format!("expired waiver: {w}")); }
    // Always print what can never be seen - Purpose: A verdict is not proof
    lines.push("This is not proof that the cache is correct. The tool can never see:".into());
    // One line each - Purpose: Readable
    for spot in &report.permanent_blind_spots { lines.push(format!("  {spot}")); }
    // Join the lines - Purpose: One text
    lines.join("\n") + "\n"
}

// Define a function that writes SARIF - Purpose: Code review systems read it
pub fn report_writer_sarif(report: &AuditReport) -> String {
    // Define one result - Purpose: Same shape for hazards and gaps
    let result = |rule: &str, level: &str, message: String, location: &str, line: usize| json!({"ruleId": rule, "level": level, "message": {"text": message}, "locations": [{"physicalLocation": {"artifactLocation": {"uri": location.split('#').next().unwrap_or("").replace(' ', "%20")}, "region": {"startLine": line.max(1)}}}]});
    // Turn hazards into results - Purpose: Waived ones are suppressed, not removed
    let mut results: Vec<serde_json::Value> = report.hazards.iter().map(|h| { let mut value = result(&h.rule_name, "warning", format!("step {}: {} - {}", h.step_name, h.matched_text, h.coverage_reason), &h.location, h.line_number); if h.waived { value["suppressions"] = json!([{"kind": "external", "justification": h.waiver_reference}]); } value }).collect();
    // Add the gaps - Purpose: A clean looking review must not hide them
    results.extend(report.unscanned_items.iter().map(|u| result("unscanned_item", "note", format!("step {}: not scanned - {}", u.step_name, u.reason), &u.location, 1)));
    // Collect the rule names - Purpose: The driver lists them
    let names: std::collections::BTreeSet<&str> = results.iter().filter_map(|r| r["ruleId"].as_str()).collect();
    // Describe them - Purpose: Required by some readers
    let rules: Vec<serde_json::Value> = names.iter().map(|n| json!({"id": n})).collect();
    // Assemble the log - Purpose: Version 2.1.0
    let log = json!({"$schema": "https://json.schemastore.org/sarif-2.1.0.json", "version": "2.1.0", "runs": [{"tool": {"driver": {"name": "cache_key_auditor", "version": report.tool_version, "rules": rules}}, "results": results, "properties": {"verdict": report.verdict, "permanent_blind_spots": report.permanent_blind_spots}}]});
    // Serialize - Purpose: A JSON value cannot fail
    serde_json::to_string_pretty(&log).map(|text| text + "\n").unwrap_or_default()
}

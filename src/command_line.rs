// Import the audit - Purpose: The scan
use crate::audit::{audit_exit_code, audit_read_text, audit_run_scan, ScanRequest, StandardReader};
// Import the blind spot list - Purpose: Its command
use crate::blind_spot::BLIND_SPOT_PERMANENT;
// Import the clocks - Purpose: Real or given date
use crate::clock::{clock_parse_date, Clock, FixedClock, SystemClock};
// Import the settings - Purpose: File then options
use crate::configuration::{configuration_parse, Configuration};
// Import the errors - Purpose: Exit codes
use crate::error_model::{error_model_configuration, error_model_exit_code, error_model_response, Outcome};
// Import the rules - Purpose: list_rules
use crate::hazard_rule::{hazard_rule_load, HAZARD_RULE_STARTER};
// Import the report writers - Purpose: Three forms
use crate::report_writer::{report_writer_json, report_writer_sarif, report_writer_text};
// Import the schema check - Purpose: validate_document
use crate::schema_registry::schema_registry_validate;
// Import the storage trait - Purpose: Injected
use crate::storage_adapter::StorageAdapter;
// Import the strict parser - Purpose: validate_document
use crate::strict_document::strict_document_json;
// Import the argument parser - Purpose: Options and help
use clap::{Parser, Subcommand, ValueEnum};

// Derive the parser - Purpose: Arguments become a structure
#[derive(Parser)]
// Name the program - Purpose: Help and version
#[command(name = "cache_key_auditor", version, about = "Reports what each cached pipeline step appears to read that its cache key does not cover.", rename_all = "snake_case")]
// Define the top level - Purpose: One subcommand
struct Arguments {
    // The command - Purpose: Required
    #[command(subcommand)]
    // The chosen command - Purpose: Holds its options
    command: Command,
}

// Derive the value list - Purpose: Only these forms
#[derive(Clone, Copy, ValueEnum)]
// Define the output formats - Purpose: Three forms
enum OutputFormat {
    // JSON - Purpose: Programs
    Json,
    // Text - Purpose: People
    Text,
    // SARIF - Purpose: Code review
    Sarif,
}

// Derive the value list - Purpose: Only these levels
#[derive(Clone, Copy, ValueEnum, PartialEq)]
// Define the log levels - Purpose: Quiet by default
enum LogLevel {
    // No notes - Purpose: Default
    Quiet,
    // Short notes on standard error - Purpose: Debugging a run
    Info,
}

// Derive the subcommands - Purpose: Four commands
#[derive(Subcommand)]
// Keep the command names in snake case - Purpose: Whole words
#[command(rename_all = "snake_case")]
// Define the commands - Purpose: The published interface
enum Command {
    // Scan a pipeline - Purpose: The main command
    Scan {
        // The definition - Purpose: Required input
        #[arg(long)]
        // Definition location - Purpose: The file to audit
        pipeline: String,
        // The source folder - Purpose: Required input
        #[arg(long)]
        // Source folder - Purpose: Where step code lives
        source: String,
        // A rule file - Purpose: Replace the starter rules
        #[arg(long)]
        // Optional rule file - Purpose: Replaces the starter rules
        rules: Option<String>,
        // A configuration file - Purpose: Settings in one place
        #[arg(long)]
        // Optional settings file - Purpose: Limits and maps
        configuration: Option<String>,
        // A waiver file - Purpose: Written permissions
        #[arg(long = "waiver_file")]
        // Optional waiver file - Purpose: Set hazards aside in the open
        waiver_file: Option<String>,
        // A date in place of today - Purpose: Reproducible waiver checks
        #[arg(long = "current_date")]
        // Optional date - Purpose: Replay a waiver check
        current_date: Option<String>,
        // The output form - Purpose: JSON by default
        #[arg(long = "output_format", value_enum, default_value = "json")]
        // Chosen form - Purpose: Programs, people or review systems
        output_format: OutputFormat,
        // Where to write the report - Purpose: Any location form
        #[arg(long)]
        // Optional destination - Purpose: Otherwise print
        out: Option<String>,
        // Fail when something could not be seen - Purpose: Strict teams
        #[arg(long = "fail_on_cannot_see")]
        // Strict switch - Purpose: Blind spots then fail
        fail_on_cannot_see: bool,
        // How much to log - Purpose: Quiet by default
        #[arg(long = "log_level", value_enum, default_value = "quiet")]
        // Chosen level - Purpose: Notes go to standard error
        log_level: LogLevel,
    },
    // Print what the tool can never see - Purpose: Honesty on request
    ListBlindSpots,
    // Print the rules in effect - Purpose: Explain what is matched
    ListRules {
        // A rule file - Purpose: Replace the starter rules
        #[arg(long)]
        // Optional rule file to list - Purpose: Check edited rules
        rules: Option<String>,
    },
    // Check a JSON document against a schema - Purpose: Check the contract
    ValidateDocument {
        // The document - Purpose: What to check
        #[arg(long)]
        // Document location - Purpose: The file to check
        document: String,
        // The schema name - Purpose: Which contract
        #[arg(long)]
        // Schema name - Purpose: Which shape it must have
        schema: String,
    },
}

// Define the finished command - Purpose: Tests read the outputs without a process
pub struct CommandResult {
    // Exit code - Purpose: The contract
    pub exit_code: i32,
    // Standard output - Purpose: Reports
    pub standard_output: String,
    // Standard error - Purpose: Errors and logs
    pub standard_error: String,
}

// Define a function that performs one command - Purpose: All work behind injected storage and clock
fn command_line_perform(command: Command, storage: &dyn StorageAdapter, clock: &dyn Clock, notes: &mut String) -> Outcome<(i32, String)> {
    // Set the document limit - Purpose: Bounded reading
    let limit = 4 * 1_048_576;
    // Choose the command - Purpose: One arm each
    match command {
        // The scan - Purpose: Settings, run, write
        Command::Scan { pipeline, source, rules, configuration, waiver_file, current_date, output_format, out, fail_on_cannot_see, log_level } => {
            // Load the settings - Purpose: File or defaults
            let mut settings = match &configuration { Some(at) => configuration_parse(&audit_read_text(storage, at, limit)?, at)?, None => Configuration::default() };
            // Apply the options over the file - Purpose: Options win
            settings.waiver_file_location = waiver_file.or(settings.waiver_file_location);
            // Either source of strictness counts - Purpose: Never loosen
            settings.fail_on_cannot_see |= fail_on_cannot_see;
            // Read the given date - Purpose: Reproducible waiver checks
            let given = match current_date { Some(text) => Some(FixedClock(clock_parse_date(&text).ok_or_else(|| error_model_configuration("current_date must be written as year-month-day"))?)), None => None };
            // Choose the clock - Purpose: Given date wins
            let clock: &dyn Clock = match &given { Some(fixed) => fixed, None => clock };
            // Remember strictness - Purpose: Exit code
            let strict = settings.fail_on_cannot_see;
            // Run the scan - Purpose: The work
            let report = audit_run_scan(&ScanRequest { pipeline, source, rules, configuration: settings }, storage, clock, &StandardReader)?;
            // Log a summary - Purpose: Only when asked
            if log_level == LogLevel::Info { notes.push_str(&format!("scanned {} steps, {} hazards, {} unscanned\n", report.steps.len(), report.hazards.len(), report.unscanned_items.len())); }
            // Render the report - Purpose: Chosen form
            let text = match output_format { OutputFormat::Json => report_writer_json(&report), OutputFormat::Text => report_writer_text(&report), OutputFormat::Sarif => report_writer_sarif(&report) };
            // Find the exit code - Purpose: Finding or not
            let code = audit_exit_code(&report, strict);
            // Write to a location or return for printing - Purpose: Any platform
            match out { Some(at) => { storage.storage_adapter_write_bytes(&at, text.as_bytes())?; Ok((code, String::new())) } None => Ok((code, text)) }
        }
        // The permanent list - Purpose: No input needed
        Command::ListBlindSpots => Ok((0, BLIND_SPOT_PERMANENT.join("\n") + "\n")),
        // The rules - Purpose: One line each
        Command::ListRules { rules } => {
            // Load the rules - Purpose: File or starter
            let set = match &rules { Some(at) => hazard_rule_load(&audit_read_text(storage, at, limit)?, at)?, None => hazard_rule_load(HAZARD_RULE_STARTER, "the built in rules")? };
            // Describe each rule - Purpose: Name, kind, test, patterns
            Ok((0, set.rules.iter().map(|r| format!("{} {} {} [{}] - {}\n", r.rule_name, r.hazard_kind, r.coverage_test, r.match_patterns.join(", "), r.explanation)).collect()))
        }
        // Schema check - Purpose: Any document of the tool
        Command::ValidateDocument { document, schema } => {
            // Read and parse strictly - Purpose: Duplicate keys are refused
            let value = strict_document_json(&audit_read_text(storage, &document, limit)?, &document)?;
            // Check it - Purpose: Failure is exit code two
            schema_registry_validate(&schema, &value)?;
            // Say so - Purpose: Success
            Ok((0, format!("{document} matches the {schema} schema\n")))
        }
    }
}

// Define a function that runs arguments against given storage and clock - Purpose: The testable entry
pub fn command_line_execute(arguments: Vec<std::ffi::OsString>, storage: &dyn StorageAdapter, clock: &dyn Clock) -> CommandResult {
    // Parse the arguments - Purpose: Help and mistakes end here
    let parsed = match Arguments::try_parse_from(arguments) {
        // Good arguments - Purpose: Continue
        Ok(parsed) => parsed,
        // Help, version or a mistake - Purpose: Help succeeds, mistakes are code two
        Err(problem) => return if problem.use_stderr() { CommandResult { exit_code: 2, standard_output: String::new(), standard_error: problem.to_string() } } else { CommandResult { exit_code: 0, standard_output: problem.to_string(), standard_error: String::new() } },
    };
    // Collect log notes - Purpose: Printed on standard error
    let mut notes = String::new();
    // Perform and map errors - Purpose: Every failure has a code
    match command_line_perform(parsed.command, storage, clock, &mut notes) {
        // Success or finding - Purpose: Print the output
        Ok((exit_code, standard_output)) => CommandResult { exit_code, standard_output, standard_error: notes },
        // Failure - Purpose: JSON error on standard error
        Err(error) => CommandResult { exit_code: error_model_exit_code(&error.kind), standard_output: String::new(), standard_error: notes + &error_model_response(&error) + "\n" },
    }
}

// Define a function that runs the real program - Purpose: Real storage and clock, panics become code four
pub fn command_line_run(arguments: Vec<std::ffi::OsString>) -> i32 {
    // Catch panics - Purpose: An internal fault must not look like a finding
    let outcome = std::panic::catch_unwind(|| {
        // Use local storage in the default build - Purpose: No cloud code
        #[cfg(not(feature = "cloud_storage"))]
        // Take the local adapter - Purpose: No account needed
        let storage = crate::storage_adapter::LocalStorage;
        // Use the cloud adapter when built - Purpose: Local paths still work
        #[cfg(feature = "cloud_storage")]
        // Build the adapter or stop - Purpose: A runtime failure is internal
        let storage = match crate::platform_adapter::CloudStorage::platform_adapter_new(Box::new(crate::platform_adapter::EnvironmentStoreFactory)) { Ok(storage) => storage, Err(error) => return CommandResult { exit_code: 4, standard_output: String::new(), standard_error: error_model_response(&error) } };
        // Run the command - Purpose: The work
        command_line_execute(arguments, &storage, &SystemClock)
    });
    // Handle a panic - Purpose: Code four
    let Ok(result) = outcome else { return 4 };
    // Import the writer trait - Purpose: Printing that cannot panic
    use std::io::Write;
    // Print the output - Purpose: A closed pipe is not a crash
    if std::io::stdout().write_all(result.standard_output.as_bytes()).is_err() { return 4; }
    // Print errors and notes - Purpose: Best effort
    let _ = std::io::stderr().write_all(result.standard_error.as_bytes());
    // Return the code - Purpose: For the process exit
    result.exit_code
}

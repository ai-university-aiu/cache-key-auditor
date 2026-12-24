// Import the audit parts - Purpose: The unit under test
use cache_key_auditor::audit::{audit_exit_code, audit_run_scan, DefinitionReader, ScanRequest};
// Import the clock trait - Purpose: A fake date
use cache_key_auditor::clock::{clock_parse_date, Clock, FixedClock};
// Import the errors - Purpose: Fake failures
use cache_key_auditor::error_model::{error_model_configuration, error_model_exit_code, error_model_unreadable, Outcome};
// Import the model - Purpose: Fake reader results
use cache_key_auditor::pipeline_model::{PipelineModel, StepRecord};
// Import the storage trait - Purpose: A recording fake
use cache_key_auditor::storage_adapter::{ListedFile, StorageAdapter};
// Import interior mutability - Purpose: Record calls
use std::cell::RefCell;
// Import the map - Purpose: Fake files
use std::collections::BTreeMap;

// Define a fake store - Purpose: Records every call and serves fixed files
struct FakeStorage {
    // Files by location - Purpose: Served on read
    files: BTreeMap<String, String>,
    // Calls made - Purpose: Checked by tests
    calls: RefCell<Vec<String>>,
}

// Implement the trait - Purpose: No disk is touched
impl StorageAdapter for FakeStorage {
    // Serve a file or fail - Purpose: Record the read
    fn storage_adapter_read_bytes(&self, location: &str, _limit: usize) -> Outcome<Vec<u8>> {
        // Record it - Purpose: Order matters
        self.calls.borrow_mut().push(format!("read {location}"));
        // Serve it - Purpose: Missing files are unreadable
        self.files.get(location).map(|t| t.clone().into_bytes()).ok_or_else(|| error_model_unreadable(location))
    }
    // List the files under the root - Purpose: Record the listing
    fn storage_adapter_list_files(&self, root: &str) -> Outcome<Vec<ListedFile>> {
        // Record it - Purpose: Checked
        self.calls.borrow_mut().push(format!("list {root}"));
        // Strip the root - Purpose: Relative names
        Ok(self.files.keys().filter_map(|k| k.strip_prefix(&format!("{root}/"))).map(|r| ListedFile { relative_path: r.into(), is_link: false }).collect())
    }
    // Refuse writes - Purpose: A scan never writes by itself
    fn storage_adapter_write_bytes(&self, _location: &str, _bytes: &[u8]) -> Outcome<()> { panic!("the audit must not write") }
}

// Define a fake reader - Purpose: Returns a fixed answer
struct FakeReader(Outcome<PipelineModel>);

// Implement the reader - Purpose: Ignore the text
impl DefinitionReader for FakeReader {
    // Return the fixed answer - Purpose: No parsing
    fn audit_read_definition(&self, _location: &str, _text: &str) -> Outcome<PipelineModel> { self.0.clone() }
}

// Define a model of one step running one script - Purpose: Shared setup
fn model() -> PipelineModel {
    // Build the step - Purpose: A python command
    let mut step = StepRecord::pipeline_model_step("one");
    // Set the command - Purpose: Names the script
    step.command_words = vec!["python".into(), "a.py".into()];
    // Return the model - Purpose: One step
    PipelineModel { framework_name: "data_version_control".into(), steps: vec![step] }
}

// Define the fake files - Purpose: A definition, a script and a waiver
fn storage() -> FakeStorage {
    // One waiver expiring on a fixed day - Purpose: Clock test
    let waiver = r#"{"waivers":[{"waiver_identifier":"w","rule_name":"clock_read","step_name":"one","location_pattern":"*","owner":"o","reason":"r","expires_at":"2027-01-10"}]}"#;
    // Fill the map - Purpose: Fixed content
    FakeStorage { files: [("p.yaml", ""), ("src/a.py", "import time\ntime.time()\n"), ("w.json", waiver)].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), calls: RefCell::default() }
}

// Define the request - Purpose: Point at the fake files
fn request() -> ScanRequest { ScanRequest { pipeline: "p.yaml".into(), source: "src".into(), ..Default::default() } }

// Mark as a test - Purpose: Run by cargo
#[test]
// The audit reads, lists, then reads sources - Purpose: Conversation between parts
fn the_audit_asks_the_store_in_order() {
    // Keep the store - Purpose: Inspect calls
    let store = storage();
    // Run with fakes - Purpose: One hazard expected
    let report = audit_run_scan(&request(), &store, &FixedClock(0), &FakeReader(Ok(model()))).unwrap();
    // Check the calls - Purpose: Exactly these
    assert_eq!(*store.calls.borrow(), ["read p.yaml", "list src", "read src/a.py"]);
    // The script is undeclared and reads the clock - Purpose: Both found
    assert_eq!((report.hazards.len(), audit_exit_code(&report, false)), (2, 1));
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Failures from the parts keep their codes - Purpose: Exit two and three
fn errors_from_parts_keep_their_codes() {
    // A reader schema error - Purpose: Code two
    let error = audit_run_scan(&request(), &storage(), &FixedClock(0), &FakeReader(Err(error_model_configuration("bad")))).unwrap_err();
    // Check it - Purpose: Two
    assert_eq!(error_model_exit_code(&error.kind), 2);
    // A store without the definition - Purpose: Code three
    let empty = FakeStorage { files: BTreeMap::new(), calls: RefCell::default() };
    // Check it - Purpose: Three
    assert_eq!(error_model_exit_code(&audit_run_scan(&request(), &empty, &FixedClock(0), &FakeReader(Ok(model()))).unwrap_err().kind), 3);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// The fake clock decides whether a waiver holds - Purpose: Valid one day, expired the next
fn the_clock_decides_waiver_expiry() {
    // Ask for the waiver - Purpose: Through settings
    let mut with_waiver = request();
    // Point at it - Purpose: Fake file
    with_waiver.configuration.waiver_file_location = Some("w.json".into());
    // Run on a given day - Purpose: Count expired
    let expired = |date: &str| { let day = clock_parse_date(date).unwrap(); let clock: &dyn Clock = &FixedClock(day); audit_run_scan(&with_waiver, &storage(), clock, &FakeReader(Ok(model()))).unwrap().expired_waivers.len() };
    // Valid on the last day, expired after - Purpose: Boundary
    assert_eq!((expired("2027-01-10"), expired("2027-01-11")), (0, 1));
    // Dates convert as expected - Purpose: Known values
    assert_eq!((clock_parse_date("1970-01-01"), clock_parse_date("2000-03-01"), clock_parse_date("2023-02-29")), (Some(0), Some(11017), None));
}

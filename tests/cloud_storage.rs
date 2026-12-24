// Build these tests only with cloud storage - Purpose: The default build has no cloud code
#![cfg(feature = "cloud_storage")]
// Import the command entry - Purpose: Run whole commands
use cache_key_auditor::command_line::command_line_execute;
// Import the clock - Purpose: Fixed date
use cache_key_auditor::clock::FixedClock;
// Import the errors - Purpose: Fake failures
use cache_key_auditor::error_model::{error_model_unreadable, Outcome};
// Import the location form - Purpose: The factory receives it
use cache_key_auditor::location::{location_parse, ParsedLocation};
// Import the adapter - Purpose: Under test
use cache_key_auditor::platform_adapter::{CloudStorage, CloudStoreFactory};
// Import the storage trait - Purpose: Read and write
use cache_key_auditor::storage_adapter::StorageAdapter;
// Import the memory store - Purpose: A stand in for every platform
use object_store::{memory::InMemory, ObjectStore};
// Import the shared pointer - Purpose: One store for all calls
use std::sync::Arc;

// Define a factory returning one memory store - Purpose: No network
struct MemoryFactory(Arc<InMemory>);

// Implement it - Purpose: Same store for every bucket
impl CloudStoreFactory for MemoryFactory {
    // Hand out the store - Purpose: Ignore the location
    fn platform_adapter_open_store(&self, _location: &ParsedLocation) -> Outcome<Arc<dyn ObjectStore>> { Ok(self.0.clone()) }
}

// Define a factory that always fails - Purpose: Setup failures
struct FailingFactory;

// Implement it - Purpose: Report unreadable
impl CloudStoreFactory for FailingFactory {
    // Fail - Purpose: Exit code three
    fn platform_adapter_open_store(&self, _location: &ParsedLocation) -> Outcome<Arc<dyn ObjectStore>> { Err(error_model_unreadable("no store")) }
}

// Define a function that runs a scan on the given locations - Purpose: Shared by the platforms
fn scan(storage: &CloudStorage, root: &str, out: Option<&str>) -> (i32, String) {
    // Build the arguments - Purpose: Definition and source under the root
    let mut words = vec!["cache_key_auditor".to_string(), "scan".into(), "--pipeline".into(), format!("{root}/dvc.yaml"), "--source".into(), format!("{root}/src")];
    // Add the output location - Purpose: Write to the store
    if let Some(at) = out { words.extend(["--out".to_string(), at.to_string()]); }
    // Run it - Purpose: Capture
    let result = command_line_execute(words.into_iter().map(Into::into).collect(), storage, &FixedClock(20_000));
    // Return code and output - Purpose: For assertions
    (result.exit_code, result.standard_output)
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Each address form reads, lists and writes, with one report - Purpose: Equal platforms
fn three_address_forms_give_the_same_report() {
    // Collect the reports - Purpose: Compare them
    let mut reports = Vec::new();
    // Visit each form - Purpose: Google, Amazon, Azure
    for root in ["gs://bucket/project", "s3://bucket/project", "abfss://box@account.dfs.core.windows.net/project"] {
        // Make the adapter - Purpose: Memory backed
        let storage = CloudStorage::platform_adapter_new(Box::new(MemoryFactory(Arc::new(InMemory::new())))).unwrap();
        // Store the files - Purpose: Through the adapter
        for (name, text) in [("dvc.yaml", "stages:\n  one:\n    cmd: python src/a.py\n    deps: [src/a.py]\n"), ("src/a.py", "import time\ntime.time()\n")] { storage.storage_adapter_write_bytes(&format!("{root}/{name}"), text.as_bytes()).unwrap(); }
        // Scan to standard output - Purpose: One finding
        let (code, report) = scan(&storage, root, None);
        // Expect the clock read only - Purpose: The script is declared
        assert!(code == 1 && report.contains("clock_read") && !report.contains("undeclared_local_import"), "{report}");
        // Scan to a stored report - Purpose: Write path
        assert_eq!(scan(&storage, root, Some(&format!("{root}/report.json"))).0, 1);
        // Read it back - Purpose: Same bytes
        assert_eq!(storage.storage_adapter_read_bytes(&format!("{root}/report.json"), 1 << 20).unwrap(), report.as_bytes());
        // A small limit is honored - Purpose: Bounded reads
        assert_eq!(storage.storage_adapter_read_bytes(&format!("{root}/report.json"), 4).unwrap().len(), 5);
        // Missing things are unreadable - Purpose: Exit three
        assert!(storage.storage_adapter_read_bytes(&format!("{root}/gone"), 9).is_err() && storage.storage_adapter_list_files(&format!("{root}/gone")).is_err());
        // Keep the report with its address removed - Purpose: Only the address differs
        reports.push(report.replace(root, "ROOT"));
    }
    // All three agree - Purpose: Vendor neutral core
    assert!(reports.windows(2).all(|pair| pair[0] == pair[1]));
}

// Mark as a test - Purpose: Run by cargo
#[test]
// A store that cannot be opened is exit code three and bad addresses are refused - Purpose: Clear failures
fn setup_failures_are_unreadable_input() {
    // Make the adapter - Purpose: Failing factory
    let storage = CloudStorage::platform_adapter_new(Box::new(FailingFactory)).unwrap();
    // Scan - Purpose: Code three
    assert_eq!(scan(&storage, "gs://b/p", None).0, 3);
    // Unknown and half written forms - Purpose: Not parsed
    assert!(location_parse("ftp://x/y").is_none() && location_parse("abfss://account/p").is_none() && location_parse("s3:///p").is_none());
}

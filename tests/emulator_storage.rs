// Build these tests only with cloud storage - Purpose: The default build has no cloud code
#![cfg(feature = "cloud_storage")]
// Import the error type - Purpose: Factory result
use cache_key_auditor::error_model::Outcome;
// Import the location form - Purpose: The factory receives it
use cache_key_auditor::location::ParsedLocation;
// Import the adapter - Purpose: Used to fill the emulators
use cache_key_auditor::platform_adapter::{CloudStorage, CloudStoreFactory};
// Import the storage trait - Purpose: Read and write
use cache_key_auditor::storage_adapter::StorageAdapter;
// Import the store builders - Purpose: Same settings the program reads from variables
use object_store::{aws::AmazonS3Builder, azure::MicrosoftAzureBuilder, ObjectStore};
// Import the process runner - Purpose: Run the program, curl and openssl
use std::process::Command;
// Import the shared pointer - Purpose: Store handle
use std::sync::Arc;

// Define the published test key of the Azure emulator - Purpose: A public dummy value, not a secret
const AZURE_EMULATOR_KEY: &str = "Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/K1SZFPTOtr/KBHBeksoGMGw==";

// Define a factory using given variables - Purpose: No process environment is changed
struct SettingsFactory(Vec<(&'static str, String)>);

// Define a macro that applies the settings to a builder - Purpose: One rule for three builder types
macro_rules! configured {
    // Take a builder and settings - Purpose: Unknown keys are skipped as the library does
    ($builder:expr, $settings:expr) => {{ let mut builder = $builder; for (name, value) in $settings { if let Ok(key) = name.to_ascii_lowercase().parse() { builder = builder.with_config(key, value.clone()); } } builder }};
}

// Implement the factory - Purpose: Open a real platform store pointed at an emulator
impl CloudStoreFactory for SettingsFactory {
    // Open the store - Purpose: By scheme
    fn platform_adapter_open_store(&self, location: &ParsedLocation) -> Outcome<Arc<dyn ObjectStore>> {
        // Choose by platform - Purpose: Three builders
        Ok(match location.platform {
            // Google - Purpose: gs
            cache_key_auditor::location::LocationPlatform::GoogleCloud => Arc::new(cache_key_auditor::platform_adapter::platform_adapter_google_builder(&self.0[0].1).with_bucket_name(&location.container).build().unwrap()),
            // Amazon - Purpose: s3
            cache_key_auditor::location::LocationPlatform::AmazonWebServices => Arc::new(configured!(AmazonS3Builder::new(), &self.0).with_bucket_name(&location.container).build().unwrap()),
            // Azure - Purpose: abfss
            _ => Arc::new(configured!(MicrosoftAzureBuilder::new(), &self.0).with_account(&location.account).with_container_name(&location.container).build().unwrap()),
        })
    }
}

// Define a function that runs a small program and returns its output - Purpose: curl, openssl and date
fn output(program: &str, arguments: &[&str], input: &[u8]) -> Vec<u8> {
    // Import the writer - Purpose: Feed standard input
    use std::io::Write;
    // Start it - Purpose: Pipes for input and output
    let mut child = Command::new(program).args(arguments).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    // Send input and close - Purpose: The program then finishes
    child.stdin.take().unwrap().write_all(input).unwrap();
    // Collect the output - Purpose: Done
    child.wait_with_output().unwrap().stdout
}

// Define a function that sends a request and returns the status - Purpose: Make and remove buckets
fn status(method: &str, url: &str, headers: &[String], body: &str) -> String {
    // Build the arguments - Purpose: Only loopback addresses are used
    let mut arguments = vec!["-s", "-m", "30", "-o", "/dev/null", "-w", "%{http_code}", "-X", method, "--data-binary", body];
    // Add the headers - Purpose: Content type and signature
    for header in headers { arguments.extend(["-H", header.as_str()]); }
    // Add the address - Purpose: Last
    arguments.push(url);
    // Run curl - Purpose: The code as text
    String::from_utf8(output("curl", &arguments, b"")).unwrap()
}

// Define a function that creates or deletes an Azure container - Purpose: The request must be signed
fn azure_container(method: &str, name: &str) -> String {
    // Get the request date - Purpose: Part of the signature
    let date = String::from_utf8(output("date", &["-u", "+%a, %d %b %Y %H:%M:%S GMT"], b"")).unwrap().trim().to_string();
    // Build the text to sign - Purpose: The documented shared key form
    let text = format!("{method}\n\n\n\n\n\n\n\n\n\n\n\nx-ms-date:{date}\nx-ms-version:2021-08-06\n/devstoreaccount1/devstoreaccount1/{name}\nrestype:container");
    // Decode the key - Purpose: openssl wants hexadecimal
    let key: String = { use base64::Engine; base64::engine::general_purpose::STANDARD.decode(AZURE_EMULATOR_KEY).unwrap().iter().map(|b| format!("{b:02x}")).collect() };
    // Sign - Purpose: Keyed hash of the text
    let signature = { use base64::Engine; base64::engine::general_purpose::STANDARD.encode(output("openssl", &["dgst", "-sha256", "-mac", "HMAC", "-macopt", &format!("hexkey:{key}"), "-binary"], text.as_bytes())) };
    // Send the request - Purpose: Create or delete
    status(method, &format!("http://127.0.0.1:10000/devstoreaccount1/{name}?restype=container"), &[format!("x-ms-date: {date}"), "x-ms-version: 2021-08-06".into(), format!("Authorization: SharedKey devstoreaccount1:{signature}"), "Content-Length: 0".into(), "Content-Type:".into()], "")
}

// Name the upload function type - Purpose: Keep the signature short
type Seeder<'a> = &'a dyn Fn(&str, &[u8]);

// Define a function that fills an emulator, scans it and checks the report - Purpose: One check for every platform
fn check_platform(label: &str, port: u16, root: &str, settings: Vec<(&'static str, String)>, seed: Option<Seeder<'_>>) {
    // Fail plainly when the emulator is absent - Purpose: Never a silent pass
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(), "{label}: no emulator on port {port}");
    // Open the adapter - Purpose: Fill the store
    let storage = CloudStorage::platform_adapter_new(Box::new(SettingsFactory(settings.clone()))).unwrap();
    // Use the demonstration case - Purpose: Same files as the local record
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/cases/demonstration");
    // Upload each file - Purpose: Write path of the adapter
    for name in ["dvc.yaml", "src/filter_today.py", "src/train.py", "src/helper.py", "src/evaluate.py", "src/report.sh"] {
        // Read the local file - Purpose: The bytes to upload
        let bytes = std::fs::read(case.join(name)).unwrap();
        // Upload through the given way or the adapter - Purpose: The Google look alikes cannot complete the client's uploads
        match seed { Some(upload) => upload(name, &bytes), None => storage.storage_adapter_write_bytes(&format!("{root}/{name}"), &bytes).unwrap() }
    }
    // Run the real program with the standard variables - Purpose: Read, list and write paths
    let run = |arguments: &[&str]| Command::new(env!("CARGO_BIN_EXE_cache_key_auditor")).args(arguments).envs(settings.iter().map(|(k, v)| (*k, v.as_str()))).output().unwrap();
    // Store the report on the platform when the emulator takes uploads - Purpose: Test the write path where it can be
    let mut arguments = vec!["scan".to_string(), "--pipeline".into(), format!("{root}/dvc.yaml"), "--source".into(), format!("{root}/src")];
    // Add the out option - Purpose: Only with uploads
    if seed.is_none() { arguments.extend(["--out".to_string(), format!("{root}/report.json")]); }
    // Run it - Purpose: Read, list and write paths
    let result = run(&arguments.iter().map(String::as_str).collect::<Vec<_>>());
    // Expect the finding code - Purpose: Same as local
    assert_eq!(result.status.code(), Some(1), "{label}: {}", String::from_utf8_lossy(&result.stderr));
    // Take the report from the store or the output - Purpose: Compare
    let report = if seed.is_none() { String::from_utf8(storage.storage_adapter_read_bytes(&format!("{root}/report.json"), 1 << 20).unwrap()).unwrap() } else { String::from_utf8(result.stdout).unwrap() };
    // The record was made with local paths - Purpose: Only the addresses differ
    let expected = std::fs::read_to_string(case.join("expected_report.json")).unwrap().replace("\"src/", &format!("\"{root}/src/")).replace("\"location\": \"dvc.yaml\"", &format!("\"location\": \"{root}/dvc.yaml\""));
    // Compare the parsed reports - Purpose: Sorting of addresses is unchanged
    assert_eq!(serde_json::from_str::<serde_json::Value>(&report).unwrap()["hazards"], serde_json::from_str::<serde_json::Value>(&expected).unwrap()["hazards"], "{label}");
    // A missing object is unreadable - Purpose: Exit three
    assert_eq!(run(&["scan", "--pipeline", &format!("{root}/gone.yaml"), "--source", &format!("{root}/src")]).status.code(), Some(3), "{label}");
    // Remove the objects - Purpose: Leave the shared emulator clean
    let parsed = cache_key_auditor::location::location_parse(root).unwrap();
    // Open the raw store - Purpose: Delete needs it
    let store = SettingsFactory(settings).platform_adapter_open_store(&parsed).unwrap();
    // Delete each object - Purpose: Then the bucket can go
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // Run the deletions - Purpose: One by one
    for name in ["dvc.yaml", "src/filter_today.py", "src/train.py", "src/helper.py", "src/evaluate.py", "src/report.sh", "report.json"] { let path = object_store::path::Path::from(format!("{}/{name}", parsed.path)); let _ = runtime.block_on(object_store::ObjectStoreExt::delete(&store, &path)); }
}

// Define a function that says whether emulator tests were asked for - Purpose: Plain cargo test stays offline
fn wanted() -> bool {
    // Read the switch - Purpose: Only 1 turns them on
    let on = std::env::var("EMULATOR_TESTS").is_ok_and(|v| v == "1");
    // Say so when skipped - Purpose: Not a silent claim
    if !on { println!("SKIPPED: set EMULATOR_TESTS=1 to use the local emulators"); }
    // Return it - Purpose: Early exit
    on
}

// Define a name unique to this tool and run - Purpose: Shared emulators
fn unique(label: &str) -> String { format!("cache-key-auditor-{label}-{}", std::process::id()) }

// Define a function that checks a Google style emulator - Purpose: The storage testbench is left out because its answers carry no entity tag and no change date, which the client requires
fn google(label: &str, port: u16) {
    // Name the bucket - Purpose: Unique
    let bucket = unique(label);
    // Create it - Purpose: Through the JSON interface
    assert_eq!(status("POST", &format!("http://127.0.0.1:{port}/storage/v1/b?project=test"), &["Content-Type: application/json".into()], &format!("{{\"name\":\"{bucket}\"}}")), "200");
    // Upload through the JSON interface when needed - Purpose: Neither look alike completes the client's upload form
    let upload = |name: &str, bytes: &[u8]| assert_eq!(status("POST", &format!("http://127.0.0.1:{port}/upload/storage/v1/b/{bucket}/o?uploadType=media&name=project/{name}"), &["Content-Type: application/octet-stream".into()], std::str::from_utf8(bytes).unwrap()), "200");
    // Run the check with the usual emulator variable - Purpose: No credential at all
    check_platform(label, port, &format!("gs://{bucket}/project"), vec![("STORAGE_EMULATOR_HOST", format!("127.0.0.1:{port}"))], Some(&upload));
    // Remove the objects the adapter could not - Purpose: This look alike needs its own interface
    for name in ["dvc.yaml", "src%2Ffilter_today.py", "src%2Ftrain.py", "src%2Fhelper.py", "src%2Fevaluate.py", "src%2Freport.sh", "report.json"] { status("DELETE", &format!("http://127.0.0.1:{port}/storage/v1/b/{bucket}/o/project%2F{name}"), &[], ""); }
    // Remove the bucket - Purpose: Clean up
    status("DELETE", &format!("http://127.0.0.1:{port}/storage/v1/b/{bucket}"), &[], "");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// The Google look alike server - Purpose: gs addresses
fn google_fake_server() { if wanted() { google("fake", 4443) } }

// Mark as a test - Purpose: Run by cargo
#[test]
// The Amazon look alike server - Purpose: s3 addresses
fn amazon_emulator() {
    // Skip unless asked - Purpose: Offline by default
    if !wanted() { return; }
    // Name and create the bucket - Purpose: Unique
    let bucket = unique("amazon");
    // Create it - Purpose: Plain request
    assert_eq!(status("PUT", &format!("http://127.0.0.1:5001/{bucket}"), &[], ""), "200");
    // Run the check with dummy credentials - Purpose: Never a real account
    check_platform("amazon", 5001, &format!("s3://{bucket}/project"), vec![("AWS_ACCESS_KEY_ID", "test".into()), ("AWS_SECRET_ACCESS_KEY", "test".into()), ("AWS_REGION", "us-east-1".into()), ("AWS_ENDPOINT", "http://127.0.0.1:5001".into()), ("AWS_ALLOW_HTTP", "true".into())], None);
    // Remove the bucket - Purpose: Clean up
    status("DELETE", &format!("http://127.0.0.1:5001/{bucket}"), &[], "");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// The Azure look alike server - Purpose: abfss addresses
fn azure_emulator() {
    // Skip unless asked - Purpose: Offline by default
    if !wanted() { return; }
    // Name and create the container - Purpose: Unique
    let container = unique("azure");
    // Create it - Purpose: Signed request
    assert_eq!(azure_container("PUT", &container), "201");
    // Run the check against the emulator switch - Purpose: The library knows its dummy key
    check_platform("azure", 10000, &format!("abfss://{container}@devstoreaccount1.dfs.core.windows.net/project"), vec![("AZURE_STORAGE_ACCOUNT_NAME", "devstoreaccount1".into()), ("AZURE_STORAGE_USE_EMULATOR", "true".into())], None);
    // Remove the container - Purpose: Clean up
    azure_container("DELETE", &container);
}

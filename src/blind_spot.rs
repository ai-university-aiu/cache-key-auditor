// Import serialization - Purpose: Records appear in reports
use serde::Serialize;

// Define what static reading can never see - Purpose: Printed with every report
pub const BLIND_SPOT_PERMANENT: [&str; 12] = [
    // Imports chosen while running - Purpose: The name is not in the text
    "modules imported by a computed name",
    // Built code - Purpose: It does not exist yet
    "code generated while the step runs, including eval and exec",
    // Compiled modules - Purpose: Not Python text
    "native extensions and compiled libraries",
    // Other programs - Purpose: They read on their own
    "child processes",
    // Images - Purpose: Their files are not opened
    "the contents of container images",
    // Libraries - Purpose: Their own settings files and caches
    "what installed third party libraries read on their own, and calls that no rule names",
    // Services - Purpose: Answers change outside the code
    "the behavior of external services, including dates and tables named inside query text",
    // Parallel work - Purpose: Order varies
    "the order of parallel work",
    // Hardware - Purpose: Arithmetic differs
    "randomness inside hardware arithmetic",
    // Outside - Purpose: Never read
    "code outside the source folder",
    // Other languages - Purpose: Version one reads Python only
    "step code in any language other than Python",
    // Flow - Purpose: Text order is not run order
    "the order in which code really runs, so a seed is judged by reading order and by calls made by name within one file",
];

// Derive common behavior - Purpose: Sorted and written
#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
// Define one blind spot found in a scan - Purpose: Named and placed
pub struct BlindSpotRecord {
    // Step name - Purpose: Sorted first
    pub step_name: String,
    // Where - Purpose: File
    pub location: String,
    // Line - Purpose: Zero when not known
    pub line_number: usize,
    // Kind - Purpose: What sort of blindness
    pub blind_spot_kind: String,
    // Message - Purpose: Plain words
    pub message: String,
}

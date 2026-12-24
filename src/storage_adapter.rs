// Import the error helpers - Purpose: Every storage failure is exit code three
use crate::error_model::{error_model_unreadable, Outcome};
// Import the reader trait - Purpose: Bounded reading
use std::io::Read;

// Define the largest number of files listed - Purpose: A huge folder must not exhaust memory
pub const MAXIMUM_LISTED_FILES: usize = 20_000;

// Derive common behavior - Purpose: Listings are sorted and compared
#[derive(Debug, Clone, PartialEq, PartialOrd, Eq, Ord)]
// Define one listed file - Purpose: A relative path and whether it is a link
pub struct ListedFile {
    // Path under the listed root - Purpose: Forward slashes on every platform
    pub relative_path: String,
    // Whether it is a symbolic link - Purpose: Links are never followed
    pub is_link: bool,
}

// Define the storage trait - Purpose: The one door to files, replaced by fakes in tests
pub trait StorageAdapter {
    // Read at most limit plus one bytes - Purpose: The caller can tell that a file is too large
    fn storage_adapter_read_bytes(&self, location: &str, limit: usize) -> Outcome<Vec<u8>>;
    // List the files under a root - Purpose: Source files are found by listing, never by guessing
    fn storage_adapter_list_files(&self, root: &str) -> Outcome<Vec<ListedFile>>;
    // Write a whole file - Purpose: The report can go to any platform
    fn storage_adapter_write_bytes(&self, location: &str, bytes: &[u8]) -> Outcome<()>;
}

// Define the local adapter - Purpose: The baseline that needs no account
pub struct LocalStorage;

// Define a function that refuses cloud addresses - Purpose: The default build holds no cloud code
fn storage_adapter_refuse_cloud(location: &str) -> Outcome<()> {
    // Check for a scheme - Purpose: Say what is missing
    if location.contains("://") { Err(error_model_unreadable(format!("{location} is a cloud address and this program was built without cloud_storage"))) } else { Ok(()) }
}

// Implement the trait for local files - Purpose: Plain file system calls
impl StorageAdapter for LocalStorage {
    // Read a local file - Purpose: Bounded so a huge file is never loaded
    fn storage_adapter_read_bytes(&self, location: &str, limit: usize) -> Outcome<Vec<u8>> {
        // Refuse cloud forms - Purpose: Never treat them as paths
        storage_adapter_refuse_cloud(location)?;
        // Build the failure - Purpose: Name the location only
        let fail = || error_model_unreadable(format!("cannot read {location}"));
        // Refuse anything that is not a regular file - Purpose: A device or pipe could never end
        if !std::fs::metadata(location).map_err(|_| fail())?.is_file() { return Err(fail()); }
        // Prepare the buffer - Purpose: Hold the bytes
        let mut bytes = Vec::new();
        // Read up to the limit plus one - Purpose: One extra byte proves the file is too large
        std::fs::File::open(location).map_err(|_| fail())?.take(limit as u64 + 1).read_to_end(&mut bytes).map_err(|_| fail())?;
        // Return the bytes - Purpose: Done
        Ok(bytes)
    }

    // List a local folder - Purpose: Walk without following links
    fn storage_adapter_list_files(&self, root: &str) -> Outcome<Vec<ListedFile>> {
        // Refuse cloud forms - Purpose: Never treat them as paths
        storage_adapter_refuse_cloud(root)?;
        // Start at the root - Purpose: An explicit stack avoids deep recursion
        let mut pending = vec![String::new()];
        // Collect the files - Purpose: The result
        let mut files = Vec::new();
        // Walk while folders remain - Purpose: Visit the whole tree
        while let Some(folder) = pending.pop() {
            // Build the folder path - Purpose: The root itself has an empty relative path
            let full = if folder.is_empty() { root.to_string() } else { format!("{root}/{folder}") };
            // Read the folder - Purpose: A missing root is unreadable input
            for entry in std::fs::read_dir(&full).map_err(|_| error_model_unreadable(format!("cannot list {full}")))? {
                // Unwrap the entry - Purpose: A failure is unreadable input
                let entry = entry.map_err(|_| error_model_unreadable(format!("cannot list {full}")))?;
                // Take the name - Purpose: Unusual names are shown with replacement marks
                let name = entry.file_name().to_string_lossy().into_owned();
                // Build the relative path - Purpose: Forward slashes
                let relative = if folder.is_empty() { name.clone() } else { format!("{folder}/{name}") };
                // Read the type without following links - Purpose: Links must not lead outside
                let kind = entry.file_type().map_err(|_| error_model_unreadable(format!("cannot list {full}")))?;
                // Queue folders except hidden and environment folders - Purpose: They hold no step code
                if kind.is_dir() { if !name.starts_with('.') && name != "node_modules" && name != "__pycache__" { pending.push(relative); } continue; }
                // Record files and links - Purpose: A link is reported, not read
                files.push(ListedFile { relative_path: relative, is_link: !kind.is_file() });
                // Stop at the limit - Purpose: Bounded work
                if files.len() > MAXIMUM_LISTED_FILES { return Err(error_model_unreadable(format!("{root} holds more than {MAXIMUM_LISTED_FILES} files"))); }
            }
        }
        // Sort the files - Purpose: Same order on every platform
        files.sort();
        // Return the listing - Purpose: Done
        Ok(files)
    }

    // Write a local file - Purpose: Save the report
    fn storage_adapter_write_bytes(&self, location: &str, bytes: &[u8]) -> Outcome<()> {
        // Refuse cloud forms - Purpose: Never treat them as paths
        storage_adapter_refuse_cloud(location)?;
        // Write the file - Purpose: A failure names the location
        std::fs::write(location, bytes).map_err(|_| error_model_unreadable(format!("cannot write {location}")))
    }
}

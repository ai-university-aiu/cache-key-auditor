// Import the error helpers - Purpose: Every storage failure is exit code three
use crate::error_model::{error_model_unreadable, AuditError, Outcome};
// Import the location parser - Purpose: Choose the platform
use crate::location::{location_parse, LocationPlatform, ParsedLocation};
// Import the local adapter and trait - Purpose: Local paths keep their behavior
use crate::storage_adapter::{ListedFile, LocalStorage, StorageAdapter, MAXIMUM_LISTED_FILES};
// Import the stream helper - Purpose: Walk listings and downloads piece by piece
use futures::StreamExt;
// Import the store builders - Purpose: The only place the cloud libraries are named
use object_store::{aws::AmazonS3Builder, azure::MicrosoftAzureBuilder, gcp::GoogleCloudStorageBuilder};
// Import the store interface - Purpose: One interface for three platforms
use object_store::{path::Path as ObjectPath, ObjectStore, ObjectStoreExt};
// Import the shared pointer - Purpose: One store type for all platforms
use std::sync::Arc;

// Define the store factory trait - Purpose: Tests replace the platforms with a memory store
pub trait CloudStoreFactory {
    // Open the store for a location - Purpose: One store per bucket or container
    fn platform_adapter_open_store(&self, location: &ParsedLocation) -> Outcome<Arc<dyn ObjectStore>>;
}

// Define a function that prepares the Google builder - Purpose: Honor the usual emulator variable of Google client libraries
pub fn platform_adapter_google_builder(emulator_host: &str) -> GoogleCloudStorageBuilder {
    // Without an emulator use the standard settings - Purpose: The normal path
    if emulator_host.is_empty() { return GoogleCloudStorageBuilder::from_env(); }
    // Add the scheme when missing - Purpose: A bare host and port is the convention
    let base = if emulator_host.contains("://") { emulator_host.to_string() } else { format!("http://{emulator_host}") };
    // Make a placeholder credential - Purpose: Uploads ask for one; this names no account and no real credential is searched for
    let placeholder = Arc::new(object_store::StaticCredentialProvider::new(object_store::gcp::GcpCredential { bearer: "local-emulator-placeholder".into() }));
    // Point at the emulator - Purpose: Nothing real is contacted
    GoogleCloudStorageBuilder::new().with_base_url(&base).with_skip_signature(true).with_credentials(placeholder)
}

// Define the real factory - Purpose: Uses each platform's standard environment settings
pub struct EnvironmentStoreFactory;

// Implement the real factory - Purpose: One arm per platform
impl CloudStoreFactory for EnvironmentStoreFactory {
    // Open a store - Purpose: Credentials come from the platform's usual variables
    fn platform_adapter_open_store(&self, location: &ParsedLocation) -> Outcome<Arc<dyn ObjectStore>> {
        // Build the safe failure - Purpose: Library error text could name credential files
        let fail = |_: object_store::Error| error_model_unreadable(format!("the store for {} could not be set up; check the platform's standard settings", location.container));
        // Choose by platform - Purpose: Each builder reads its own variables
        Ok(match location.platform {
            // Google Cloud - Purpose: gs addresses
            LocationPlatform::GoogleCloud => Arc::new(platform_adapter_google_builder(std::env::var("STORAGE_EMULATOR_HOST").unwrap_or_default().trim()).with_bucket_name(&location.container).build().map_err(fail)?),
            // Amazon - Purpose: s3 addresses
            LocationPlatform::AmazonWebServices => Arc::new(AmazonS3Builder::from_env().with_bucket_name(&location.container).build().map_err(fail)?),
            // Azure - Purpose: abfss addresses
            LocationPlatform::MicrosoftAzure => Arc::new(MicrosoftAzureBuilder::from_env().with_account(&location.account).with_container_name(&location.container).build().map_err(fail)?),
            // Local paths never reach a factory - Purpose: Refuse rather than guess
            LocationPlatform::Local => return Err(error_model_unreadable("a local path was given to a cloud store factory")),
        })
    }
}

// Define the cloud adapter - Purpose: Serves all four location forms
pub struct CloudStorage {
    // Where stores come from - Purpose: Replaceable in tests
    factory: Box<dyn CloudStoreFactory>,
    // A one thread runtime - Purpose: The store interface is asynchronous
    runtime: tokio::runtime::Runtime,
}

// Define a function that builds the safe cloud failure - Purpose: A plain reason without library text
fn platform_adapter_failure(verb: &str, location: &str, error: &object_store::Error) -> AuditError {
    // Choose the reason - Purpose: Three plain reasons are enough
    let reason = match error { object_store::Error::NotFound { .. } => "not found", object_store::Error::PermissionDenied { .. } | object_store::Error::Unauthenticated { .. } => "access was denied", _ => "the store could not be reached or refused the request" };
    // Return the error - Purpose: Name the location and reason
    error_model_unreadable(format!("cannot {verb} {location}: {reason}"))
}

// Implement the helpers - Purpose: Shared by the three operations
impl CloudStorage {
    // Build the adapter - Purpose: Create the runtime once
    pub fn platform_adapter_new(factory: Box<dyn CloudStoreFactory>) -> Outcome<CloudStorage> {
        // Build the runtime - Purpose: One thread is enough
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_| error_model_unreadable("the runtime for cloud storage could not start"))?;
        // Return the adapter - Purpose: Done
        Ok(CloudStorage { factory, runtime })
    }

    // Open the store and object path for a location - Purpose: None means a local path
    fn platform_adapter_open(&self, location: &str) -> Outcome<Option<(Arc<dyn ObjectStore>, ObjectPath)>> {
        // Parse the location - Purpose: Unknown schemes are refused
        let parsed = location_parse(location).ok_or_else(|| error_model_unreadable(format!("{location} is not a location form the tool knows")))?;
        // Local paths go to the local adapter - Purpose: Same behavior as the default build
        if parsed.platform == LocationPlatform::Local { return Ok(None); }
        // Parse the object path - Purpose: The store refuses odd characters
        let path = ObjectPath::parse(&parsed.path).map_err(|_| error_model_unreadable(format!("{location} has a path the store cannot accept")))?;
        // Return the store and path - Purpose: Ready to use
        Ok(Some((self.factory.platform_adapter_open_store(&parsed)?, path)))
    }
}

// Implement the storage trait - Purpose: The core never knows which platform it uses
impl StorageAdapter for CloudStorage {
    // Read a file or object - Purpose: Stop as soon as the limit is passed
    fn storage_adapter_read_bytes(&self, location: &str, limit: usize) -> Outcome<Vec<u8>> {
        // Hand local paths over - Purpose: Unchanged behavior
        let Some((store, path)) = self.platform_adapter_open(location)? else { return LocalStorage.storage_adapter_read_bytes(location, limit) };
        // Run the download - Purpose: Chunk by chunk so memory stays bounded
        self.runtime.block_on(async {
            // Start the download - Purpose: Get the stream
            let mut stream = store.get(&path).await.map_err(|error| platform_adapter_failure("read", location, &error))?.into_stream();
            // Prepare the buffer - Purpose: Hold the bytes
            let mut bytes: Vec<u8> = Vec::new();
            // Take chunks - Purpose: Until the end or the limit
            while let Some(chunk) = stream.next().await {
                // Append the chunk - Purpose: A broken stream is unreadable input
                bytes.extend_from_slice(&chunk.map_err(|error| platform_adapter_failure("read", location, &error))?);
                // Stop past the limit - Purpose: The caller reports the size
                if bytes.len() > limit { bytes.truncate(limit + 1); break; }
            }
            // Return the bytes - Purpose: Done
            Ok(bytes)
        })
    }

    // List a folder or object prefix - Purpose: Find source files
    fn storage_adapter_list_files(&self, root: &str) -> Outcome<Vec<ListedFile>> {
        // Hand local paths over - Purpose: Unchanged behavior
        let Some((store, path)) = self.platform_adapter_open(root)? else { return LocalStorage.storage_adapter_list_files(root) };
        // Run the listing - Purpose: Item by item so it can stop
        self.runtime.block_on(async {
            // Start the listing - Purpose: An empty path lists the whole container
            let mut stream = store.list(if path.as_ref().is_empty() { None } else { Some(&path) });
            // Collect the files - Purpose: The result
            let mut files = Vec::new();
            // Take items - Purpose: Until the end or the limit
            while let Some(item) = stream.next().await {
                // Unwrap the item - Purpose: A failure is unreadable input
                let meta = item.map_err(|error| platform_adapter_failure("list", root, &error))?;
                // Strip the prefix - Purpose: Paths are relative to the root
                let relative = meta.location.as_ref().strip_prefix(path.as_ref()).unwrap_or(meta.location.as_ref()).trim_start_matches('/').to_string();
                // Keep named files - Purpose: Skip folder markers
                if !relative.is_empty() { files.push(ListedFile { relative_path: relative, is_link: false }); }
                // Stop at the limit - Purpose: Bounded work
                if files.len() > MAXIMUM_LISTED_FILES { return Err(error_model_unreadable(format!("{root} holds too many files"))); }
            }
            // An empty prefix is a missing folder - Purpose: Match the local behavior for a wrong path
            if files.is_empty() { return Err(error_model_unreadable(format!("cannot list {root}: nothing is there"))); }
            // Sort the files - Purpose: Same order everywhere
            files.sort();
            // Return the listing - Purpose: Done
            Ok(files)
        })
    }

    // Write a file or object - Purpose: Save the report
    fn storage_adapter_write_bytes(&self, location: &str, bytes: &[u8]) -> Outcome<()> {
        // Hand local paths over - Purpose: Unchanged behavior
        let Some((store, path)) = self.platform_adapter_open(location)? else { return LocalStorage.storage_adapter_write_bytes(location, bytes) };
        // Upload the bytes - Purpose: One request
        self.runtime.block_on(store.put(&path, bytes.to_vec().into())).map(|_| ()).map_err(|error| platform_adapter_failure("write", location, &error))
    }
}

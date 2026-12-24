// Derive common behavior - Purpose: Tests compare parsed locations
#[derive(Debug, Clone, PartialEq)]
// Define the platforms - Purpose: One local form and three cloud forms
pub enum LocationPlatform {
    // A plain path - Purpose: The baseline that needs no account
    Local,
    // A gs address - Purpose: Google Cloud Storage
    GoogleCloud,
    // An s3 address - Purpose: Amazon Simple Storage Service
    AmazonWebServices,
    // An abfss address - Purpose: Azure Blob Storage
    MicrosoftAzure,
}

// Derive common behavior - Purpose: Tests compare parsed locations
#[derive(Debug, Clone, PartialEq)]
// Define a parsed location - Purpose: The parts an adapter needs
pub struct ParsedLocation {
    // The platform - Purpose: It selects the adapter
    pub platform: LocationPlatform,
    // The bucket or container - Purpose: Empty for local paths
    pub container: String,
    // The Azure account - Purpose: Empty elsewhere
    pub account: String,
    // The path inside the container or on disk - Purpose: The object or file
    pub path: String,
}

// Define a function that parses a location - Purpose: Every location option accepts all four forms
pub fn location_parse(text: &str) -> Option<ParsedLocation> {
    // Define a builder - Purpose: Avoid repeating the field names
    let build = |platform, container: &str, account: &str, path: &str| Some(ParsedLocation { platform, container: container.into(), account: account.into(), path: path.trim_end_matches('/').into() });
    // Look for a scheme - Purpose: Without one it is a local path
    let Some((scheme, rest)) = text.split_once("://") else { return build(LocationPlatform::Local, "", "", if text == "/" { "/." } else { text }) };
    // Split the authority from the path - Purpose: The first slash ends the bucket
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    // Refuse an empty authority - Purpose: A bucket is required
    if authority.is_empty() { return None; }
    // Choose by scheme - Purpose: Unknown schemes are refused
    match scheme {
        // Google form - Purpose: gs://bucket/path
        "gs" => build(LocationPlatform::GoogleCloud, authority, "", path),
        // Amazon form - Purpose: s3://bucket/path
        "s3" => build(LocationPlatform::AmazonWebServices, authority, "", path),
        // Azure form - Purpose: abfss://container@account.dfs.core.windows.net/path
        "abfss" => {
            // Split container from host - Purpose: Both are required
            let (container, host) = authority.split_once('@')?;
            // Take the account from the host - Purpose: It is the first label
            let account = host.split('.').next().unwrap_or("");
            // Build when both exist - Purpose: Refuse half an address
            if container.is_empty() || account.is_empty() { None } else { build(LocationPlatform::MicrosoftAzure, container, account, path) }
        }
        // Anything else - Purpose: Never guess a platform
        _ => None,
    }
}

// Define a function that joins a root location and a relative path - Purpose: Name one file under a source root
pub fn location_join(root: &str, relative: &str) -> String {
    // Join with one slash - Purpose: Works for local and cloud forms
    format!("{}/{}", root.trim_end_matches('/'), relative)
}

// Define a function that normalizes a relative path - Purpose: Compare paths without touching the disk
pub fn location_normalize(path: &str) -> String {
    // Collect the kept parts - Purpose: Resolve dot and dot dot
    let mut parts: Vec<&str> = Vec::new();
    // Visit each part - Purpose: Text only, no file system calls
    for part in path.split('/') {
        // Choose by part - Purpose: Empty and dot parts vanish
        match part {
            // Nothing to keep - Purpose: Same folder
            "" | "." => {}
            // Go up when possible - Purpose: Keep leading dot dot so escapes stay visible
            ".." if parts.last().is_some_and(|last| *last != "..") => { parts.pop(); }
            // Keep the part - Purpose: A real name
            other => parts.push(other),
        }
    }
    // Join the parts - Purpose: Keep the leading slash of an absolute path
    if path.starts_with('/') { format!("/{}", parts.join("/")) } else { parts.join("/") }
}

// Define a function that returns the parent of a location - Purpose: A definition's folder is the project folder
pub fn location_parent(location: &str) -> String {
    // Cut at the last slash - Purpose: A bare file name lives in the current folder
    match location.rsplit_once('/') { Some(("", _)) => "/".into(), Some((parent, _)) => parent.into(), None => ".".into() }
}

// Define a function that gives a root's path inside the project - Purpose: Declared paths are relative to the definition
pub fn location_project_prefix(pipeline_location: &str, source_root: &str) -> String {
    // Find the project folder - Purpose: The parent of the definition file
    let parent = location_normalize(&location_parent(pipeline_location));
    // Normalize the root - Purpose: Compare like with like
    let root = location_normalize(source_root);
    // Strip the project folder - Purpose: A root outside it keeps an empty prefix
    if parent.is_empty() { if root.starts_with('/') || root.starts_with("..") { String::new() } else { root } } else { root.strip_prefix(&format!("{parent}/")).unwrap_or("").to_string() }
}

// Define a function that resolves a path from a folder - Purpose: An empty folder must not create a leading slash
pub fn location_resolve(folder: &str, path: &str) -> String {
    // Join only when there is a folder - Purpose: Keep relative paths relative
    if folder.is_empty() { location_normalize(path) } else { location_normalize(&format!("{folder}/{path}")) }
}

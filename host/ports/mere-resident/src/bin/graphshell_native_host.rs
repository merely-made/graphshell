use mere_resident::door::browser_carrier::{AllowedExtensions, BrowserLauncher};
use mere_resident::door::device_broker::{configured_device_endpoint, relay_browser_native_messages};

const EXTRA_EXTENSIONS_ENV: &str = "GRAPHSHELL_EXTENSION_IDS";

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("graphshell native host: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let launcher = BrowserLauncher::parse(&args)?;
    AllowedExtensions::default()
        .with_additional(&std::env::var(EXTRA_EXTENSIONS_ENV).unwrap_or_default())
        .admit(&launcher)?;
    relay_browser_native_messages(&configured_device_endpoint(), launcher).await?;
    Ok(())
}

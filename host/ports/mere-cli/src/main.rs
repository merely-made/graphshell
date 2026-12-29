#[cfg(feature = "webrtc")]
mod browser;
mod carriers;
mod files;
mod identity;
mod local;
mod serve;
mod validate;

use std::net::SocketAddr;
use std::path::PathBuf;

use anyhow::Result;
use clap::{ArgGroup, Parser, Subcommand};
use graphshell_host::invitation::Contact;

use crate::files::{InviteFile, read_json, read_query, write_new};

#[derive(Parser)]
#[command(
    name = "mere",
    version,
    about = "Query linked data on this machine or an invited peer"
)]
struct Cli {
    #[arg(help = "A file holding a 32-byte hex seed to speak as, in place of the custodian")]
    #[arg(long, global = true, hide = true)]
    identity_seed: Option<PathBuf>,
    #[arg(
        help = "This machine's name for custody; it names the device identity the first time any app asks"
    )]
    #[arg(long, global = true)]
    device_label: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(
        about = "Run a SPARQL query and print its rows as JSON arrays in column order, or a graph as Turtle"
    )]
    #[command(group(ArgGroup::new("source").args(["graph", "invite"]).required(true)))]
    Query {
        #[arg(help = "A local RDF dataset")]
        #[arg(long)]
        graph: Option<PathBuf>,
        /// Reuse a disposable on-disk index in this directory for a local query.
        #[arg(long,requires="graph", conflicts_with_all=["service","send_value"])]
        index: Option<PathBuf>,
        /// Grant this exact SERVICE endpoint one query. Repeat for each server.
        #[arg(long, requires = "graph", value_name = "URL")]
        service: Vec<String>,
        /// Also allow a named local binding to that endpoint. Repeat per variable.
        #[arg(long, requires = "service", value_name = "VARIABLE=URL")]
        send_value: Vec<String>,
        /// Whole-query deadline, including waiting for endpoints.
        #[arg(long, requires = "service", default_value_t = 30)]
        timeout_seconds: u64,
        #[arg(help = "An invitation from a peer who serves the query")]
        #[arg(long)]
        invite: Option<PathBuf>,
        #[arg(help = "A UTF-8 SPARQL query file")]
        #[arg(long)]
        query: PathBuf,
        #[arg(
            help = "Print the answer in a W3C format, which keeps its types: json, xml, csv or tsv for rows, json or xml for an ASK, the others for a graph"
        )]
        #[arg(long, value_enum, conflicts_with = "invite")]
        format: Option<local::Format>,
        #[arg(help = "The loopback I2P SAM bridge (default 127.0.0.1:7656)")]
        #[arg(long, requires = "invite")]
        sam: Option<SocketAddr>,
        #[arg(
            help = "A Reticulum transport node to join through, in place of the owner's address on the invitation's card"
        )]
        #[arg(long, requires = "invite")]
        connect: Option<SocketAddr>,
    },
    #[command(about = "Check a local RDF dataset against SHACL or ShEx and write JSON findings")]
    Validate(validate::Input),
    #[command(about = "Write this persona's contact, for an owner to invite")]
    Contact {
        #[arg(long)]
        out: PathBuf,
    },
    #[command(about = "Invite a contact to one query over a graph, and serve it until stopped")]
    Serve(serve::ServeArgs),
    #[command(about = "Revoke an invitation this persona issued")]
    Revoke {
        #[arg(help = "The invitation file `serve` wrote")]
        #[arg(long)]
        invite: PathBuf,
        #[arg(help = "The directory the serve watches (default: `<invite>.revocations`)")]
        #[arg(long)]
        revocations: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let seed = cli.identity_seed.as_deref();
    let named = cli.device_label.as_deref();
    match cli.command {
        Command::Validate(input) => validate::run(input)?,
        Command::Query {
            graph,
            index,
            service,
            send_value,
            timeout_seconds,
            invite,
            query,
            format,
            sam,
            connect,
        } => {
            let query = read_query(&query)?;
            let out = std::io::stdout().lock();
            match (graph, invite) {
                (Some(path), None) => {
                    if let Some(cache) = index {
                        let disk = mere::query::disk::DiskIndex::open(
                            &path,
                            &cache,
                            local::syntax(&path)?,
                            None,
                            &Default::default(),
                        )?;
                        local::write(disk.query(&query, Default::default())?, format, out)?;
                    } else {
                        let dataset = local::dataset(&path)?;
                        if service.is_empty() {
                            local::query(&dataset, &query, format, out)?;
                        } else {
                            let granted = graphshell_host::service_query::Permissions::from_flags(
                                service, send_value,
                            )
                            .map_err(anyhow::Error::msg)?;
                            let data = mere::dataset::IndexedRead::asserted(
                                dataset,
                                mere::dataset::View::Live,
                            );
                            let result = granted
                                .execute(
                                    data,
                                    &query,
                                    std::time::Duration::from_secs(timeout_seconds),
                                )
                                .map_err(anyhow::Error::msg)?;
                            for call in result.calls() {
                                if let Some(reason) = &call.failed {
                                    eprintln!("SERVICE {}: {reason}", call.endpoint);
                                }
                            }
                            local::write(result.answer()?, format, out)?;
                        }
                    }
                },
                (None, Some(path)) => {
                    let invite: InviteFile = read_json(&path)?;
                    let reach = carriers::Reach { sam, connect };
                    let identity = identity::identity(seed, named)?;
                    let rows = carriers::ask(&identity, &invite, query, reach).await?;
                    local::print_rows(&rows, out)?
                },
                _ => unreachable!("clap requires exactly one source"),
            }
        },
        Command::Contact { out } => {
            let contact =
                Contact::create(identity::identity(seed, named)?.as_ref(), &identity::TERMS)
                    .map_err(anyhow::Error::msg)?;
            write_new(&out, &contact)?;
        },
        Command::Serve(args) => {
            let identity = identity::identity(seed, named)?;
            tokio::select! {
                result = serve::serve(args, identity) => result?,
                signal = tokio::signal::ctrl_c() => signal?,
            }
        },
        Command::Revoke {
            invite,
            revocations,
        } => {
            let file: InviteFile = read_json(&invite)?;
            let revocation = file
                .invitation
                .revoke(
                    identity::identity(seed, named)?.as_ref(),
                    carriers::now_ms(),
                )
                .map_err(anyhow::Error::msg)?;
            let dir = revocations.unwrap_or_else(|| files::revocations_beside(&invite));
            std::fs::create_dir_all(&dir)?;
            let id = file.invitation.grant.certificate.id().0;
            let name = format!(
                "{}.json",
                id.iter().map(|b| format!("{b:02x}")).collect::<String>()
            );
            write_new(&dir.join(name), &revocation)?;
            eprintln!(
                "Revoked. A serve watching {} stops this reader.",
                dir.display()
            );
        },
    }
    Ok(())
}

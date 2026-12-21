//! Dump recent mail as classifier inputs, for tuning the email decision model.
//!
//! Opens a mailbox read-only (EXAMINE + BODY.PEEK, so no flags change) and
//! writes `[{uid, sender, subject, body_preview}]` built with the streamer's
//! own preview code. Uses the same `CHOTU_*` OAuth variables as the streamer.
//!
//! `cargo run -p streamer --bin sample_emails -- <count> <out.json> [mailbox]`

use anyhow::{Context, Result};
use futures::StreamExt;

struct Xoauth2(String);

impl async_imap::Authenticator for Xoauth2 {
    type Response = String;
    fn process(&mut self, _challenge: &[u8]) -> Self::Response {
        self.0.clone()
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let mut args = std::env::args().skip(1);
    let count: u32 = args.next().context("count")?.parse()?;
    let out = args.next().context("output path")?;
    let mailbox = args.next().unwrap_or_else(|| "[Gmail]/All Mail".into());

    let var = |name: &str| std::env::var(name).with_context(|| format!("{name} not set"));
    let user = var("CHOTU_EMAIL_USER")?;
    let token = chotu_common::refresh_oauth2_token(
        &var("CHOTU_OAUTH_CLIENT_ID")?,
        &var("CHOTU_OAUTH_CLIENT_SECRET")?,
        &var("CHOTU_OAUTH_REFRESH_TOKEN")?,
    )
    .await
    .map_err(|e| anyhow::anyhow!("token refresh: {e:?}"))?;

    let tcp = tokio::net::TcpStream::connect(("imap.gmail.com", 993)).await?;
    let tls = tokio_native_tls::TlsConnector::from(native_tls::TlsConnector::new()?)
        .connect("imap.gmail.com", tcp)
        .await?;
    let mut client = async_imap::Client::new(tls);
    client.read_response().await?;
    let auth = Xoauth2(chotu_common::format_xoauth2_string(
        &user,
        &token.access_token,
    ));
    let mut session = client
        .authenticate("XOAUTH2", auth)
        .await
        .map_err(|(e, _)| e)?;

    let mbox = session.examine(&mailbox).await?;
    let last = mbox.exists;
    let first = last.saturating_sub(count - 1).max(1);
    let mut rows = Vec::new();
    {
        let mut fetches = session
            .fetch(
                format!("{first}:{last}"),
                "(UID BODY.PEEK[HEADER] BODY.PEEK[TEXT])",
            )
            .await?;
        while let Some(msg) = fetches.next().await {
            let msg = msg?;
            let header = msg.header().unwrap_or_default();
            let text = msg.text().unwrap_or_default();
            let parsed = mailparse::parse_headers(header).map(|(h, _)| h).ok();
            let get = |name: &str| {
                parsed
                    .as_ref()
                    .and_then(|h| h.iter().find(|x| x.get_key().eq_ignore_ascii_case(name)))
                    .map(|x| x.get_value())
                    .unwrap_or_default()
            };
            rows.push(serde_json::json!({
                "uid": msg.uid,
                "sender": get("From"),
                "subject": get("Subject"),
                "body_preview": streamer::parse_body_preview(header, text),
            }));
        }
    }
    session.logout().await.ok();
    std::fs::write(&out, serde_json::to_string_pretty(&rows)?)?;
    println!("wrote {} messages to {out}", rows.len());
    Ok(())
}

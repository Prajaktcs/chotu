use anyhow::{bail, ensure, Context, Result};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

pub struct Client {
    http: reqwest::Client,
    base: String,
    client_id: String,
    secret: String,
}

#[derive(Deserialize)]
struct Link {
    hosted_link_url: String,
    link_token: String,
}

#[derive(Deserialize)]
struct Exchange {
    access_token: String,
}

impl Client {
    pub fn new(environment: &str, client_id: String, secret: String) -> Result<Self> {
        let base = match environment {
            "production" => "https://production.plaid.com",
            "sandbox" => "https://sandbox.plaid.com",
            _ => bail!("Unknown Plaid environment"),
        };
        Ok(Self {
            http: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .timeout(Duration::from_secs(45))
                .build()?,
            base: base.into(),
            client_id,
            secret,
        })
    }

    // Never propagate response bodies, request data or deserialization errors to logs.
    pub async fn post<T: DeserializeOwned>(&self, path: &str, mut body: Value) -> Result<T> {
        body["client_id"] = json!(self.client_id);
        body["secret"] = json!(self.secret);
        let response = self
            .http
            .post(format!("{}{path}", self.base))
            .json(&body)
            .send()
            .await
            .map_err(|_| anyhow::anyhow!("Plaid request failed at {path}"))?;
        if !response.status().is_success() {
            let error = response.json::<Value>().await.unwrap_or_default();
            match error["error_code"].as_str() {
                Some("ITEM_LOGIN_REQUIRED") => bail!("Plaid needs reauthentication. Run repair"),
                Some("TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION") => bail!(
                    "Transactions changed during download. Run sync again from the saved cursor"
                ),
                _ => bail!("Plaid rejected {path}. Check the Plaid dashboard"),
            }
        }
        response
            .json()
            .await
            .map_err(|_| anyhow::anyhow!("Unexpected response from {path}"))
    }

    pub async fn link(
        &self,
        id: &str,
        existing: Option<&str>,
        investments: bool,
    ) -> Result<Option<String>> {
        self.link_with(id, existing, investments, open_link, Duration::from_secs(5))
            .await
    }

    async fn link_with(
        &self,
        id: &str,
        existing: Option<&str>,
        investments: bool,
        open: fn(&str) -> Result<()>,
        interval: Duration,
    ) -> Result<Option<String>> {
        let mut body = json!({"client_name":"Chotu","user":{"client_user_id":id},
            "country_codes":["CA"],"language":"en","hosted_link":{}});
        if let Some(token) = existing {
            body["access_token"] = json!(token);
            if investments {
                body["additional_consented_products"] = json!(["investments"]);
                body["update"] = json!({"account_selection_enabled":true});
            }
        } else {
            body["products"] = json!(["transactions"]);
            if investments {
                body["optional_products"] = json!(["investments"]);
            }
            body["transactions"] = json!({"days_requested":730});
        }
        let link: Link = self.post("/link/token/create", body).await?;
        open(&link.hosted_link_url)?;
        println!("Complete Plaid Link in your browser. Cancel if the permissions or sign-in method are unexpected.");
        if existing.is_some() {
            return Ok(None);
        }
        // Hosted Link supports /link/token/get instead of a public webhook.
        for _ in 0..120 {
            tokio::time::sleep(interval).await;
            let status: Value = self
                .post("/link/token/get", json!({"link_token":link.link_token}))
                .await?;
            let Some(sessions) = status["link_sessions"].as_array() else {
                continue;
            };
            for session in sessions {
                if let Some(public) = session["results"]["item_add_results"][0]["public_token"]
                    .as_str()
                    .or_else(|| session["on_success"]["public_token"].as_str())
                {
                    let result: Exchange = self
                        .post(
                            "/item/public_token/exchange",
                            json!({"public_token":public}),
                        )
                        .await?;
                    return Ok(Some(result.access_token));
                }
            }
        }
        bail!("Link timed out. Check Plaid before creating another Item")
    }
}

// Feed the URL via stdin so its token never appears in process arguments.
fn open_link(url: &str) -> Result<()> {
    let parsed = reqwest::Url::parse(url).ok().context("Invalid Link URL")?;
    ensure!(
        parsed.scheme() == "https"
            && parsed
                .host_str()
                .is_some_and(|h| h.ends_with(".plaid.com") || h == "plaid.com"),
        "Unexpected Link host"
    );
    let mut child = Command::new("/usr/bin/osascript")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    child
        .stdin
        .take()
        .context("Missing browser input")?
        .write_all(format!("open location {}", json!(parsed.as_str())).as_bytes())?;
    ensure!(child.wait()?.success(), "Unable to open Plaid Link");
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sync::Connection;
    use axum::{http::StatusCode, routing::post, Json, Router};

    pub(crate) async fn mock(app: Router) -> Client {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut client = Client::new("sandbox", "test".into(), "private".into()).unwrap();
        client.base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        client
    }

    #[tokio::test]
    async fn hosted_link_only_requests_transactions_and_repair_reuses_item() -> Result<()> {
        let app = Router::new()
            .route("/link/token/create",post(|Json(body):Json<Value>|async move {
                assert_eq!(body["country_codes"],json!(["CA"]));
                assert_eq!(body["hosted_link"],json!({}));
                let requested=body["user"]["client_user_id"]=="opted-in";
                if requested && body["access_token"].is_null() {
                    assert_eq!(body["optional_products"],json!(["investments"]));
                } else if requested {
                    assert_eq!(body["additional_consented_products"],json!(["investments"]));
                    assert_eq!(body["update"]["account_selection_enabled"],true);
                } else {
                    assert!(body["optional_products"].is_null() && body["additional_consented_products"].is_null());
                }
                if body["access_token"].is_null() {
                    assert_eq!(body["products"],json!(["transactions"]));
                    assert_eq!(body["transactions"]["days_requested"],730);
                } else {
                    assert!(body["products"].is_null());
                    assert!(body["transactions"].is_null());
                    assert_eq!(body["access_token"],"existing");
                }
                Json(json!({"link_token":"link","hosted_link_url":"https://secure.plaid.com/example"}))
            }))
            .route("/link/token/get",post(|Json(body):Json<Value>|async move {
                assert_eq!(body["link_token"],"link");
                Json(json!({"link_sessions":[{"results":{"item_add_results":[{"public_token":"public"}]}}]}))
            }))
            .route("/item/public_token/exchange",post(|Json(body):Json<Value>|async move {
                assert_eq!(body["public_token"],"public");
                Json(json!({"access_token":"access"}))
            }));
        let api = mock(app).await;
        let open = |url: &str| {
            assert_eq!(url, "https://secure.plaid.com/example");
            Ok(())
        };
        assert_eq!(
            api.link_with("id", None, false, open, Duration::ZERO)
                .await?
                .as_deref(),
            Some("access")
        );
        assert!(api
            .link_with("id", Some("existing"), false, open, Duration::ZERO)
            .await?
            .is_none());
        assert!(api
            .link_with("opted-in", None, true, open, Duration::ZERO)
            .await?
            .is_some());
        assert!(api
            .link_with("opted-in", Some("existing"), true, open, Duration::ZERO)
            .await?
            .is_none());
        Ok(())
    }

    fn row(id: &str, amount: f64) -> Value {
        json!({"transaction_id":id,"account_id":"account","date":"2026-12-01","name":"Example",
            "pending":false,"amount":amount,"iso_currency_code":"CAD"})
    }

    async fn fixture(Json(req): Json<Value>) -> Json<Value> {
        assert_eq!(req["access_token"], "private");
        let mut page = json!({"added":[],"modified":[],"removed":[],"has_more":false});
        match req["cursor"].as_str() {
            None => {
                let mut pending = row("pending", 2.);
                pending["pending"] = json!(true);
                let mut old = row("old", 4.);
                old["date"] = json!("2026-11-30");
                page["added"] = json!([row("a", 10.), pending, old]);
                page["has_more"] = json!(true);
                page["next_cursor"] = json!("page2");
            }
            Some("page2") => {
                page["added"] = json!([row("b", -2.)]);
                page["next_cursor"] = json!("complete");
            }
            Some("complete") => {
                page["modified"] = json!([row("a", 15.)]);
                page["removed"] = json!([{"transaction_id":"b"}]);
                page["next_cursor"] = json!("corrected");
            }
            _ => {
                let mut invalid = row("bad", 4.);
                invalid["iso_currency_code"] = Value::Null;
                page["added"] = json!([row("c", 5.), invalid]);
                page["next_cursor"] = json!("invalid");
            }
        }
        Json(page)
    }

    #[tokio::test]
    async fn paginates_reconciles_and_rolls_back_invalid_batches() -> Result<()> {
        let api = mock(Router::new().route("/transactions/sync", post(fixture))).await;
        let tmp = tempfile::tempdir()?;
        let db = chotu_common::init_db(tmp.path().join("test.db").to_str().unwrap()).await?;
        sqlx::query(
            "INSERT INTO plaid_connections(alias,connection_id,owner,since,environment)
            VALUES('demo','local-id','sam','2026-12-01','sandbox')",
        )
        .execute(&db)
        .await?;
        let load =
            || sqlx::query_as::<_, Connection>("SELECT * FROM plaid_connections").fetch_one(&db);
        let amounts = || {
            sqlx::query_scalar::<_, f64>("SELECT amount FROM financial_ledger ORDER BY amount")
                .fetch_all(&db)
        };
        let tz = chrono_tz::America::Toronto;
        let first = load().await?;
        first.sync(&db, &api, "private", tz).await?;
        assert_eq!(amounts().await?, [-10., 2.]);
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT owner FROM finance_accounts")
                .fetch_one(&db)
                .await?,
            "sam"
        );
        assert!(first.sync(&db, &api, "private", tz).await.is_err());
        let second = load().await?;
        assert_eq!(second.cursor.as_deref(), Some("complete"));
        sqlx::query(
            "INSERT INTO finance_txn_overrides(ledger_id,merchant,updated_by,updated_at)
            SELECT id,'Manual','sam','2026-12-02' FROM financial_ledger WHERE amount=-10",
        )
        .execute(&db)
        .await?;
        second.sync(&db, &api, "private", tz).await?;
        let third = load().await?;
        assert!(third.sync(&db, &api, "private", tz).await.is_err());
        assert_eq!(amounts().await?, [-15.]);
        assert_eq!(load().await?.cursor.as_deref(), Some("corrected"));
        assert_eq!(sqlx::query_scalar::<_,String>("SELECT o.merchant FROM finance_txn_overrides o JOIN financial_ledger l ON o.ledger_id=l.id").fetch_one(&db).await?,"Manual");
        Ok(())
    }

    #[tokio::test]
    async fn errors_do_not_include_provider_data() {
        let api = mock(Router::new().route(
            "/test",
            post(|| async {
                (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error_code":"ITEM_LOGIN_REQUIRED","error_message":"private"})),
                )
            }),
        ))
        .await;
        let err = api
            .post::<Value>("/test", json!({}))
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("repair") && !err.contains("private"));
    }
}

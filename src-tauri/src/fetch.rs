//! HTTP access to NSE: bhavcopy archives, the holiday list and the CSV files
//! the SPAN calculator needs (lot sizes and ELM rates).

use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Client, StatusCode, header};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                          (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const HOME_PAGE: &str = "https://www.nseindia.com/";
const MAX_ATTEMPTS: u32 = 3;

pub enum Fetched {
    Found(Vec<u8>),
    /// NSE has no file at this URL: a weekend, a market holiday, or not published yet.
    Missing,
}

enum Attempt {
    Found(Vec<u8>),
    Missing,
    /// NSE refused the request; visiting the home page first usually fixes it.
    Refused(StatusCode),
}

/// What a successful response must contain.
#[derive(Clone, Copy)]
enum Body {
    Zip,
    Json,
    Csv,
}

pub struct Fetcher {
    client: Client,
}

impl Fetcher {
    pub fn new() -> Result<Self> {
        let mut headers = header::HeaderMap::new();
        headers.insert(header::ACCEPT, header::HeaderValue::from_static("*/*"));
        headers.insert(
            header::ACCEPT_LANGUAGE,
            header::HeaderValue::from_static("en-US,en;q=0.9"),
        );
        headers.insert(header::REFERER, header::HeaderValue::from_static(HOME_PAGE));

        let client = Client::builder()
            .user_agent(USER_AGENT)
            .default_headers(headers)
            .cookie_store(true)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(90))
            .build()
            .context("Could not create the HTTP client")?;
        Ok(Self { client })
    }

    /// Downloads a bhavcopy archive, retrying network failures and server errors.
    pub async fn fetch_zip(&self, url: &str) -> Result<Fetched> {
        self.fetch(url, Body::Zip, HOME_PAGE, None).await
    }

    /// Downloads a CSV file from NSE's archives.
    pub async fn fetch_csv(&self, url: &str) -> Result<Fetched> {
        self.fetch(url, Body::Csv, HOME_PAGE, None).await
    }

    /// Fetches a JSON document from NSE's site, trying each address in turn.
    pub async fn fetch_json(&self, urls: &[&str], referer: &str) -> Result<Vec<u8>> {
        let mut last_error = None;
        for url in urls {
            let home = home_of(url);
            match self.fetch(url, Body::Json, &home, Some(referer)).await {
                Ok(Fetched::Found(bytes)) => return Ok(bytes),
                Ok(Fetched::Missing) => last_error = Some(anyhow!("NSE has no data at {url}")),
                Err(err) => {
                    log::warn!("{url} failed: {err:#}");
                    last_error = Some(err);
                }
            }
        }
        Err(last_error.unwrap_or_else(|| anyhow!("No address to fetch from")))
    }

    async fn fetch(
        &self,
        url: &str,
        body: Body,
        home: &str,
        referer: Option<&str>,
    ) -> Result<Fetched> {
        let mut warmed_up = false;
        let mut attempt = 1;
        loop {
            match self.attempt(url, body, referer).await {
                Ok(Attempt::Found(bytes)) => return Ok(Fetched::Found(bytes)),
                Ok(Attempt::Missing) => return Ok(Fetched::Missing),
                Ok(Attempt::Refused(_)) if !warmed_up => {
                    // NSE sometimes wants the session cookies set by its home page.
                    warmed_up = true;
                    self.warm_up(home).await;
                }
                Ok(Attempt::Refused(status)) => {
                    bail!(
                        "NSE refused the request (HTTP {}). Try again in a few minutes.",
                        status.as_u16()
                    )
                }
                Err(err) if attempt < MAX_ATTEMPTS => {
                    log::warn!("attempt {attempt} for {url} failed: {err:#}");
                    tokio::time::sleep(Duration::from_millis(1000 * u64::from(attempt))).await;
                    attempt += 1;
                }
                Err(err) => return Err(err),
            }
        }
    }

    async fn attempt(&self, url: &str, body: Body, referer: Option<&str>) -> Result<Attempt> {
        let mut request = self.client.get(url);
        if let Body::Json = body {
            request = request.header(header::ACCEPT, "application/json, text/plain, */*");
        }
        if let Some(referer) = referer {
            request = request.header(header::REFERER, referer);
        }
        let response = request.send().await.map_err(describe_network_error)?;
        let status = response.status();
        match status {
            StatusCode::NOT_FOUND => return Ok(Attempt::Missing),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Ok(Attempt::Refused(status));
            }
            s if !s.is_success() => bail!("NSE answered HTTP {}", s.as_u16()),
            _ => {}
        }
        let bytes = response.bytes().await.map_err(describe_network_error)?;
        match body {
            Body::Zip if !bytes.starts_with(b"PK") => {
                bail!("NSE returned a web page instead of a zip archive")
            }
            // A web page instead of data is NSE's bot check; cookies from the home page get past it.
            Body::Json if !looks_like_json(&bytes) => Ok(Attempt::Refused(status)),
            Body::Csv if looks_like_html(&bytes) => Ok(Attempt::Refused(status)),
            _ => Ok(Attempt::Found(bytes.to_vec())),
        }
    }

    async fn warm_up(&self, home: &str) {
        let result = self
            .client
            .get(home)
            .header(header::ACCEPT, "text/html,application/xhtml+xml")
            .send()
            .await;
        if let Err(err) = result {
            log::warn!("could not open the NSE home page for cookies: {err}");
        }
    }
}

fn looks_like_json(bytes: &[u8]) -> bool {
    matches!(
        bytes.iter().find(|b| !b.is_ascii_whitespace()),
        Some(b'{' | b'[')
    )
}

/// A web page (NSE's bot check or an error page) instead of a data file.
fn looks_like_html(bytes: &[u8]) -> bool {
    matches!(
        bytes.iter().find(|b| !b.is_ascii_whitespace()),
        Some(b'<') | None
    )
}

/// The home page of the site serving `url`, for session cookies.
fn home_of(url: &str) -> String {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|host| format!("{}://{host}/", u.scheme())))
        .unwrap_or_else(|| HOME_PAGE.to_string())
}

fn describe_network_error(err: reqwest::Error) -> anyhow::Error {
    if err.is_timeout() {
        anyhow!("NSE did not respond in time")
    } else if err.is_connect() {
        anyhow!("Could not connect to NSE. Check the internet connection.")
    } else {
        anyhow!(err).context("Network error while talking to NSE")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_detection() {
        assert!(looks_like_json(b"  {\"CM\":[]}"));
        assert!(looks_like_json(b"[]"));
        assert!(!looks_like_json(b"<HTML><HEAD>"));
        assert!(!looks_like_json(b""));
    }

    #[test]
    fn html_detection() {
        assert!(looks_like_html(
            b"
<!DOCTYPE html>"
        ));
        assert!(looks_like_html(b""));
        assert!(!looks_like_html(b"UNDERLYING,SYMBOL,DEC-26"));
    }

    #[test]
    fn home_page_of_an_api_address() {
        assert_eq!(
            home_of("https://www.nseindia.in/api/holiday-master?type=trading"),
            "https://www.nseindia.in/"
        );
        assert_eq!(home_of("not a url"), HOME_PAGE);
    }
}

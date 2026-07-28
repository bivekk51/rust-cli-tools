use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;

use regex::Regex;
use reqwest::blocking::Client;

const FALLBACK_TOKEN: &str = "YXNkZmFzZGxmbnNkYWZoYXNkZmhrYWxm";

fn token() -> String {
    let script_re = Regex::new(r"app-[a-z0-9]+\.js").unwrap();
    let token_re = Regex::new(r#"token:"(\w+)""#).unwrap();

    let page = match Client::new().get("https://fast.com/").send() {
        Ok(r) => r.text().unwrap_or_default(),
        Err(_) => return FALLBACK_TOKEN.to_string(),
    };

    let script_name = match script_re.find(&page) {
        Some(m) => m.as_str(),
        None => return FALLBACK_TOKEN.to_string(),
    };

    let script = match Client::new()
        .get(format!("https://fast.com/{}", script_name))
        .send()
    {
        Ok(r) => r.text().unwrap_or_default(),
        Err(_) => return FALLBACK_TOKEN.to_string(),
    };

    match token_re.captures(&script) {
        Some(c) => c
            .get(1)
            .map_or(FALLBACK_TOKEN.to_string(), |m| m.as_str().to_string()),
        None => FALLBACK_TOKEN.to_string(),
    }
}

pub fn targets(count: usize) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let t = token();
    let url = format!(
        "https://api.fast.com/netflix/speedtest/v2?https=true&token={}&urlCount={}",
        t, count
    );

    let resp = Client::new().get(&url).send()?.text()?;
    let body: serde_json::Value = serde_json::from_str(&resp)?;

    let urls = body["targets"]
        .as_array()
        .ok_or("missing targets")?
        .iter()
        .map(|t| t["url"].as_str().unwrap().to_string())
        .collect();

    Ok(urls)
}

pub fn download(url: &str, bytes: Arc<AtomicI64>, cancel: Arc<AtomicBool>) {
    let client = Client::builder().timeout(None).build().unwrap();

    while !cancel.load(Ordering::Relaxed) {
        let mut resp = match client.get(url).send() {
            Ok(r) => r,
            Err(_) => return,
        };

        let mut buf = [0u8; 8192];
        loop {
            match resp.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    bytes.fetch_add(n as i64, Ordering::Relaxed);
                }
                Err(_) => break,
            }
        }
    }
}

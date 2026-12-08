#![cfg(feature = "e2e")]

mod common;

use fantoccini::ClientBuilder;
use fantoccini::Locator;
use hyper_util::client::legacy::connect::HttpConnector;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncBufReadExt;

#[tokio::test]
async fn test_browser_streams_results_without_reloading() {
    let server = common::Server::spawn(&common::resolve("ANAGRAMS_DICT"), &[]).await;
    let driver = ChromeDriver::spawn().await;
    let client = browser(&driver).await;

    client
        .goto(&format!("http://{}/?q=%D1%82%D0%BE%D0%BA", server.addr))
        .await
        .unwrap();
    wait_for(&client, "#matches", "кот").await;
    wait_for(&client, "#matches", "кто").await;
    wait_for(&client, "#matches", "ток").await;

    client.execute("window.__nav = 1", vec![]).await.unwrap();

    let query = client.find(Locator::Id("q")).await.unwrap();
    query.clear().await.unwrap();
    query.send_keys("сок").await.unwrap();
    client
        .find(Locator::Id("submit"))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    wait_for(&client, "#matches", "сок").await;
    assert_eq!(
        client.execute("return window.__nav", vec![]).await.unwrap(),
        serde_json::json!(1),
        "submitting the form reloaded the page"
    );

    client.back().await.unwrap();
    wait_for(&client, "#matches", "кто").await;

    let query = client.find(Locator::Id("q")).await.unwrap();
    query.clear().await.unwrap();
    query.send_keys("кот2").await.unwrap();
    client
        .find(Locator::Id("submit"))
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    wait_for(&client, "#status", "Некорректный запрос").await;
    assert_eq!(
        client.execute("return window.__nav", vec![]).await.unwrap(),
        serde_json::json!(1)
    );

    client.close().await.unwrap();
}

async fn browser(driver: &ChromeDriver) -> fantoccini::Client {
    let mut capabilities = serde_json::Map::new();
    capabilities.insert(
        "goog:chromeOptions".to_owned(),
        serde_json::json!({
            "binary": driver.chrome.display().to_string(),
            "args": [
                "--headless=new",
                "--no-sandbox",
                "--disable-dev-shm-usage",
                "--disable-gpu",
                format!("--user-data-dir={}", driver.profile.display()),
            ],
        }),
    );
    ClientBuilder::new(HttpConnector::new())
        .capabilities(capabilities)
        .connect(&format!("http://127.0.0.1:{}", driver.port))
        .await
        .expect("connect to chromedriver")
}

async fn wait_for(client: &fantoccini::Client, selector: &str, needle: &str) {
    let found = tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            if let Ok(element) = client.find(Locator::Css(selector)).await {
                if let Ok(text) = element.text().await {
                    if text.contains(needle) {
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    if found.is_err() {
        let source = client.source().await.unwrap_or_default();
        panic!("timed out waiting for {needle:?} in {selector}\n{source}");
    }
}

struct ChromeDriver {
    child: tokio::process::Child,
    port: u16,
    chrome: std::path::PathBuf,
    profile: std::path::PathBuf,
}

impl ChromeDriver {
    async fn spawn() -> Self {
        let chrome = common::resolve("CHROME");
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let profile = std::env::temp_dir().join(format!("anagrams-chrome-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&profile);
        let mut child = tokio::process::Command::new(common::resolve("CHROMEDRIVER"))
            .arg(format!("--port={port}"))
            .arg("--silent")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("spawn chromedriver");
        let stderr = child.stderr.take().expect("chromedriver stderr");
        tokio::spawn(async move {
            let mut lines = tokio::io::BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                eprintln!("chromedriver: {line}");
            }
        });
        let status_url = format!("http://127.0.0.1:{port}/status");
        let http = reqwest::Client::builder().build().unwrap();
        tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                if http.get(&status_url).send().await.is_ok() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("chromedriver did not start");
        Self {
            child,
            port,
            chrome,
            profile,
        }
    }
}

impl Drop for ChromeDriver {
    fn drop(&mut self) {
        let _ = self.child.start_kill();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

#![cfg(feature = "e2e")]

mod common;

use anagrams_app::api::{FinishReason, SearchEvent};
use futures::StreamExt;
use std::time::Duration;

#[tokio::test]
async fn test_api_streams_and_cancels() {
    let server = common::Server::spawn(
        &common::resolve("ANAGRAMS_DICT"),
        &[
            "--max-concurrent-searches",
            "1",
            "--search-timeout-ms",
            "60000",
            "--max-matches",
            "100000",
        ],
    )
    .await;
    let client = reqwest::Client::builder().build().unwrap();
    let base = format!("http://{}", server.addr);

    let ping = client.get(format!("{base}/ping")).send().await.unwrap();
    assert_eq!(ping.text().await.unwrap(), "ok\n");

    let response = client
        .get(format!("{base}/api/search?q=%D0%BA%D0%BE%D1%82"))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    let events = parse(&response.text().await.unwrap());
    let matches = flatten(&events);
    assert!(matches.contains(&"кот"), "{matches:?}");
    assert!(matches!(
        events.last(),
        Some(SearchEvent::Finished {
            reason: FinishReason::Exhausted,
            ..
        })
    ));

    // One worker is busy with a broad search. Closing the response must release it.
    let slow = client
        .get(format!(
            "{base}/api/search?q=%D0%B0%D0%B1%D0%B2%D0%B3%D0%B4%D0%B5%D0%B6%D0%B7%D0%B8%D0%BA%D0%BB%D0%BC%D0%BD%D0%BE%D0%BF%D1%80%D1%81%D1%82%D1%83%D1%84%D1%85%D1%86%D1%87%D1%88%D1%89&inc&wmax=4"
        ))
        .send()
        .await
        .unwrap();
    assert!(slow.status().is_success());
    let mut stream = slow.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(30), stream.next())
        .await
        .expect("the broad search produced no output");
    assert!(!first.unwrap().unwrap().is_empty());
    drop(stream);

    let quick = tokio::time::timeout(Duration::from_secs(15), async {
        let response = client
            .get(format!("{base}/api/search?q=%D0%BA%D0%BE%D1%82"))
            .send()
            .await
            .unwrap();
        response.text().await.unwrap()
    })
    .await
    .expect("the cancelled search still holds the only worker");
    assert!(quick.contains("кот"), "{quick}");
}

fn parse(text: &str) -> Vec<SearchEvent> {
    text.lines()
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn flatten(events: &[SearchEvent]) -> Vec<&str> {
    events
        .iter()
        .filter_map(|event| match event {
            SearchEvent::Matches { matches } => Some(matches.as_slice()),
            SearchEvent::Finished { .. } => None,
        })
        .flatten()
        .map(String::as_str)
        .collect()
}

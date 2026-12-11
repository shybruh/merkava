//! Minecraft: Java Edition update articles for the News tab, from the feed Mojang's own launcher
//! uses (launchercontent.mojang.com). Nothing here runs unless the News tab is opened.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::java::JavaState;
use crate::minecraft;

const BASE: &str = "https://launchercontent.mojang.com/v2";
/// minecraft.net's list of Java update articles, for when an article's own page can't be found
pub const ARTICLES_URL: &str =
    "https://www.minecraft.net/en-us/article?filter=%7B%22news%22%3A%7B%22news%22%3A%7B%22Updates%22%3Atrue%7D%2C%22subscription%22%3A%7B%22Minecraft%3A+Java%22%3Atrue%7D%7D%7D";

#[derive(Deserialize)]
struct Feed {
    entries: Vec<FeedEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FeedEntry {
    title: String,
    version: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    image: Option<Image>,
    content_path: String,
    date: String,
    #[serde(default)]
    short_text: String,
}

#[derive(Deserialize)]
struct Image {
    url: String,
}

#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NewsItem {
    pub title: String,
    pub version: String,
    /// "release" or "snapshot" (snapshots include pre-releases and release candidates)
    pub kind: String,
    pub date: String,
    pub summary: String,
    pub image: Option<String>,
    /// Where the full article is (see `news_article`)
    pub content_path: String,
}

/// Only image paths on Mojang's own server
fn image_url(path: &str) -> Option<String> {
    let path = path.strip_prefix("/v2/")?;
    path.chars().all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c)).then(|| format!("{BASE}/{path}"))
}

fn to_items(feed: Feed) -> Vec<NewsItem> {
    feed.entries
        .into_iter()
        .filter(|e| valid_content_path(&e.content_path))
        .map(|e| NewsItem {
            image: e.image.and_then(|i| image_url(&i.url)),
            kind: if e.kind == "release" { "release".into() } else { "snapshot".into() },
            title: e.title,
            version: e.version,
            date: e.date,
            summary: e.short_text.trim().to_string(),
            content_path: e.content_path,
        })
        .collect()
}

/// `javaPatchNotes/<name>.json` and nothing else, so the request can't be pointed anywhere
fn valid_content_path(path: &str) -> bool {
    path.strip_prefix("javaPatchNotes/").and_then(|n| n.strip_suffix(".json")).is_some_and(|n| {
        !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') && !n.contains("..")
    })
}

#[tauri::command]
pub async fn news_java(state: State<'_, JavaState>) -> Result<Vec<NewsItem>, String> {
    let feed: Feed = minecraft::get_json(&state.client, &format!("{BASE}/javaPatchNotes.json"))
        .await
        .map_err(|e| format!("Couldn't load the news: {e}"))?;
    Ok(to_items(feed))
}

#[derive(Deserialize)]
struct Article {
    body: String,
}

/// The article's full text (HTML from Mojang; the page cleans it before showing it)
#[tauri::command]
pub async fn news_article(state: State<'_, JavaState>, content_path: String) -> Result<String, String> {
    if !valid_content_path(&content_path) {
        return Err("Unknown article".into());
    }
    let article: Article = minecraft::get_json(&state.client, &format!("{BASE}/{content_path}"))
        .await
        .map_err(|e| format!("Couldn't load the article: {e}"))?;
    Ok(article.body)
}

/// minecraft.net names its articles after their titles:
/// "Minecraft: Java Edition 26.4" -> minecraft-java-edition-26-4
fn article_slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_string()
}

/// The article on minecraft.net, or the list of Java updates when its page isn't there
#[tauri::command]
pub async fn news_article_link(state: State<'_, JavaState>, title: String) -> Result<String, String> {
    let slug = article_slug(&title);
    if slug.is_empty() {
        return Ok(ARTICLES_URL.into());
    }
    let url = format!("https://www.minecraft.net/en-us/article/{slug}");
    let found = state
        .client
        .head(&url)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success());
    Ok(if found { url } else { ARTICLES_URL.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_match_minecraft_net() {
        assert_eq!(article_slug("Minecraft: Java Edition 26.4"), "minecraft-java-edition-26-4");
        assert_eq!(article_slug("Minecraft 26.4.1 Release Candidate 1"), "minecraft-26-4-1-release-candidate-1");
        assert_eq!(article_slug("  "), "");
    }

    #[test]
    fn only_mojang_paths() {
        assert!(valid_content_path("javaPatchNotes/26-4-release-candidate-1.json"));
        assert!(!valid_content_path("javaPatchNotes/../news.json"));
        assert!(!valid_content_path("https://evil.example/x.json"));
        assert!(!valid_content_path("javaPatchNotes/a/b.json"));
        assert_eq!(image_url("/v2/images/26.4.1rc1540x540.jpg").as_deref(), Some("https://launchercontent.mojang.com/v2/images/26.4.1rc1540x540.jpg"));
        assert_eq!(image_url("https://evil.example/x.png"), None);
    }

    #[test]
    fn reads_the_feed() {
        let feed: Feed = serde_json::from_str(
            r#"{"version":1,"entries":[
              {"title":"Minecraft: Java Edition 26.4","version":"26.4","type":"release","image":{"title":"x","url":"/v2/images/a.jpg"},
               "contentPath":"javaPatchNotes/26-4.json","id":"26-4","date":"2026-12-08T10:00:00.000Z","shortText":" Deep Freeze "},
              {"title":"Snap","version":"26.4-pre-1","type":"snapshot","contentPath":"bad/path.json","id":"x","date":"2026-12-01T00:00:00.000Z"}
            ]}"#,
        )
        .unwrap();
        let items = to_items(feed);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].summary, "Deep Freeze");
        assert_eq!(items[0].kind, "release");
        assert_eq!(items[0].image.as_deref(), Some("https://launchercontent.mojang.com/v2/images/a.jpg"));
    }

    #[tokio::test]
    #[ignore = "network"]
    async fn live_feed() {
        let client = minecraft::http_client();
        let feed: Feed = minecraft::get_json(&client, &format!("{BASE}/javaPatchNotes.json")).await.unwrap();
        let items = to_items(feed);
        assert!(items.len() > 50);
        assert!(items.iter().any(|i| i.kind == "release"));
    }
}

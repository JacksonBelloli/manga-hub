use laravel::http::client::StreamedResponse;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderHealth {
    pub provider: String,
    pub reachable: bool,
    pub version: Option<String>,
    pub build_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteExtension {
    pub provider: String,
    pub pkg_name: String,
    pub name: String,
    pub lang: String,
    pub version: Option<String>,
    pub is_installed: bool,
    pub is_obsolete: bool,
    pub has_update: bool,
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSource {
    pub provider: String,
    pub external_id: String,
    pub name: String,
    pub display_name: String,
    pub lang: String,
    pub supports_latest: bool,
    pub is_configurable: bool,
    pub is_nsfw: bool,
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteMangaStatus {
    Ongoing,
    Completed,
    Hiatus,
    Cancelled,
    Licensed,
    PublishingFinished,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteMangaRef {
    pub provider: String,
    pub remote_id: String,
}

impl RemoteMangaRef {
    pub fn new(provider: impl Into<String>, remote_id: impl Into<String>) -> Self {
        Self {
            provider: provider.into(),
            remote_id: remote_id.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceSearchMode {
    #[default]
    Search,
    Popular,
    Latest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSearchQuery {
    pub source_external_id: String,
    pub mode: SourceSearchMode,
    pub query: Option<String>,
    pub page: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogMangaSummary {
    pub provider: String,
    pub source_external_id: String,
    pub source_name: Option<String>,
    pub remote_id: String,
    pub external_id: String,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub status: RemoteMangaStatus,
    pub cover_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteMangaDetails {
    pub provider: String,
    pub source_external_id: String,
    pub source_name: Option<String>,
    pub remote_id: String,
    pub external_id: String,
    pub title: String,
    pub author: Option<String>,
    pub artist: Option<String>,
    pub description: Option<String>,
    pub genres: Vec<String>,
    pub status: RemoteMangaStatus,
    pub source_url: Option<String>,
    pub cover_key: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteChapter {
    pub remote_id: String,
    pub external_id: String,
    pub name: String,
    pub chapter_number: Option<f64>,
    pub scanlator: Option<String>,
    pub uploaded_at_ms: Option<i64>,
    pub source_order: i64,
    pub page_count: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RemoteChapterPages {
    pub provider: String,
    pub source_external_id: String,
    pub manga_remote_id: String,
    pub chapter: RemoteChapter,
    pub page_paths: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchPage {
    pub items: Vec<CatalogMangaSummary>,
    pub page: u32,
    pub has_next_page: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSearchFailure {
    pub source_external_id: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MultiSourceSearchResult {
    pub items: Vec<CatalogMangaSummary>,
    pub failures: Vec<SourceSearchFailure>,
    pub has_next_page: bool,
}

pub enum CoverStream {
    Streamed {
        content_type: String,
        response: StreamedResponse,
    },
    Bytes {
        content_type: String,
        bytes: Vec<u8>,
    },
}

use serde::{Deserialize, Serialize};

use crate::services::catalog::{
    CatalogMangaSummary, RemoteChapter, RemoteExtension, RemoteMangaDetails, RemoteMangaStatus,
    RemoteSource, SourceSearchMode,
};
use crate::services::suwayomi::PROVIDER_ID;

pub const ABOUT_SERVER_QUERY: &str = r#"
query AboutServer {
    aboutServer {
        version
        buildType
    }
}
"#;

pub const INSTALLED_EXTENSIONS_QUERY: &str = r#"
query InstalledExtensions {
    extensions(condition: { isInstalled: true }) {
        nodes {
            pkgName
            name
            lang
            versionName
            isInstalled
            isObsolete
            hasUpdate
            iconUrl
        }
    }
}
"#;

pub const SOURCES_QUERY: &str = r#"
query Sources {
    sources {
        nodes {
            id
            name
            displayName
            lang
            iconUrl
            supportsLatest
            isConfigurable
            contentWarning
        }
    }
}
"#;

pub const FETCH_SOURCE_MANGA_MUTATION: &str = r#"
mutation FetchSourceManga($input: FetchSourceMangaInput!) {
    fetchSourceManga(input: $input) {
        hasNextPage
        mangas {
            id
            url
            title
            author
            description
            status
            sourceId
            thumbnailUrl
            source {
                displayName
                name
            }
        }
    }
}
"#;

pub const GET_MANGA_QUERY: &str = r#"
query GetManga($id: Int!) {
    manga(id: $id) {
        id
        url
        realUrl
        title
        author
        artist
        description
        genre
        status
        sourceId
        thumbnailUrl
        initialized
        source {
            displayName
            name
        }
    }
}
"#;

pub const FETCH_MANGA_AND_CHAPTERS_MUTATION: &str = r#"
mutation FetchMangaAndChapters($input: FetchMangaAndChaptersInput!) {
    fetchMangaAndChapters(input: $input) {
        manga {
            id
            url
            realUrl
            title
            author
            artist
            description
            genre
            status
            sourceId
            thumbnailUrl
            initialized
            source {
                displayName
                name
            }
        }
        chapters {
            id
            url
            name
            chapterNumber
            scanlator
            uploadDate
            sourceOrder
            pageCount
        }
    }
}
"#;

pub const FETCH_CHAPTER_PAGES_MUTATION: &str = r#"
mutation FetchChapterPages($input: FetchChapterPagesInput!) {
    fetchChapterPages(input: $input) {
        chapter {
            id
            mangaId
            url
            name
            chapterNumber
            scanlator
            uploadDate
            sourceOrder
            pageCount
            manga {
                id
                sourceId
            }
        }
        pages
    }
}
"#;

#[derive(Serialize)]
pub struct GraphQlRequest<'a, V: Serialize> {
    pub query: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<V>,
}

#[derive(Deserialize)]
pub struct GraphQlResponse<T> {
    pub data: Option<T>,
    #[serde(default)]
    pub errors: Vec<GraphQlError>,
}

#[derive(Deserialize)]
pub struct GraphQlError {
    pub message: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AboutServerData {
    pub about_server: WireAboutServer,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireAboutServer {
    pub version: String,
    pub build_type: String,
}

#[derive(Deserialize)]
pub struct NodeList<T> {
    pub nodes: Vec<T>,
}

#[derive(Deserialize)]
pub struct ExtensionsData {
    pub extensions: NodeList<WireExtension>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireExtension {
    pub pkg_name: String,
    pub name: String,
    pub lang: String,
    pub version_name: String,
    pub is_installed: bool,
    pub is_obsolete: bool,
    pub has_update: bool,
    pub icon_url: String,
}

impl From<WireExtension> for RemoteExtension {
    fn from(ext: WireExtension) -> Self {
        Self {
            provider: PROVIDER_ID.to_owned(),
            pkg_name: ext.pkg_name,
            name: ext.name,
            lang: ext.lang,
            version: clean_opt(Some(ext.version_name)),
            is_installed: ext.is_installed,
            is_obsolete: ext.is_obsolete,
            has_update: ext.has_update,
            icon_path: clean_opt(Some(ext.icon_url)),
        }
    }
}

#[derive(Deserialize)]
pub struct SourcesData {
    pub sources: NodeList<WireSource>,
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WireContentWarning {
    Safe,
    Mixed,
    Nsfw,
    #[serde(other)]
    Unknown,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireSource {
    pub id: String,
    pub name: String,
    pub display_name: String,
    pub lang: String,
    pub icon_url: String,
    pub supports_latest: bool,
    pub is_configurable: bool,
    pub content_warning: WireContentWarning,
}

impl From<WireSource> for RemoteSource {
    fn from(source: WireSource) -> Self {
        Self {
            provider: PROVIDER_ID.to_owned(),
            external_id: source.id,
            name: source.name,
            display_name: source.display_name,
            lang: source.lang,
            supports_latest: source.supports_latest,
            is_configurable: source.is_configurable,
            is_nsfw: matches!(source.content_warning, WireContentWarning::Nsfw),
            icon_path: clean_opt(Some(source.icon_url)),
        }
    }
}

#[derive(Serialize)]
pub struct FetchSourceMangaVariables<'a> {
    pub input: FetchSourceMangaInput<'a>,
}

#[derive(Serialize)]
pub struct FetchSourceMangaInput<'a> {
    pub source: &'a str,
    #[serde(rename = "type")]
    pub fetch_type: &'static str,
    pub page: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<&'a str>,
}

impl FetchSourceMangaInput<'_> {
    pub fn fetch_type_for(mode: SourceSearchMode) -> &'static str {
        match mode {
            SourceSearchMode::Search => "SEARCH",
            SourceSearchMode::Popular => "POPULAR",
            SourceSearchMode::Latest => "LATEST",
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchSourceMangaData {
    pub fetch_source_manga: Option<WireFetchSourceMangaPayload>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireFetchSourceMangaPayload {
    pub has_next_page: bool,
    pub mangas: Vec<WireMangaSummary>,
}

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum WireMangaStatus {
    Ongoing,
    Completed,
    OnHiatus,
    Cancelled,
    Licensed,
    PublishingFinished,
    #[serde(other)]
    Unknown,
}

impl From<WireMangaStatus> for RemoteMangaStatus {
    fn from(status: WireMangaStatus) -> Self {
        match status {
            WireMangaStatus::Ongoing => Self::Ongoing,
            WireMangaStatus::Completed => Self::Completed,
            WireMangaStatus::OnHiatus => Self::Hiatus,
            WireMangaStatus::Cancelled => Self::Cancelled,
            WireMangaStatus::Licensed => Self::Licensed,
            WireMangaStatus::PublishingFinished => Self::PublishingFinished,
            WireMangaStatus::Unknown => Self::Unknown,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireMangaSourceRef {
    pub display_name: String,
    pub name: String,
}

impl WireMangaSourceRef {
    fn preferred_name(self) -> Option<String> {
        clean_opt(Some(self.display_name)).or_else(|| clean_opt(Some(self.name)))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireMangaSummary {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub author: Option<String>,
    pub description: Option<String>,
    pub status: WireMangaStatus,
    pub source_id: String,
    pub thumbnail_url: Option<String>,
    pub source: Option<WireMangaSourceRef>,
}

impl From<WireMangaSummary> for CatalogMangaSummary {
    fn from(manga: WireMangaSummary) -> Self {
        let remote_id = manga.id.to_string();
        let cover_key = clean_opt(manga.thumbnail_url).map(|_| remote_id.clone());

        Self {
            provider: PROVIDER_ID.to_owned(),
            source_external_id: manga.source_id,
            source_name: manga.source.and_then(WireMangaSourceRef::preferred_name),
            remote_id,
            external_id: manga.url,
            title: manga.title,
            author: clean_opt(manga.author),
            description: clean_opt(manga.description),
            status: manga.status.into(),
            cover_key,
        }
    }
}

#[derive(Serialize)]
pub struct GetMangaVariables {
    pub id: i64,
}

#[derive(Deserialize)]
pub struct GetMangaData {
    pub manga: WireMangaDetails,
}

#[derive(Serialize)]
pub struct FetchMangaAndChaptersVariables {
    pub input: FetchMangaAndChaptersInput,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchMangaAndChaptersInput {
    pub id: i64,
    pub fetch_manga: bool,
    pub fetch_chapters: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchMangaAndChaptersData {
    pub fetch_manga_and_chapters: Option<WireFetchMangaAndChaptersPayload>,
}

#[derive(Deserialize)]
pub struct WireFetchMangaAndChaptersPayload {
    pub manga: WireMangaDetails,
    pub chapters: Vec<WireChapter>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireMangaDetails {
    pub id: i64,
    pub url: String,
    pub real_url: Option<String>,
    pub title: String,
    pub author: Option<String>,
    pub artist: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub genre: Vec<String>,
    pub status: WireMangaStatus,
    pub source_id: String,
    pub thumbnail_url: Option<String>,
    pub initialized: bool,
    pub source: Option<WireMangaSourceRef>,
}

impl From<WireMangaDetails> for RemoteMangaDetails {
    fn from(manga: WireMangaDetails) -> Self {
        let remote_id = manga.id.to_string();
        let cover_key = clean_opt(manga.thumbnail_url).map(|_| remote_id.clone());
        let genres = manga
            .genre
            .into_iter()
            .map(|genre| genre.trim().to_owned())
            .filter(|genre| !genre.is_empty())
            .collect();

        Self {
            provider: PROVIDER_ID.to_owned(),
            source_external_id: manga.source_id,
            source_name: manga.source.and_then(WireMangaSourceRef::preferred_name),
            remote_id,
            external_id: manga.url,
            title: manga.title,
            author: clean_opt(manga.author),
            artist: clean_opt(manga.artist),
            description: clean_opt(manga.description),
            genres,
            status: manga.status.into(),
            source_url: sanitize_http_url(manga.real_url),
            cover_key,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireChapter {
    pub id: i64,
    pub url: String,
    pub name: String,
    pub chapter_number: f64,
    pub scanlator: Option<String>,
    pub upload_date: String,
    pub source_order: i64,
    pub page_count: i32,
}

#[derive(Serialize)]
pub struct FetchChapterPagesVariables {
    pub input: FetchChapterPagesInput,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchChapterPagesInput {
    pub chapter_id: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchChapterPagesData {
    pub fetch_chapter_pages: Option<WireFetchChapterPagesPayload>,
}

#[derive(Deserialize)]
pub struct WireFetchChapterPagesPayload {
    pub chapter: WireChapterWithManga,
    pub pages: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireChapterWithManga {
    pub id: i64,
    pub manga_id: i64,
    pub url: String,
    pub name: String,
    pub chapter_number: f64,
    pub scanlator: Option<String>,
    pub upload_date: String,
    pub source_order: i64,
    pub page_count: i32,
    pub manga: WireChapterMangaRef,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WireChapterMangaRef {
    pub id: i64,
    pub source_id: String,
}

impl From<WireChapterWithManga> for RemoteChapter {
    fn from(chapter: WireChapterWithManga) -> Self {
        Self {
            remote_id: chapter.id.to_string(),
            external_id: chapter.url,
            name: chapter.name,
            chapter_number: (chapter.chapter_number >= 0.0).then_some(chapter.chapter_number),
            scanlator: clean_opt(chapter.scanlator),
            uploaded_at_ms: chapter
                .upload_date
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|&timestamp| timestamp > 0),
            source_order: chapter.source_order,
            page_count: (chapter.page_count > 0).then_some(chapter.page_count),
        }
    }
}

impl From<WireChapter> for RemoteChapter {
    fn from(chapter: WireChapter) -> Self {
        Self {
            remote_id: chapter.id.to_string(),
            external_id: chapter.url,
            name: chapter.name,
            chapter_number: (chapter.chapter_number >= 0.0).then_some(chapter.chapter_number),
            scanlator: clean_opt(chapter.scanlator),
            uploaded_at_ms: chapter
                .upload_date
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|&timestamp| timestamp > 0),
            source_order: chapter.source_order,
            page_count: (chapter.page_count > 0).then_some(chapter.page_count),
        }
    }
}

fn clean_opt(value: Option<String>) -> Option<String> {
    value
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn sanitize_http_url(value: Option<String>) -> Option<String> {
    let url = clean_opt(value)?;
    let lower = url.to_ascii_lowercase();

    (lower.starts_with("https://") || lower.starts_with("http://")).then_some(url)
}

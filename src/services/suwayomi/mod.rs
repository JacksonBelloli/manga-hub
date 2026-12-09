mod graphql;

use async_trait::async_trait;
use laravel::http::client::{self, Client, PendingRequest};
use laravel::stream::{self, StreamExt};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::config::services::SuwayomiConfig;
use crate::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, MultiSourceSearchResult, ProviderHealth,
    RemoteChapter, RemoteChapterPages, RemoteExtension, RemoteMangaDetails, RemoteMangaRef,
    RemoteSource, SearchPage, SourceSearchFailure, SourceSearchMode, SourceSearchQuery,
};
use crate::services::suwayomi::graphql::{
    ABOUT_SERVER_QUERY, AboutServerData, ExtensionsData, FETCH_CHAPTER_PAGES_MUTATION,
    FETCH_MANGA_AND_CHAPTERS_MUTATION, FETCH_SOURCE_MANGA_MUTATION, FetchChapterPagesData,
    FetchChapterPagesInput, FetchChapterPagesVariables, FetchMangaAndChaptersData,
    FetchMangaAndChaptersInput, FetchMangaAndChaptersVariables, FetchSourceMangaData,
    FetchSourceMangaInput, FetchSourceMangaVariables, GET_MANGA_QUERY, GetMangaData,
    GetMangaVariables, GraphQlRequest, GraphQlResponse, INSTALLED_EXTENSIONS_QUERY, SOURCES_QUERY,
    SourcesData,
};

pub const PROVIDER_ID: &str = "suwayomi";

const MAX_CONCURRENT_SOURCE_SEARCHES: usize = 3;
const MAX_ERROR_BODY_PREVIEW: usize = 240;

pub struct SuwayomiProvider {
    base_url: String,
    auth: Option<(String, String)>,
    http: Client,
}

impl SuwayomiProvider {
    pub fn from_config(config: &SuwayomiConfig) -> Self {
        let auth = config
            .basic_auth()
            .map(|(user, password)| (user.to_owned(), password.to_owned()));

        let http = Client::new()
            .timeout(config.timeout)
            .connect_timeout(config.connect_timeout)
            .user_agent(concat!("MangaHub/", env!("CARGO_PKG_VERSION")));

        Self {
            base_url: config.base_url().to_owned(),
            auth,
            http,
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn has_basic_auth(&self) -> bool {
        self.auth.is_some()
    }

    fn apply_auth(&self, request: PendingRequest) -> PendingRequest {
        if let Some((user, password)) = &self.auth {
            request.basic_auth(user, password)
        } else {
            request
        }
    }

    async fn execute_graphql<V, T>(
        &self,
        operation: &'static str,
        query: &str,
        variables: Option<V>,
    ) -> Result<T, CatalogError>
    where
        V: Serialize,
        T: DeserializeOwned,
    {
        let endpoint = format!("{}/api/graphql", self.base_url);
        let request = self
            .apply_auth(self.http.post(&endpoint))
            .accept_json()
            .json(GraphQlRequest { query, variables });

        let response = request.await.map_err(|error| {
            tracing::warn!(
                provider = PROVIDER_ID,
                operation,
                error = %error,
                "Suwayomi GraphQL request failed"
            );
            map_client_error(error)
        })?;

        if !response.successful() {
            let status = response.status().as_u16();
            let message = preview_body(&response.text());

            tracing::warn!(
                provider = PROVIDER_ID,
                operation,
                status,
                "Suwayomi returned non-success HTTP status"
            );

            return Err(CatalogError::UpstreamHttp {
                provider: PROVIDER_ID,
                status,
                message,
            });
        }

        let envelope: GraphQlResponse<T> = response.json().map_err(|error| {
            tracing::warn!(
                provider = PROVIDER_ID,
                operation,
                error = %error,
                "Failed to decode Suwayomi GraphQL payload"
            );
            CatalogError::InvalidResponse {
                provider: PROVIDER_ID,
                message: error.to_string(),
            }
        })?;

        if !envelope.errors.is_empty() {
            let combined = envelope
                .errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
                .join("; ");

            if is_not_found_message(&combined) {
                return Err(CatalogError::NotFound {
                    provider: PROVIDER_ID,
                    resource: operation.to_owned(),
                });
            }

            tracing::warn!(
                provider = PROVIDER_ID,
                operation,
                graphql_error = %combined,
                "Suwayomi GraphQL returned errors"
            );

            return Err(CatalogError::InvalidResponse {
                provider: PROVIDER_ID,
                message: combined,
            });
        }

        envelope.data.ok_or_else(|| CatalogError::InvalidResponse {
            provider: PROVIDER_ID,
            message: format!("GraphQL `{operation}` response did not contain `data`"),
        })
    }

    fn parse_manga_id(reference: &RemoteMangaRef) -> Result<i64, CatalogError> {
        if !reference.provider.is_empty() && reference.provider != PROVIDER_ID {
            return Err(CatalogError::NotFound {
                provider: PROVIDER_ID,
                resource: format!("{}:{}", reference.provider, reference.remote_id),
            });
        }

        Self::parse_positive_id(&reference.remote_id)
    }

    fn parse_positive_id(raw: &str) -> Result<i64, CatalogError> {
        raw.trim()
            .parse::<i64>()
            .ok()
            .filter(|&id| id > 0)
            .ok_or_else(|| CatalogError::NotFound {
                provider: PROVIDER_ID,
                resource: raw.to_owned(),
            })
    }

    fn validate_page_path(path: &str) -> Result<&str, CatalogError> {
        let trimmed = path.trim();
        let has_unsafe_chars = trimmed.contains("..")
            || trimmed.contains('\\')
            || trimmed.contains('@')
            || trimmed.chars().any(|ch| ch.is_control() || ch.is_whitespace());

        if !trimmed.starts_with("/api/") || has_unsafe_chars {
            return Err(CatalogError::InvalidResponse {
                provider: PROVIDER_ID,
                message: "Suwayomi returned an invalid chapter page path".to_owned(),
            });
        }

        Ok(trimmed)
    }
}

#[async_trait]
impl CatalogProvider for SuwayomiProvider {
    fn provider_id(&self) -> &'static str {
        PROVIDER_ID
    }

    async fn health_check(&self) -> Result<ProviderHealth, CatalogError> {
        let data: AboutServerData = self
            .execute_graphql("aboutServer", ABOUT_SERVER_QUERY, None::<()>)
            .await?;

        Ok(ProviderHealth {
            provider: PROVIDER_ID.to_owned(),
            reachable: true,
            version: Some(data.about_server.version),
            build_type: Some(data.about_server.build_type),
        })
    }

    async fn list_extensions(&self) -> Result<Vec<RemoteExtension>, CatalogError> {
        let data: ExtensionsData = self
            .execute_graphql(
                "installedExtensions",
                INSTALLED_EXTENSIONS_QUERY,
                None::<()>,
            )
            .await?;

        Ok(data
            .extensions
            .nodes
            .into_iter()
            .map(RemoteExtension::from)
            .collect())
    }

    async fn list_sources(&self) -> Result<Vec<RemoteSource>, CatalogError> {
        let data: SourcesData = self
            .execute_graphql("sources", SOURCES_QUERY, None::<()>)
            .await?;

        let mut sources: Vec<RemoteSource> = data
            .sources
            .nodes
            .into_iter()
            .map(RemoteSource::from)
            .collect();

        sources.sort_by(|a, b| {
            a.display_name
                .to_lowercase()
                .cmp(&b.display_name.to_lowercase())
                .then_with(|| a.external_id.cmp(&b.external_id))
        });

        Ok(sources)
    }

    async fn search_source(&self, query: &SourceSearchQuery) -> Result<SearchPage, CatalogError> {
        let page = query.page.max(1);
        let search_text = query
            .query
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty());

        let variables = FetchSourceMangaVariables {
            input: FetchSourceMangaInput {
                source: &query.source_external_id,
                fetch_type: FetchSourceMangaInput::fetch_type_for(query.mode),
                page,
                query: search_text,
            },
        };

        let data: FetchSourceMangaData = self
            .execute_graphql(
                "fetchSourceManga",
                FETCH_SOURCE_MANGA_MUTATION,
                Some(variables),
            )
            .await?;

        let payload = data
            .fetch_source_manga
            .ok_or_else(|| CatalogError::InvalidResponse {
                provider: PROVIDER_ID,
                message: "fetchSourceManga returned null payload".to_owned(),
            })?;

        Ok(SearchPage {
            items: payload.mangas.into_iter().map(Into::into).collect(),
            page,
            has_next_page: payload.has_next_page,
        })
    }

    async fn search_sources(
        &self,
        source_external_ids: &[String],
        query: &str,
        page: u32,
    ) -> MultiSourceSearchResult {
        let page = page.max(1);
        let trimmed_query = query.trim().to_owned();

        let results: Vec<(String, Result<SearchPage, CatalogError>)> =
            stream::iter(source_external_ids.iter().cloned())
                .map(|source_external_id| {
                    let request = SourceSearchQuery {
                        source_external_id: source_external_id.clone(),
                        mode: SourceSearchMode::Search,
                        query: (!trimmed_query.is_empty()).then(|| trimmed_query.clone()),
                        page,
                    };

                    async move {
                        let outcome = self.search_source(&request).await;
                        (source_external_id, outcome)
                    }
                })
                .buffered(MAX_CONCURRENT_SOURCE_SEARCHES)
                .collect()
                .await;

        let mut combined = MultiSourceSearchResult::default();

        for (source_external_id, outcome) in results {
            match outcome {
                Ok(search_page) => {
                    combined.has_next_page |= search_page.has_next_page;
                    combined.items.extend(search_page.items);
                }
                Err(error) => {
                    tracing::warn!(
                        provider = PROVIDER_ID,
                        source_external_id = %source_external_id,
                        error = %error,
                        "Partial failure while searching Suwayomi source"
                    );
                    combined.failures.push(SourceSearchFailure {
                        source_external_id,
                        reason: error.to_string(),
                    });
                }
            }
        }

        combined
    }

    async fn get_manga(
        &self,
        reference: &RemoteMangaRef,
    ) -> Result<RemoteMangaDetails, CatalogError> {
        let manga_id = Self::parse_manga_id(reference)?;

        let data: GetMangaData = self
            .execute_graphql(
                "manga",
                GET_MANGA_QUERY,
                Some(GetMangaVariables { id: manga_id }),
            )
            .await?;

        if data.manga.initialized {
            return Ok(data.manga.into());
        }

        let refreshed: FetchMangaAndChaptersData = self
            .execute_graphql(
                "fetchMangaAndChapters",
                FETCH_MANGA_AND_CHAPTERS_MUTATION,
                Some(FetchMangaAndChaptersVariables {
                    input: FetchMangaAndChaptersInput {
                        id: manga_id,
                        fetch_manga: true,
                        fetch_chapters: false,
                    },
                }),
            )
            .await?;

        let payload =
            refreshed
                .fetch_manga_and_chapters
                .ok_or_else(|| CatalogError::InvalidResponse {
                    provider: PROVIDER_ID,
                    message: "fetchMangaAndChapters returned null payload".to_owned(),
                })?;

        Ok(payload.manga.into())
    }

    async fn list_chapters(
        &self,
        reference: &RemoteMangaRef,
    ) -> Result<Vec<RemoteChapter>, CatalogError> {
        let manga_id = Self::parse_manga_id(reference)?;

        let data: FetchMangaAndChaptersData = self
            .execute_graphql(
                "fetchMangaAndChapters",
                FETCH_MANGA_AND_CHAPTERS_MUTATION,
                Some(FetchMangaAndChaptersVariables {
                    input: FetchMangaAndChaptersInput {
                        id: manga_id,
                        fetch_manga: false,
                        fetch_chapters: true,
                    },
                }),
            )
            .await?;

        let payload =
            data.fetch_manga_and_chapters
                .ok_or_else(|| CatalogError::InvalidResponse {
                    provider: PROVIDER_ID,
                    message: "fetchMangaAndChapters returned null payload".to_owned(),
                })?;

        let mut chapters: Vec<RemoteChapter> = payload
            .chapters
            .into_iter()
            .map(RemoteChapter::from)
            .collect();

        chapters.sort_by(|a, b| b.source_order.cmp(&a.source_order));

        Ok(chapters)
    }

    async fn fetch_chapter_pages(
        &self,
        manga_ref: &RemoteMangaRef,
        chapter_remote_id: &str,
    ) -> Result<RemoteChapterPages, CatalogError> {
        let manga_id = Self::parse_manga_id(manga_ref)?;
        let chapter_id = Self::parse_positive_id(chapter_remote_id)?;

        let data: FetchChapterPagesData = self
            .execute_graphql(
                "fetchChapterPages",
                FETCH_CHAPTER_PAGES_MUTATION,
                Some(FetchChapterPagesVariables {
                    input: FetchChapterPagesInput { chapter_id },
                }),
            )
            .await?;

        let payload =
            data.fetch_chapter_pages
                .ok_or_else(|| CatalogError::InvalidResponse {
                    provider: PROVIDER_ID,
                    message: "fetchChapterPages returned null payload".to_owned(),
                })?;

        if payload.chapter.manga_id != manga_id || payload.chapter.manga.id != manga_id {
            return Err(CatalogError::NotFound {
                provider: PROVIDER_ID,
                resource: format!("manga/{manga_id}/chapter/{chapter_id}"),
            });
        }

        let mut page_paths = Vec::with_capacity(payload.pages.len());
        for raw_path in &payload.pages {
            let validated = Self::validate_page_path(raw_path)?;
            page_paths.push(validated.to_owned());
        }

        let source_external_id = payload.chapter.manga.source_id.clone();
        let mut chapter: RemoteChapter = payload.chapter.into();
        if chapter.page_count.is_none() && !page_paths.is_empty() {
            chapter.page_count = i32::try_from(page_paths.len()).ok();
        }

        Ok(RemoteChapterPages {
            provider: PROVIDER_ID.to_owned(),
            source_external_id,
            manga_remote_id: manga_id.to_string(),
            chapter,
            page_paths,
        })
    }

    async fn fetch_page_image(&self, page_path: &str) -> Result<CoverStream, CatalogError> {
        let safe_path = Self::validate_page_path(page_path)?;
        let url = format!("{}{}", self.base_url, safe_path);

        let response = self
            .apply_auth(self.http.get(&url))
            .stream()
            .await
            .map_err(map_client_error)?;

        if response.status() == 404 {
            return Err(CatalogError::NotFound {
                provider: PROVIDER_ID,
                resource: safe_path.to_owned(),
            });
        }

        if !response.successful() {
            return Err(CatalogError::UpstreamHttp {
                provider: PROVIDER_ID,
                status: response.status().as_u16(),
                message: "Failed to fetch chapter page image".to_owned(),
            });
        }

        let content_type = response
            .header("content-type")
            .unwrap_or("image/jpeg")
            .to_owned();

        Ok(CoverStream::Streamed {
            content_type,
            response,
        })
    }

    async fn fetch_cover(&self, reference: &RemoteMangaRef) -> Result<CoverStream, CatalogError> {
        let manga_id = Self::parse_manga_id(reference)?;
        let url = format!("{}/api/v1/manga/{{id}}/thumbnail", self.base_url);

        let response = self
            .apply_auth(self.http.get(&url))
            .url_parameters([("id", manga_id.to_string())])
            .stream()
            .await
            .map_err(map_client_error)?;

        if response.status() == 404 {
            return Err(CatalogError::NotFound {
                provider: PROVIDER_ID,
                resource: format!("cover/{manga_id}"),
            });
        }

        if !response.successful() {
            return Err(CatalogError::UpstreamHttp {
                provider: PROVIDER_ID,
                status: response.status().as_u16(),
                message: format!("Failed to fetch cover for manga `{manga_id}`"),
            });
        }

        let content_type = response
            .header("content-type")
            .unwrap_or("image/jpeg")
            .to_owned();

        Ok(CoverStream::Streamed {
            content_type,
            response,
        })
    }
}

fn map_client_error(error: client::Error) -> CatalogError {
    match error {
        client::Error::Connection(connection) if connection.is_timeout() => CatalogError::Timeout {
            provider: PROVIDER_ID,
        },
        client::Error::Connection(connection) => CatalogError::Unavailable {
            provider: PROVIDER_ID,
            message: connection.to_string(),
        },
        client::Error::Status(response) => CatalogError::UpstreamHttp {
            provider: PROVIDER_ID,
            status: response.status().as_u16(),
            message: preview_body(&response.text()),
        },
        client::Error::Decode(decode) => CatalogError::InvalidResponse {
            provider: PROVIDER_ID,
            message: decode.to_string(),
        },
        client::Error::Invalid(invalid) => CatalogError::Configuration {
            provider: PROVIDER_ID,
            message: invalid.to_string(),
        },
        other => CatalogError::Unavailable {
            provider: PROVIDER_ID,
            message: other.to_string(),
        },
    }
}

fn preview_body(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return "Empty error response body".to_owned();
    }

    trimmed.chars().take(MAX_ERROR_BODY_PREVIEW).collect()
}

fn is_not_found_message(message: &str) -> bool {
    let lower = message.to_lowercase();
    lower.contains("not found")
        || lower.contains("does not exist")
        || lower.contains("no such element")
}

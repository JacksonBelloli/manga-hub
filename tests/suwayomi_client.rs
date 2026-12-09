use app::services::catalog::{
    CatalogError, CatalogProvider, CoverStream, RemoteMangaRef, RemoteMangaStatus,
    SourceSearchMode, SourceSearchQuery,
};
use app::services::suwayomi::PROVIDER_ID;
use laravel::http::Method;
use laravel::http::client::{self, Request};
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;

fn app_with_basic_auth() -> Application {
    app::testing::configure()
        .with_envs([
            ("SUWAYOMI_URL", "http://suwayomi.test:4567"),
            ("SUWAYOMI_AUTH_USER", "reader"),
            ("SUWAYOMI_AUTH_PASSWORD", "s3cr3t"),
        ])
        .create()
}

#[laravel::test]
async fn health_check_returns_server_version_and_build_type(
    _app: Application,
) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "*/api/graphql",
            json!({
                "data": {
                    "aboutServer": {
                        "version": "v2.4.2373",
                        "buildType": "Stable"
                    }
                }
            }),
        )
        .prevent_stray_requests();

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;
    let health = provider.health_check().await?;

    assert_eq!(health.provider, PROVIDER_ID);
    assert!(health.reachable);
    assert_eq!(health.version.as_deref(), Some("v2.4.2373"));
    assert_eq!(health.build_type.as_deref(), Some("Stable"));
    http.assert_sent(|request| {
        request.method() == Method::POST && request.url().ends_with("/api/graphql")
    });

    Ok(())
}

#[laravel::test]
async fn health_check_handles_connection_http_and_invalid_json_failures(
    _app: Application,
) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    {
        let _http = client::fake()
            .with("*/api/graphql", client::failed_connection())
            .prevent_stray_requests();

        let err = provider.health_check().await.unwrap_err();
        assert!(matches!(err, CatalogError::Unavailable { .. }));
    }

    {
        let _http = client::fake()
            .with("*/api/graphql", client::response().status(503).body("Down"))
            .prevent_stray_requests();

        let err = provider.health_check().await.unwrap_err();
        assert!(matches!(err, CatalogError::UpstreamHttp { status: 503, .. }));
    }

    {
        let _http = client::fake()
            .with("*/api/graphql", "<html>not json</html>")
            .prevent_stray_requests();

        let err = provider.health_check().await.unwrap_err();
        assert!(matches!(err, CatalogError::InvalidResponse { .. }));
    }

    Ok(())
}

#[laravel::test]
async fn list_extensions_and_sources_map_suwayomi_payloads(
    _app: Application,
) -> laravel::Result<()> {
    let http = client::fake()
        .with("*/api/graphql", |request: &Request| {
            let data = request.data();
            let query = data["query"].as_str().unwrap_or_default();

            if query.contains("InstalledExtensions") {
                client::response().json(json!({
                    "data": {
                        "extensions": {
                            "nodes": [
                                {
                                    "pkgName": "eu.kanade.tachiyomi.extension.all.mangadex",
                                    "name": "MangaDex",
                                    "lang": "all",
                                    "versionName": "1.4.2",
                                    "isInstalled": true,
                                    "isObsolete": false,
                                    "hasUpdate": true,
                                    "iconUrl": "/api/v1/extension/icon/mangadex"
                                }
                            ]
                        }
                    }
                }))
            } else {
                client::response().json(json!({
                    "data": {
                        "sources": {
                            "nodes": [
                                {
                                    "id": "200",
                                    "name": "Zeta Scans",
                                    "displayName": "Zeta Scans (EN)",
                                    "lang": "en",
                                    "iconUrl": "/icon/zeta",
                                    "supportsLatest": true,
                                    "isConfigurable": false,
                                    "contentWarning": "NSFW"
                                },
                                {
                                    "id": "100",
                                    "name": "Alpha Manga",
                                    "displayName": "Alpha Manga (PT-BR)",
                                    "lang": "pt-BR",
                                    "iconUrl": "/icon/alpha",
                                    "supportsLatest": false,
                                    "isConfigurable": true,
                                    "contentWarning": "SAFE"
                                }
                            ]
                        }
                    }
                }))
            }
        })
        .prevent_stray_requests();

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    let extensions = provider.list_extensions().await?;
    assert_eq!(extensions.len(), 1);
    assert_eq!(extensions[0].name, "MangaDex");
    assert_eq!(extensions[0].version.as_deref(), Some("1.4.2"));
    assert!(extensions[0].has_update);

    let sources = provider.list_sources().await?;
    assert_eq!(sources.len(), 2);
    assert_eq!(sources[0].external_id, "100");
    assert!(!sources[0].is_nsfw);
    assert_eq!(sources[1].external_id, "200");
    assert!(sources[1].is_nsfw);

    http.assert_sent_count(2);

    Ok(())
}

#[laravel::test]
async fn search_source_sends_paginated_query_and_maps_results(
    _app: Application,
) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "*/api/graphql",
            json!({
                "data": {
                    "fetchSourceManga": {
                        "hasNextPage": true,
                        "mangas": [
                            {
                                "id": 42,
                                "url": "/manga/vagabond",
                                "title": "Vagabond",
                                "author": "Takehiko Inoue",
                                "description": "   ",
                                "status": "ON_HIATUS",
                                "sourceId": "2499283573021220255",
                                "thumbnailUrl": "/api/v1/manga/42/thumbnail",
                                "source": {
                                    "displayName": "MangaDex (EN)",
                                    "name": "MangaDex"
                                }
                            }
                        ]
                    }
                }
            }),
        )
        .prevent_stray_requests();

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;
    let page = provider
        .search_source(&SourceSearchQuery {
            source_external_id: "2499283573021220255".to_owned(),
            mode: SourceSearchMode::Search,
            query: Some("  vagabond ".to_owned()),
            page: 2,
        })
        .await?;

    assert_eq!(page.page, 2);
    assert!(page.has_next_page);
    assert_eq!(page.items.len(), 1);

    let manga = &page.items[0];
    assert_eq!(manga.remote_id, "42");
    assert_eq!(manga.external_id, "/manga/vagabond");
    assert_eq!(manga.source_name.as_deref(), Some("MangaDex (EN)"));
    assert_eq!(manga.author.as_deref(), Some("Takehiko Inoue"));
    assert_eq!(manga.description, None);
    assert_eq!(manga.status, RemoteMangaStatus::Hiatus);
    assert_eq!(manga.cover_key.as_deref(), Some("42"));

    http.assert_sent(|request| {
        let vars = &request.data()["variables"]["input"];
        vars["source"] == "2499283573021220255"
            && vars["type"] == "SEARCH"
            && vars["page"] == 2
            && vars["query"] == "vagabond"
    });

    Ok(())
}

#[laravel::test]
async fn search_sources_tolerates_partial_failures(_app: Application) -> laravel::Result<()> {
    let _http = client::fake()
        .with("*/api/graphql", |request: &Request| {
            let data = request.data();
            let source = data["variables"]["input"]["source"]
                .as_str()
                .unwrap_or_default();

            if source == "ok-source" {
                client::response().json(json!({
                    "data": {
                        "fetchSourceManga": {
                            "hasNextPage": false,
                            "mangas": [
                                {
                                    "id": 7,
                                    "url": "/manga/berserk",
                                    "title": "Berserk",
                                    "author": "Kentaro Miura",
                                    "description": "Dark fantasy",
                                    "status": "ONGOING",
                                    "sourceId": "ok-source",
                                    "thumbnailUrl": "/api/v1/manga/7/thumbnail",
                                    "source": { "displayName": "Good Source", "name": "Good" }
                                }
                            ]
                        }
                    }
                }))
            } else {
                client::response().json(json!({
                    "data": null,
                    "errors": [{ "message": "Cloudflare challenge failed" }]
                }))
            }
        })
        .prevent_stray_requests();

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;
    let result = provider
        .search_sources(
            &["ok-source".to_owned(), "broken-source".to_owned()],
            "berserk",
            1,
        )
        .await;

    assert_eq!(result.items.len(), 1);
    assert_eq!(result.items[0].title, "Berserk");
    assert_eq!(result.failures.len(), 1);
    assert_eq!(result.failures[0].source_external_id, "broken-source");
    assert!(result.failures[0].reason.contains("Cloudflare"));

    Ok(())
}

#[laravel::test]
async fn get_manga_hydrates_uninitialized_manga_and_skips_refresh_when_initialized(
    _app: Application,
) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    {
        let http = client::fake()
            .with(
                "*/api/graphql",
                client::sequence()
                    .push(json!({
                        "data": {
                            "manga": {
                                "id": 15,
                                "url": "/manga/monster",
                                "realUrl": null,
                                "title": "Monster",
                                "author": null,
                                "artist": null,
                                "description": null,
                                "genre": [],
                                "status": "UNKNOWN",
                                "sourceId": "100",
                                "thumbnailUrl": "/api/v1/manga/15/thumbnail",
                                "initialized": false,
                                "source": { "displayName": "Alpha", "name": "Alpha" }
                            }
                        }
                    }))
                    .push(json!({
                        "data": {
                            "fetchMangaAndChapters": {
                                "manga": {
                                    "id": 15,
                                    "url": "/manga/monster",
                                    "realUrl": "https://source.example/monster",
                                    "title": "Monster",
                                    "author": "Naoki Urasawa",
                                    "artist": "Naoki Urasawa",
                                    "description": "Psychological thriller",
                                    "genre": ["Drama", "Mystery", " "],
                                    "status": "COMPLETED",
                                    "sourceId": "100",
                                    "thumbnailUrl": "/api/v1/manga/15/thumbnail",
                                    "initialized": true,
                                    "source": { "displayName": "Alpha", "name": "Alpha" }
                                },
                                "chapters": []
                            }
                        }
                    })),
            )
            .prevent_stray_requests();

        let details = provider
            .get_manga(&RemoteMangaRef::new(PROVIDER_ID, "15"))
            .await?;

        assert_eq!(details.author.as_deref(), Some("Naoki Urasawa"));
        assert_eq!(details.status, RemoteMangaStatus::Completed);
        assert_eq!(details.genres, vec!["Drama", "Mystery"]);
        assert_eq!(
            details.source_url.as_deref(),
            Some("https://source.example/monster")
        );
        http.assert_sent_count(2);
    }

    {
        let http = client::fake()
            .with(
                "*/api/graphql",
                json!({
                    "data": {
                        "manga": {
                            "id": 16,
                            "url": "/manga/pluto",
                            "realUrl": "javascript:alert(1)",
                            "title": "Pluto",
                            "author": "Naoki Urasawa",
                            "artist": null,
                            "description": "Sci-fi mystery",
                            "genre": ["Sci-Fi"],
                            "status": "COMPLETED",
                            "sourceId": "100",
                            "thumbnailUrl": "/api/v1/manga/16/thumbnail",
                            "initialized": true,
                            "source": null
                        }
                    }
                }),
            )
            .prevent_stray_requests();

        let details = provider
            .get_manga(&RemoteMangaRef::new(PROVIDER_ID, "16"))
            .await?;
        assert_eq!(details.title, "Pluto");
        assert_eq!(details.source_url, None);
        http.assert_sent_count(1);
    }

    Ok(())
}

#[laravel::test]
async fn list_chapters_maps_fields_and_sorts_newest_first(
    _app: Application,
) -> laravel::Result<()> {
    let _http = client::fake()
        .with(
            "*/api/graphql",
            json!({
                "data": {
                    "fetchMangaAndChapters": {
                        "manga": {
                            "id": 15,
                            "url": "/manga/monster",
                            "realUrl": null,
                            "title": "Monster",
                            "author": null,
                            "artist": null,
                            "description": null,
                            "genre": [],
                            "status": "COMPLETED",
                            "sourceId": "100",
                            "thumbnailUrl": null,
                            "initialized": true,
                            "source": null
                        },
                        "chapters": [
                            {
                                "id": 1,
                                "url": "/ch/1",
                                "name": "Chapter 1",
                                "chapterNumber": 1.0,
                                "scanlator": "Group A",
                                "uploadDate": "1700000000000",
                                "sourceOrder": 1,
                                "pageCount": 24
                            },
                            {
                                "id": 2,
                                "url": "/ch/extra",
                                "name": "Extra",
                                "chapterNumber": -1.0,
                                "scanlator": "",
                                "uploadDate": "0",
                                "sourceOrder": 2,
                                "pageCount": -1
                            }
                        ]
                    }
                }
            }),
        )
        .prevent_stray_requests();

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;
    let chapters = provider
        .list_chapters(&RemoteMangaRef::new(PROVIDER_ID, "15"))
        .await?;

    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0].remote_id, "2");
    assert_eq!(chapters[0].chapter_number, None);
    assert_eq!(chapters[0].scanlator, None);
    assert_eq!(chapters[0].uploaded_at_ms, None);
    assert_eq!(chapters[0].page_count, None);

    assert_eq!(chapters[1].remote_id, "1");
    assert_eq!(chapters[1].chapter_number, Some(1.0));
    assert_eq!(chapters[1].scanlator.as_deref(), Some("Group A"));
    assert_eq!(chapters[1].uploaded_at_ms, Some(1_700_000_000_000));
    assert_eq!(chapters[1].page_count, Some(24));

    Ok(())
}

#[laravel::test]
async fn fetch_cover_streams_image_and_rejects_invalid_or_missing_ids(
    _app: Application,
) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    {
        let http = client::fake().prevent_stray_requests();
        let err = provider
            .fetch_cover(&RemoteMangaRef::new(PROVIDER_ID, "../secret"))
            .await
            .err()
            .expect("non-numeric cover id must fail");
        assert!(matches!(err, CatalogError::NotFound { .. }));
        http.assert_nothing_sent();
    }

    {
        let _http = client::fake()
            .with(
                "*/api/v1/manga/42/thumbnail",
                client::response()
                    .header("content-type", "image/webp")
                    .body("fake-webp-bytes"),
            )
            .with("*/api/v1/manga/99/thumbnail", 404)
            .prevent_stray_requests();

        let cover = provider
            .fetch_cover(&RemoteMangaRef::new(PROVIDER_ID, "42"))
            .await?;

        match cover {
            CoverStream::Streamed {
                content_type,
                response,
            } => {
                assert_eq!(content_type, "image/webp");
                let mut chunks = response.chunks();
                let mut collected = Vec::new();
                while let Some(chunk) = chunks.try_next().await? {
                    collected.extend_from_slice(&chunk);
                }
                assert_eq!(collected, b"fake-webp-bytes");
            }
            CoverStream::Bytes { .. } => panic!("expected streamed cover from Suwayomi"),
        }

        let missing = provider
            .fetch_cover(&RemoteMangaRef::new(PROVIDER_ID, "99"))
            .await
            .err()
            .expect("missing cover should return NotFound");
        assert!(matches!(missing, CatalogError::NotFound { .. }));
    }

    Ok(())
}

#[laravel::test(app = app_with_basic_auth)]
async fn basic_auth_header_is_sent_when_configured(_app: Application) -> laravel::Result<()> {
    let http = client::fake()
        .with(
            "http://suwayomi.test:4567/api/graphql",
            json!({
                "data": {
                    "aboutServer": {
                        "version": "v2.4.2373",
                        "buildType": "Stable"
                    }
                }
            }),
        )
        .prevent_stray_requests();

    let provider = laravel::resolve::<dyn CatalogProvider>().await?;
    provider.health_check().await?;

    http.assert_sent(|request| {
        request
            .header("authorization")
            .is_some_and(|value| value.starts_with("Basic "))
    });

    Ok(())
}

#[laravel::test]
async fn fetch_chapter_pages_validates_manga_ownership_and_relative_paths(
    _app: Application,
) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    {
        let _http = client::fake()
            .with(
                "*/api/graphql",
                json!({
                    "data": {
                        "fetchChapterPages": {
                            "chapter": {
                                "id": 302,
                                "mangaId": 42,
                                "url": "/ch/302",
                                "name": "Chapter 302",
                                "chapterNumber": 302.0,
                                "scanlator": "Scan A",
                                "uploadDate": "1700000000000",
                                "sourceOrder": 2,
                                "pageCount": 2,
                                "manga": {
                                    "id": 42,
                                    "sourceId": "2499283573021220255"
                                }
                            },
                            "pages": [
                                "/api/v1/manga/42/chapter/2/page/0",
                                "/api/v1/manga/42/chapter/2/page/1"
                            ]
                        }
                    }
                }),
            )
            .prevent_stray_requests();

        let result = provider
            .fetch_chapter_pages(&RemoteMangaRef::new(PROVIDER_ID, "42"), "302")
            .await?;

        assert_eq!(result.source_external_id, "2499283573021220255");
        assert_eq!(result.manga_remote_id, "42");
        assert_eq!(result.chapter.remote_id, "302");
        assert_eq!(result.page_paths.len(), 2);

        // Mismatched manga_id in URL must be rejected as NotFound
        let mismatch = provider
            .fetch_chapter_pages(&RemoteMangaRef::new(PROVIDER_ID, "99"), "302")
            .await
            .unwrap_err();
        assert!(matches!(mismatch, CatalogError::NotFound { .. }));
    }

    {
        let _http = client::fake()
            .with(
                "*/api/graphql",
                json!({
                    "data": {
                        "fetchChapterPages": {
                            "chapter": {
                                "id": 302,
                                "mangaId": 42,
                                "url": "/ch/302",
                                "name": "Chapter 302",
                                "chapterNumber": 302.0,
                                "scanlator": null,
                                "uploadDate": "0",
                                "sourceOrder": 2,
                                "pageCount": 1,
                                "manga": { "id": 42, "sourceId": "100" }
                            },
                            "pages": ["https://evil.example/ssrf.jpg"]
                        }
                    }
                }),
            )
            .prevent_stray_requests();

        let err = provider
            .fetch_chapter_pages(&RemoteMangaRef::new(PROVIDER_ID, "42"), "302")
            .await
            .unwrap_err();
        assert!(matches!(err, CatalogError::InvalidResponse { .. }));
    }

    Ok(())
}

#[laravel::test]
async fn fetch_page_image_streams_validated_path_and_blocks_ssrf(
    _app: Application,
) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    {
        let http = client::fake().prevent_stray_requests();

        let err = provider
            .fetch_page_image("http://169.254.169.254/latest/meta-data")
            .await
            .err()
            .expect("external URL must be blocked");
        assert!(matches!(err, CatalogError::InvalidResponse { .. }));

        let traversal = provider
            .fetch_page_image("/api/v1/../admin")
            .await
            .err()
            .expect("path traversal must be blocked");
        assert!(matches!(traversal, CatalogError::InvalidResponse { .. }));

        http.assert_nothing_sent();
    }

    {
        let _http = client::fake()
            .with(
                "*/api/v1/manga/42/chapter/2/page/0",
                client::response()
                    .header("content-type", "image/jpeg")
                    .body("jpeg-page-bytes"),
            )
            .prevent_stray_requests();

        let image = provider
            .fetch_page_image("/api/v1/manga/42/chapter/2/page/0")
            .await?;

        match image {
            CoverStream::Streamed {
                content_type,
                response,
            } => {
                assert_eq!(content_type, "image/jpeg");
                let mut chunks = response.chunks();
                let mut collected = Vec::new();
                while let Some(chunk) = chunks.try_next().await? {
                    collected.extend_from_slice(&chunk);
                }
                assert_eq!(collected, b"jpeg-page-bytes");
            }
            CoverStream::Bytes { .. } => panic!("expected streamed page image"),
        }
    }

    Ok(())
}

#[laravel::test]
#[ignore = "requires a running Suwayomi Server instance"]
async fn live_suwayomi_smoke_check(_app: Application) -> laravel::Result<()> {
    let provider = laravel::resolve::<dyn CatalogProvider>().await?;

    let health = provider.health_check().await?;
    assert!(health.reachable);
    assert!(health.version.is_some());

    let _extensions = provider.list_extensions().await?;
    let sources = provider.list_sources().await?;
    assert!(!sources.is_empty());

    Ok(())
}

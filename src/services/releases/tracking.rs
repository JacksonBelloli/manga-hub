use std::cmp::Ordering;

use laravel::model::update;

use crate::models::{Chapter, LibraryEntry, User, UserChapterDownload};
use crate::services::releases::queries::compare_chapters_reading_order;

#[derive(Debug, Clone, Copy)]
pub enum BaselineAction {
    AllCurrent,
    FromBeginning,
    Chapter(u64),
    LastAcquired,
}

pub struct TrackingService;

impl TrackingService {
    pub async fn set_enabled(
        mut entry: LibraryEntry,
        enabled: bool,
    ) -> laravel::Result<LibraryEntry> {
        update!(entry {
            tracking_enabled: enabled,
        })
        .await?;

        Ok(entry)
    }

    pub async fn configure_baseline(
        user: &User,
        mut entry: LibraryEntry,
        action: BaselineAction,
    ) -> laravel::Result<LibraryEntry> {
        let now = laravel::now();

        match action {
            BaselineAction::AllCurrent => {
                let mut chapters = Chapter::query()
                    .filter(Chapter::manga_id.eq(entry.manga_id) & Chapter::is_available.eq(true))
                    .get()
                    .await?;
                chapters.sort_by(compare_chapters_reading_order);

                if let Some(latest) = chapters.last() {
                    update!(entry {
                        tracking_baseline_chapter_id: Some(latest.id),
                        tracking_baseline_chapter_number: latest.chapter_number,
                        tracking_baseline_source_order: Some(latest.source_order),
                        tracking_initialized_at: Some(now),
                    })
                    .await?;
                } else {
                    update!(entry {
                        tracking_baseline_chapter_id: None::<u64>,
                        tracking_baseline_chapter_number: None::<f64>,
                        tracking_baseline_source_order: None::<i64>,
                        tracking_initialized_at: Some(now),
                    })
                    .await?;
                }
            }
            BaselineAction::FromBeginning => {
                update!(entry {
                    tracking_baseline_chapter_id: None::<u64>,
                    tracking_baseline_chapter_number: None::<f64>,
                    tracking_baseline_source_order: None::<i64>,
                    tracking_initialized_at: Some(now),
                })
                .await?;
            }
            BaselineAction::Chapter(chapter_id) => {
                let Some(chapter) = Chapter::find(chapter_id).await? else {
                    laravel::abort!(404, "Capítulo não encontrado.");
                };

                if chapter.manga_id != entry.manga_id {
                    laravel::abort!(422, "O capítulo selecionado não pertence a este mangá.");
                }

                update!(entry {
                    tracking_baseline_chapter_id: Some(chapter.id),
                    tracking_baseline_chapter_number: chapter.chapter_number,
                    tracking_baseline_source_order: Some(chapter.source_order),
                    tracking_initialized_at: Some(now),
                })
                .await?;
            }
            BaselineAction::LastAcquired => {
                let Some(chapter) = Self::suggested_baseline(user.id, entry.manga_id).await? else {
                    laravel::abort!(
                        422,
                        "Ainda não há histórico individual de aquisição para este mangá."
                    );
                };

                update!(entry {
                    tracking_baseline_chapter_id: Some(chapter.id),
                    tracking_baseline_chapter_number: chapter.chapter_number,
                    tracking_baseline_source_order: Some(chapter.source_order),
                    tracking_initialized_at: Some(now),
                })
                .await?;
            }
        }

        Ok(entry)
    }

    pub async fn suggested_baseline(
        user_id: u64,
        manga_id: u64,
    ) -> laravel::Result<Option<Chapter>> {
        let chapters = Chapter::query()
            .filter(Chapter::manga_id.eq(manga_id))
            .get()
            .await?;

        if chapters.is_empty() {
            return Ok(None);
        }

        let chapter_ids: Vec<u64> = chapters.iter().map(|ch| ch.id).collect();
        let records = UserChapterDownload::query()
            .filter(
                UserChapterDownload::user_id.eq(user_id)
                    & UserChapterDownload::chapter_id.is_in(&chapter_ids),
            )
            .get()
            .await?;

        let mut best: Option<(Chapter, laravel::time::Timestamp)> = None;
        for record in records {
            let Some(ch) = chapters.iter().find(|c| c.id == record.chapter_id) else {
                continue;
            };
            let replace = match &best {
                None => true,
                Some((prev_ch, prev_ts)) => {
                    record.last_downloaded_at > *prev_ts
                        || (record.last_downloaded_at == *prev_ts
                            && compare_chapters_reading_order(ch, prev_ch) == Ordering::Greater)
                }
            };
            if replace {
                best = Some((ch.clone(), record.last_downloaded_at));
            }
        }

        Ok(best.map(|(ch, _)| ch))
    }
}

use laravel::inertia;
use laravel::prelude::*;

use crate::models::{LibraryEntry, LibraryEntryPolicy, User};
use crate::services::releases::{BaselineAction, TrackingService};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateTrackingInput {
    pub tracking_enabled: Option<bool>,
    #[validate(one_of("all_current", "from_beginning", "chapter", "last_acquired"))]
    pub baseline_mode: Option<String>,
    #[validate(min_value(1))]
    pub baseline_chapter_id: Option<u64>,
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    library_entry: LibraryEntry,
    Valid(input): Valid<UpdateTrackingInput>,
) -> laravel::Result<Redirect> {
    user.authorize(LibraryEntryPolicy::update, &library_entry)
        .await?;

    let mut entry = library_entry;

    if let Some(enabled) = input.tracking_enabled {
        entry = TrackingService::set_enabled(entry, enabled).await?;
    }

    if let Some(mode) = input.baseline_mode.as_deref() {
        let action = match mode {
            "all_current" => BaselineAction::AllCurrent,
            "from_beginning" => BaselineAction::FromBeginning,
            "last_acquired" => BaselineAction::LastAcquired,
            "chapter" => {
                let chapter_id = input.baseline_chapter_id.or_abort(422)?;
                BaselineAction::Chapter(chapter_id)
            }
            _ => laravel::abort!(422, "Modo de marco inicial inválido."),
        };

        TrackingService::configure_baseline(&user, entry, action).await?;
        inertia::flash("toast", "Marco inicial de acompanhamento atualizado.")?;
    } else if let Some(enabled) = input.tracking_enabled {
        inertia::flash(
            "toast",
            if enabled {
                "Acompanhamento de releases ativado."
            } else {
                "Acompanhamento de releases desativado."
            },
        )?;
    }

    Ok(Redirect::back())
}

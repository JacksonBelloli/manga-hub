mod check_releases;
mod inspire;
mod recover_downloads;

use laravel::config::Config;
use laravel::schedule::{self, Schedule};

use crate::config::releases::ReleasesConfig;
use crate::jobs::CheckLibraryUpdatesJob;

#[schedule::tasks]
fn schedule(schedule: &mut Schedule, config: &Config) {
    schedule.command("downloads:recover").every_fifteen_minutes();

    if config.section::<ReleasesConfig>().enabled {
        schedule
            .job(CheckLibraryUpdatesJob)
            .every_five_minutes()
            .without_overlapping();
    }
}

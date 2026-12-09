mod inspire;
mod recover_downloads;

use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.command("downloads:recover").every_fifteen_minutes();
}

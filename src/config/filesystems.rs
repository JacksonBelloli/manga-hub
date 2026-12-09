use laravel::config::filesystems::{Filesystems, LocalDisk};
use laravel::config::{self, Env};

pub const MANGAS_DISK: &str = "mangas";

#[config::section]
fn filesystems(env: &Env) -> Filesystems {
    let mut filesystems = Filesystems::from_env(env);
    let root = env
        .get::<String>("MANGAHUB_STORAGE_PATH")
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "storage/app/mangas".to_owned());

    filesystems.add_disk(MANGAS_DISK, LocalDisk::new(root));

    filesystems
}

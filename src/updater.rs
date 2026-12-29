use self_update::{backends::github::Update, cargo_crate_version};

/// Yeni release varsa indirip çalışan dosyanın yerine koyar.
/// Yeni sürüm bir sonraki açılışta devreye girer.
pub fn spawn() {
    if cfg!(debug_assertions) {
        return;
    }
    std::thread::spawn(|| {
        if let Err(e) = update() {
            eprintln!("güncelleme başarısız: {e}");
        }
    });
}

fn update() -> Result<(), Box<dyn std::error::Error>> {
    Update::configure()
        .repo_owner("Mirmir0lucky")
        .repo_name("rustidian")
        .bin_name("rustidian")
        .current_version(cargo_crate_version!())
        .no_confirm(true)
        .show_output(false)
        .show_download_progress(false)
        .build()?
        .update()?;
    Ok(())
}

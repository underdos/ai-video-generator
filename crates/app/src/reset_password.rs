//! `reset-password`: the documented way out for an Operator who forgot the
//! password (spec #41, US 5). ADR-0002 rules out email resets, so this runs
//! on the server, in the app container.

use std::io::{BufRead, Write};

use anyhow::Context;
use studio::Studio;

/// Connects to `database_url`, asks on `input` for confirmation unless
/// `yes`, then deletes the Operator password and every session, reporting
/// on `output`. Fails without changing anything when the database is
/// unreachable or the Operator doesn't confirm.
pub async fn run(
    database_url: &str,
    yes: bool,
    mut input: impl BufRead,
    mut output: impl Write,
) -> anyhow::Result<()> {
    let pool = db::connect(database_url).await.context(
        "tidak bisa terhubung ke database (periksa DATABASE_URL); password tidak diubah",
    )?;

    if !yes {
        write!(
            output,
            "Ini menghapus password Operator dan mengeluarkan semua sesi yang sedang masuk.\n\
             API key, Niche, dan video tidak terpengaruh.\n\
             Lanjutkan? Ketik \"ya\" lalu Enter: "
        )?;
        output.flush()?;
        let mut answer = String::new();
        input.read_line(&mut answer)?;
        if !matches!(answer.trim().to_lowercase().as_str(), "ya" | "y" | "yes") {
            anyhow::bail!("dibatalkan; password tidak diubah");
        }
    }

    let reset = Studio::new(pool.clone())
        .reset_password()
        .await
        .context("reset password gagal; password tidak diubah")?;
    pool.close().await;

    if reset.password_cleared {
        writeln!(
            output,
            "Password Operator dihapus dan {} sesi diakhiri.",
            reset.sessions_ended
        )?;
    } else {
        writeln!(
            output,
            "Belum ada password Operator; {} sesi diakhiri.",
            reset.sessions_ended
        )?;
    }
    writeln!(
        output,
        "Setup wizard terbuka lagi: buka /setup di studio dan segera buat password baru."
    )?;
    Ok(())
}

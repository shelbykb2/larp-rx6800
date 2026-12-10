//! `larp run --preload` (or `RX6800_PRELOAD=1`): what a start does with
//! the pipelines while the title is held at its menu, without the title,
//! so that a launcher can run it ahead of the game: the shaders the lists
//! of earlier runs name are translated into the shader cache and their
//! pipelines' blobs written beside it (`larp_gpu::pipeline::preload`).
//!
//! The setup that bears on the caches' keys and on what is made is a
//! start's own (`crate::run::run`): the cache folders, the replacement
//! shaders, the console model, and the host device the title's creation
//! would make, with the environment's switches. The title is not read,
//! mapped or run, and no window is opened.
//!
//! Its lines on stdout, for the launcher (each flushed; the log is on
//! stderr): `preload: <finished> of <total>` about every 400 ms, then
//! `preload: done, <compiled> compiled, <reused> reused, <seconds> s`, or
//! `preload: nothing listed`, both with exit code 0; on a failure a line
//! starting `preload: failed: ` and exit code 1.

use std::io::Write;
use std::time::Instant;

use anyhow::Result;

use crate::Console;

/// The environment variable that makes `run` a preload. Not `LARP_`: the
/// package's launch script removes every inherited `LARP_` variable.
const ENV: &str = "RX6800_PRELOAD";

/// Whether `run` preloads: with `--preload`, or with [`ENV`] set to `1`.
pub fn wanted(flag: bool) -> bool {
    flag || wanted_by_env(std::env::var(ENV).ok().as_deref())
}

fn wanted_by_env(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

/// Runs the preload and ends the process on a failure; returns when it is
/// done or nothing is listed.
pub fn run(console: Console, limit: Option<usize>) -> Result<()> {
    let began = Instant::now();
    match preload(console, limit) {
        Ok(larp_hle::modules::d3d12x::Preloaded::Nothing) => say("nothing listed"),
        Ok(larp_hle::modules::d3d12x::Preloaded::Done { compiled, reused }) => say(&format!(
            "done, {compiled} compiled, {reused} reused, {:.1} s",
            began.elapsed().as_secs_f64()
        )),
        Err(e) => failed(&format!("{e:#}")),
    }
    Ok(())
}

fn preload(console: Console, limit: Option<usize>) -> Result<larp_hle::modules::d3d12x::Preloaded> {
    use larp_hle::modules::d3d12x;
    let cfg = larp_core::Config::load()?;
    d3d12x::use_shader_cache(cfg.cache_subdir("shaders")?);
    d3d12x::shader_replace::open().map_err(anyhow::Error::msg)?;
    larp_hle::console::set(match console {
        Console::SeriesX => larp_hle::console::Console::SeriesX,
        Console::SeriesS => larp_hle::console::Console::SeriesS,
    });
    d3d12x::on_failure(gpu_failed);
    d3d12x::preload(limit, |finished, total| say(&format!("{finished} of {total}"))).map_err(anyhow::Error::msg)
}

fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "preload: {text}");
    let _ = out.flush();
}

fn gpu_failed(what: &str) -> ! {
    failed(&format!("host GPU failure: {what}"))
}

/// Says why on stdout, on one line, and ends the process with exit code 1
/// at once: a host GPU failure comes here with workers inside the driver,
/// where an orderly exit can wait on them for good.
fn failed(why: &str) -> ! {
    say(&format!("failed: {}", why.replace(['\r', '\n'], " ")));
    tracing::error!(why, "preload: failed");
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: ends our own process.
    unsafe { TerminateProcess(GetCurrentProcess(), 1) };
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    use super::wanted_by_env;

    #[test]
    fn only_a_one_in_the_environment_preloads() {
        for value in [Some("1"), Some(" 1 "), Some("1\n")] {
            assert!(wanted_by_env(value), "{value:?}");
        }
        for value in [None, Some(""), Some("0"), Some("yes"), Some("11")] {
            assert!(!wanted_by_env(value), "{value:?}");
        }
    }
}

// AI generated file, delete comment if you can vouch for the code
mod review;
mod tui;

use anyhow::Result;
use clap::Parser;
use std::env;

#[derive(Parser)]
#[command(version, about = "Review local Git changes with Difftastic")]
struct Args {
    /// Compare a clean branch with the merge base of this Git ref and HEAD.
    #[arg(long, value_name = "REF")]
    base: Option<String>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let review = review::Review::load(&env::current_dir()?, args.base.as_deref())?;
    let mut terminal = ratatui::try_init()?;
    let result = tui::run(&mut terminal, review, args.base);
    let restore = ratatui::try_restore();
    result?;
    restore?;
    Ok(())
}

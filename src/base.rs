use rune::{El, text};

use crate::app::App;
use crate::block::Src;
use crate::theme::SMALL;

pub fn view(a: &App, _src: &str, _s: &Src, _k: u64) -> El {
    text("Databases are not built yet").font(SMALL).color(a.th.faint)
}

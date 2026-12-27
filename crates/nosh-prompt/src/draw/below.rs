//! The command first and the context under it, which goes away with Enter.

use super::above::sides;
use super::{Drawn, Pen};
use crate::text::Text;

pub(super) fn draw(pen: &Pen<'_>) -> Drawn {
    let columns = pen.canvas.columns;
    let (left, right) = sides(pen, columns.saturating_sub(3 + 2), 30);
    let mut line = Text::blank(3);
    line.add(left);
    if !right.is_empty() {
        let used = line.width() + right.width();
        line.space(columns.saturating_sub(used));
        line.add(right);
    }
    let mut start = pen.mark();
    start.space(1);
    Drawn {
        left: start,
        below: Some(line),
        ..Drawn::default()
    }
}

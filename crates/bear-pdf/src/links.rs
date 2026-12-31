//! Following a link clicked on the page, if the person has turned that on. Another page is
//! gone to at once. A web address is shown first, and opens only when the person says so.

use bear_pdf_core::links::Target;
use egui::{CursorIcon, Response};

use crate::app::App;
use crate::canvas::Sheet;
use crate::dialogs::Dialog;
use crate::tools::Tool;

/// The link under the pointer, if the Select tool is in hand.
fn under(app: &App, response: &Response, sheet: Sheet) -> Option<Target> {
    if !app.follow_links || app.tools.tool != Tool::Select {
        return None;
    }
    let at = sheet.to_page(response.hover_pos()?);
    let links = &app.tab()?.info.links;
    links
        .iter()
        .rev()
        .find(|(page, link)| *page == sheet.page && link.rect.contains(at))
        .map(|(_, link)| link.target.clone())
}

/// Call after selecting has had the mouse: a drag still selects the words of a link.
pub fn mouse(app: &mut App, response: &Response, sheet: Sheet) {
    let Some(target) = under(app, response, sheet) else {
        return;
    };
    response.ctx.set_cursor_icon(CursorIcon::PointingHand);
    let words = match &target {
        Target::Web(address) => address.clone(),
        Target::Page(page) => format!("Page {}", page + 1),
    };
    response.clone().on_hover_text_at_pointer(words);
    if !response.clicked() || response.double_clicked() {
        return;
    }
    match target {
        Target::Web(address) => app.dialog = Some(Dialog::OpenLink(address)),
        Target::Page(page) => {
            if let Some(tab) = app.tab_mut() {
                tab.go_to(page);
            }
        }
    }
}

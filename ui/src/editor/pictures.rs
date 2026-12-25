//! The images of the mail being written, under the lines that show them. They are the
//! background of an empty piece, by a rule of style: the text is drawn again at each
//! letter, and has no text of theirs that would move the places of the cursor.

use crate::api::ask;
use crate::state::Ctx;
use leptos::prelude::*;
use leptos::task::spawn_local;
use mince_core::html::escape;
use mince_core::images::is_image;
use serde_json::json;
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

/// The highest an image is shown, in pixels.
const HIGHEST: f64 = 320.0;

/// The address of an image, its width and height.
type Drawn = (String, u32, u32);

/// An image asked for, by its path: `None` until the program has answered.
type Asked = (String, Option<Result<Drawn, ()>>);

#[derive(Clone, Copy)]
pub struct Pictures { ctx: Ctx, all: RwSignal<Vec<Asked>> }

impl Pictures {
    pub fn new(ctx: Ctx) -> Self {
        let all = RwSignal::new(Vec::<Asked>::new());
        let files = Memo::new(move |_| ctx.writing.with(|w| w.as_ref().map(|w| w.draft.attachments.iter().filter(|a| is_image(a)).cloned().collect::<Vec<_>>()).unwrap_or_default()));
        Effect::new(move |_| for path in files.get() {
            if all.with_untracked(|a| a.iter().any(|(p, _)| *p == path)) { continue; }
            all.update(|a| a.push((path.clone(), None)));
            spawn_local(async move {
                let drawn = ask::<Drawn>("preview_file", json!({ "path": path })).await.map_err(|_| ());
                // The mail may be left meanwhile
                all.try_update(|a| if let Some(one) = a.iter_mut().find(|(p, _)| *p == path) { one.1 = Some(drawn); });
                request_animation_frame(seen);
            });
        });
        Self { ctx, all }
    }

    /// The pieces under a line that shows the images `paths`.
    pub fn under(&self, paths: impl Iterator<Item = String>) -> String {
        self.all.with(|all| paths.filter_map(|path| {
            let k = all.iter().position(|(p, _)| *p == path)?;
            Some(match all[k].1.as_ref()? {
                Ok((_, w, h)) => {
                    let (w, h) = (f64::from(*w), f64::from((*h).max(1)));
                    format!("<span class=\"shown-image\" data-k=\"{k}\" style=\"width:{}px;aspect-ratio:{w}/{h}\"></span>", w.min(HIGHEST * w / h))
                }
                Err(()) => format!("<span class=\"shown-image\" data-said=\"{}\"></span>", escape(&self.ctx.t("no_preview"))),
            })
        }).collect())
    }

    /// The rules that draw them.
    pub fn style(&self) -> String {
        self.all.with(|all| all.iter().enumerate().filter_map(|(k, (_, d))| match d { Some(Ok((address, ..))) => Some(format!(".shown-image[data-k=\"{k}\"]{{background-image:url({address})}}")), _ => None }).collect())
    }
}

/// The image just drawn under the line of the cursor brought into view.
fn seen() {
    let Ok(Some(picture)) = document().query_selector(".hl-layer .ln:has(.caret) .shown-image") else { return };
    let nearest = ScrollIntoViewOptions::new();
    nearest.set_block(ScrollLogicalPosition::Nearest);
    picture.scroll_into_view_with_scroll_into_view_options(&nearest);
}

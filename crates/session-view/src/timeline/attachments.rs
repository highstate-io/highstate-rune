//! Show a sent prompt's attachments above its bubble: first the files named by path (`metadata.attachments`) as cards,
//! then its own files. An image is a 132×88 thumbnail that opens the viewer; anything else is a card that shows the file.
//! Attachments wrap with 8 pt gaps, flush right within the bubble's `min(82%, 64ch)` width.

use std::path::Path;

use highstate_kit::model::{self, Attachment};
use rune::{El, FileDialogOptions, SurfaceFit, Tx, el, icon, row};

use crate::TimelineHost;
use crate::composer::attachments::{card, type_label};
use crate::images::{Fetched, OUTLINE_PHOTO, Strip, opens};
use crate::palette::Pal;
use crate::style::BUBBLE_MAX;

/// Reserve the same thumbnail size while loading, after success, and after failure.
const THUMB: (f32, f32) = (132.0, 88.0);

/// Whether prompt `id` has anything [`view`] draws.
pub fn any(id: &str) -> bool {
    !model::user_files(id).is_empty() || !highstate_kit::mention::user_path_attachments(id).is_empty()
}

pub fn view<S: TimelineHost>(s: &S, p: &Pal, id: &str) -> Option<El> {
    let files = model::user_files(id);
    let refs = highstate_kit::mention::user_path_attachments(id);
    if files.is_empty() && refs.is_empty() {
        return None;
    }
    let mut items = row().key("attachments").w_frac(0.82).max_w(BUBBLE_MAX).gap(8.0).flex_wrap().justify_end().items_start();
    // A file named by path shows as its card, its path on hover; the server reads it.
    for (i, r) in refs.iter().enumerate() {
        items = items.child(card(p, &r.name, type_label(&r.name)).key(format!("ref-{i}")).help(r.path.clone()));
    }
    for (i, f) in files.iter().enumerate() {
        items = items.child(if f.is_image() { thumb(s, p, id, &files, i) } else { file_card::<S>(p, i, f) });
    }
    Some(row().w_full().justify_end().child(items))
}

/// An image: its picture cropped to fill, with a 0.5 hairline over it, opening the viewer.
/// Still loading it holds the same space; failed, the photo glyph in it, and a press
/// asks again.
fn thumb<S: TimelineHost>(s: &S, p: &Pal, message: &str, files: &std::sync::Arc<[Attachment]>, i: usize) -> El {
    let f = &files[i];
    let store = s.media_store();
    let key = format!("file-{i}");
    let image = store.image_sized(f, 264.0).filter(|img| img.error().is_none());
    let (w, h) = THUMB;
    let ring = el().key("ring").absolute(0.0, 0.0).size(w, h).radius(6.0).box_shadow(Pal::ring_in(p.border)).inert();
    let tile = el().key(key.clone()).label(f.name.clone()).size(w, h).radius(6.0).fill(p.layer2);
    match image {
        Some(img) => {
            let thumb = tile.pixels_fit(img.pixels(), SurfaceFit::Fill).child(ring);
            let held = el().key(format!("{key}-held")).size(w, h);
            opens(s, thumb, held, Strip::new(format!("user-attachments:{message}"), files.clone(), i), img, Some(message))
        }
        None if store.fetched(f) == Some(Fetched::Loading) => tile.child(ring),
        None => {
            let retry = f.clone();
            tile.role("button")
                .label(highstate_i18n::t!("ui.fileMedia.state.error", kind = highstate_i18n::t!("ui.fileMedia.kind.image")))
                .center()
                .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    tx.instant();
                    s.media_store().retry(&retry);
                })
                .child(icon(&OUTLINE_PHOTO, 20.0).color(p.icon_faint))
                .child(ring)
        }
    }
}

/// Shows a non-image attachment's filename and type. Pressing the card reveals the local
/// file or saves a copy if it has no local path.
fn file_card<S: TimelineHost>(p: &Pal, i: usize, f: &Attachment) -> El {
    let name = highstate_kit::path::basename(&f.name).to_owned();
    let label = if f.mime == "application/pdf" { "PDF".to_owned() } else { type_label(&f.name) };
    let file = f.clone();
    card(p, &name, label)
        .key(format!("file-{i}"))
        .role("button")
        .focusable(true)
        .help(f.name.clone())
        .on_press_tx(move |s: &mut S, tx: &mut Tx| open(s, &file, tx))
}

fn open<S: TimelineHost>(s: &mut S, f: &Attachment, tx: &mut Tx) {
    let path = Path::new(&f.name);
    if path.is_absolute() && s.reveal_file(path) {
        return;
    }
    let Some(bytes) = s.media_store().bytes(f) else { return };
    let name = highstate_kit::path::basename(&f.name);
    let options = FileDialogOptions { file_name: Some(if name.is_empty() { "attachment".into() } else { name.to_owned() }), ..Default::default() };
    tx.save_file(options, move |_: &mut S, answer, _| {
        if let Ok(Some(path)) = answer
            && let Err(e) = std::fs::write(&path, &bytes)
        {
            eprintln!("save attachment: {e}");
        }
    });
}

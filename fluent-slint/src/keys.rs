//! Keyboard shortcuts (same bindings as the web version).
use crate::{app::*, dialogs, menus, model::*, State};
use slint::ComponentHandle;

pub fn handle(name: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
    let u = ui();
    let g = u.global::<State>();
    let modal = g.get_modal().to_string();
    let typing = g.get_typing();
    let key = if name.chars().count() == 1 { name.to_lowercase() } else { name.to_string() };
    let key = key.as_str();
    let p = ctx().st.borrow().active;

    if !modal.is_empty() {
        match (modal.as_str(), key) {
            ("confirm", "Escape") => dialogs::dialog_result("cancel", ""),
            ("lightbox", "Escape") | ("lightbox", "Space") => dialogs::close_modal(),
            ("lightbox", "Left") | ("lightbox", "Up") => dialogs::lb_step(-1),
            ("lightbox", "Right") | ("lightbox", "Down") => dialogs::lb_step(1),
            (_, "Escape") => dialogs::close_modal(),
            _ => return false,
        }
        return true;
    }
    if ctrl && key == "k" {
        menus::run_command("palette");
        return true;
    }
    if typing {
        return false; // the text field handles everything else
    }
    // rename in progress: Escape handled by the editor itself
    if ctrl && !alt {
        let handled = match (key, shift) {
            ("a", _) => { select_all(p); true }
            ("c", false) => { copy_to_clip(p, false); true }
            ("c", true) => { copy_paths(p); true }
            ("x", _) => { copy_to_clip(p, true); true }
            ("v", _) => { paste_clip(p); true }
            ("z", _) => { undo_last(); true }
            ("n", false) => { menus::run_command("new-window"); true }
            ("n", true) => { new_item(p, "folder"); true }
            ("t", _) => { new_tab(p, None); true }
            ("w", _) => { menus::run_command("close-tab"); true }
            ("f", _) | ("e", _) => { dialogs::open_search_dialog(); true }
            ("r", _) => { refresh(p, vec![]); true }
            ("d", _) => { menus::run_command("dual"); true }
            ("i", _) => { menus::run_command("invert"); true }
            ("p", _) => { menus::run_command("details-pane"); true }
            (",", _) => { dialogs::open_settings(); true }
            ("1", _) => { menus::set_view(p, "details"); true }
            ("2", _) => { menus::set_view(p, "small"); true }
            ("3", _) => { menus::set_view(p, "grid"); true }
            ("4", _) => { menus::set_view(p, "large"); true }
            ("=", _) | ("+", _) | ("-", _) | ("_", _) => { cycle_size(p, key == "=" || key == "+"); true }
            ("Delete", _) => { delete_selection(p, true); true }
            ("Tab", _) => { switch_pane(); true }
            _ => false,
        };
        return handled;
    }
    if alt {
        match key {
            "Left" => go_back(p),
            "Right" => go_forward(p),
            "Up" => go_up(p),
            "Enter" => dialogs::show_props(p, selected_paths(p)),
            _ => return false,
        }
        return true;
    }
    let grid = ctx().st.borrow().layout(p).view != "details";
    let cols = ctx().st.borrow().panes[p].cols as i32;
    match key {
        "F2" => rename_selection(p),
        "F5" => refresh(p, vec![]),
        "F11" => crate::toggle_fullscreen(),
        "Delete" => delete_selection(p, shift),
        "Enter" => open_selection(p),
        "Backspace" => go_up(p),
        "Tab" => { if ctx().st.borrow().s.dual_pane { switch_pane(); } else { return false } }
        "Space" => dialogs::open_preview(p),
        "Escape" => {
            let renaming = ctx().st.borrow().panes[p].renaming.is_some();
            if renaming { cancel_rename(p) } else if !clear_search(p) { clear_selection(p) }
        }
        "Down" => move_focus(p, if grid { cols } else { 1 }, shift),
        "Up" => move_focus(p, if grid { -cols } else { -1 }, shift),
        "Right" => move_focus(p, 1, shift),
        "Left" => move_focus(p, -1, shift),
        "PageDown" => move_focus(p, 12, shift),
        "PageUp" => move_focus(p, -12, shift),
        "Home" => focus_index(p, 0, shift),
        "End" => focus_index(p, i32::MAX / 2, shift),
        k if k.chars().count() == 1 && !k.chars().next().map(|c| c.is_control()).unwrap_or(true) => type_ahead(p, k),
        _ => return false,
    }
    true
}

fn cycle_size(p: usize, bigger: bool) {
    let order = ["details", "small", "grid", "large"];
    let cur = ctx().st.borrow().layout(p).view;
    let i = order.iter().position(|v| *v == cur).unwrap_or(0) as i32;
    let n = (i + if bigger { 1 } else { -1 }).clamp(0, 3) as usize;
    menus::set_view(p, order[n]);
}

fn switch_pane() {
    let (dual, a) = { let st = ctx().st.borrow(); (st.s.dual_pane, st.active) };
    if dual {
        set_active(1 - a);
    }
}

#[allow(dead_code)]
fn _t(_: &AppState) {}

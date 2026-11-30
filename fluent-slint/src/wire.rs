//! Connects every `Backend` callback declared in ui/backend.slint to Rust.
use crate::{app::*, dialogs, menus, AppWindow, Backend, State, Tr};
use slint::{ComponentHandle, SharedString};

pub fn wire(window: &AppWindow) {
    let b = window.global::<Backend>();
    let sh = |s: SharedString| s.to_string();

    window.global::<Tr>().on_lookup(|k| {
        let c = ctx();
        let r = c.st.try_borrow().map(|s| s.tr.t(&k)).unwrap_or_else(|_| k.to_string());
        ss(r)
    });

    // ---- navigation / panes
    b.on_navigate(move |p, path| { set_active(p as usize); navigate(p as usize, sh(path), true) });
    b.on_go_back(|p| { set_active(p as usize); go_back(p as usize) });
    b.on_go_forward(|p| { set_active(p as usize); go_forward(p as usize) });
    b.on_go_up(|p| { set_active(p as usize); go_up(p as usize) });
    b.on_refresh(|p| refresh(p as usize, vec![]));
    b.on_activate_pane(|p| set_active(p as usize));
    b.on_new_tab(|p| { set_active(p as usize); new_tab(p as usize, None) });
    b.on_close_tab(|p, i| close_tab(p as usize, i as usize));
    b.on_switch_tab(|p, i| { set_active(p as usize); switch_tab(p as usize, i as usize) });
    b.on_tab_menu(|p, i, x, y| menus::tab_menu(p as usize, i as usize, x, y));
    b.on_history_menu(|p, back, x, y| menus::history_menu(p as usize, back, x, y));
    b.on_set_filter(|p, t| set_filter(p as usize, t.to_string()));
    b.on_deep_search(|p, t| dialogs::deep_search(p as usize, t.to_string()));
    b.on_clear_search(|p| { clear_search(p as usize); });
    b.on_set_kind(|p, k| set_kind(p as usize, k.to_string()));
    b.on_toggle_dual(|| menus::run_command("dual"));
    b.on_toggle_fullscreen(|| crate::toggle_fullscreen());
    b.on_grid_cols(|p, cols| {
        let p = p as usize;
        let changed = { let mut st = ctx().st.borrow_mut(); let c = (cols.max(1)) as usize; let ch = st.panes[p].cols != c; st.panes[p].cols = c; ch };
        if changed {
            rebuild_grid_for(p);
        }
    });

    // ---- selection / opening
    b.on_row_click(|p, row, ctrl, shift| { let p = p as usize; set_active(p); if let Some(oi) = order_of_row(p, row) { select_order(p, oi, ctrl, shift) } });
    b.on_row_open(|p, row| open_row(p as usize, row));
    b.on_row_context(|p, row, x, y| menus::row_menu(p as usize, row, x, y));
    b.on_bg_context(|p, x, y| menus::bg_menu(p as usize, x, y));
    b.on_header_select(|p, row, _| select_group(p as usize, row as usize));
    b.on_select_all(|p| select_all(p as usize));
    b.on_clear_selection(|p| { set_active(p as usize); clear_selection(p as usize) });
    b.on_toggle_check(|p, row| { let p = p as usize; if let Some(oi) = order_of_row(p, row) { select_order(p, oi, true, false) } });
    b.on_rename_commit(|p, path, name| commit_rename(p as usize, &path, &name));
    b.on_rename_cancel(|p| cancel_rename(p as usize));
    b.on_drag_end(|src, path, ctrl| {
        let u = ui();
        let g = u.global::<State>();
        let (tp, target) = (g.get_drop_pane(), g.get_drop_target().to_string());
        g.set_drop_pane(-1);
        g.set_drop_target("".into());
        if tp >= 0 {
            drop_payload(tp as usize, &target, &format!("{src}\n{path}"), ctrl);
        }
    });
    b.on_drop_on(|p, target, payload, ctrl| drop_payload(p as usize, &target, &payload, ctrl));

    // ---- view
    b.on_set_view(|p, v| menus::set_view(p as usize, &v));
    b.on_set_sort(|p, k, asc| menus::set_sort(p as usize, &k, asc));
    b.on_sort_click(|p, k| menus::sort_click(p as usize, &k));
    b.on_set_group(|p, g| menus::set_group(p as usize, &g));
    b.on_column_menu(|x, y| { let p = ctx().st.borrow().active; menus::simple_menu("columns", p, x, y) });
    b.on_resize_col(|id, w| {
        let w = w.clamp(60.0, 600.0);
        { ctx().st.borrow_mut().s.col_w.insert(id.to_string(), w); }
        let u = ui();
        let g = u.global::<State>();
        match id.as_str() { "modified" => g.set_col_modified_w(w), "created" => g.set_col_created_w(w), "type" => g.set_col_type_w(w), _ => g.set_col_size_w(w) }
        mark_dirty();
    });
    b.on_fit_col(|id| {
        let p = ctx().st.borrow().active;
        let w = { let st = ctx().st.borrow(); fit_width(&st, p, &id) };
        let u = ui();
        let g = u.global::<State>();
        match id.as_str() { "modified" => g.set_col_modified_w(w), "created" => g.set_col_created_w(w), "type" => g.set_col_type_w(w), _ => g.set_col_size_w(w) }
        ctx().st.borrow_mut().s.col_w.insert(id.to_string(), w);
        mark_dirty();
    });
    b.on_toggle_column(|id| menus::run_command(&format!("col:{id}")));
    b.on_crumb_menu(|p, path, x, y| menus::crumb_menu(p as usize, &path, x, y));
    b.on_view_menu(|p, x, y| menus::simple_menu("view", p as usize, x, y));
    b.on_sort_menu(|p, x, y| menus::simple_menu("sort", p as usize, x, y));
    b.on_filter_menu(|p, x, y| menus::simple_menu("filter", p as usize, x, y));
    b.on_new_menu(|p, x, y| menus::simple_menu("new", p as usize, x, y));
    b.on_more_menu(|x, y| { let p = ctx().st.borrow().active; menus::simple_menu("tools", p, x, y) });

    // ---- command bar & sidebar
    b.on_cmd(|id| menus::run_cmd_with_arg(&id));
    b.on_new_item(|p, k| new_item(p as usize, &k));
    b.on_sidebar_toggle(|p| tree_toggle(&p));
    b.on_sidebar_context(|p, path, x, y| {
        let drive = path.len() <= 3;
        menus::path_menu(p as usize, &path, drive, x, y)
    });
    b.on_quick_context(|key, path, x, y| menus::quick_menu(&key, &path, x, y));
    b.on_open_recycle(|| { let _ = crate::open_recycle_bin(); });
    b.on_home_context(|path, x, y| menus::path_menu(0, &path, false, x, y));

    // ---- popup menu & dialogs
    b.on_menu_action(|id| menus::menu_action(&id));
    b.on_close_modal(|| {
        let m = ui().global::<State>().get_modal();
        if m == "confirm" { dialogs::dialog_result("cancel", "") } else { dialogs::close_modal() }
    });
    b.on_dialog_result(|id, v| dialogs::dialog_result(&id, &v));
    b.on_open_settings(|| dialogs::open_settings());
    b.on_open_palette(|| menus::run_command("palette"));
    b.on_palette_query(|q| dialogs::palette_query(&q));
    b.on_palette_run(|id| dialogs::palette_run(&id));
    b.on_open_search(|| dialogs::open_search_dialog());
    b.on_search_run(|q, re, kind, min, minu, max, maxu, after, before| dialogs::run_search(q.to_string(), re, kind.to_string(), (min.to_string(), minu.to_string()), (max.to_string(), maxu.to_string()), after.to_string(), before.to_string()));
    b.on_search_save(|q, _name, re, kind, min, max, after, before, _a, _b| {
        dialogs::search_save((q.to_string(), re, kind.to_string(), min.to_string(), max.to_string(), after.to_string(), before.to_string()))
    });
    b.on_search_use_saved(|i| dialogs::search_use_saved(i as usize));
    b.on_search_delete_saved(|i| dialogs::search_delete_saved(i as usize));
    b.on_search_clear_history(|| { ctx().st.borrow_mut().s.search_history.clear(); mark_dirty(); dialogs::open_search_dialog() });
    b.on_rename_preview(|a, b2, c, d, e, f, g, h, i, j| dialogs::rename_preview((a.to_string(), b2.to_string(), c.to_string(), d.to_string(), e, f.to_string(), g, h.to_string(), i.to_string(), j.to_string())));
    b.on_rename_apply(|a, b2, c, d, e, f, g, h, i, j| dialogs::rename_apply((a.to_string(), b2.to_string(), c.to_string(), d.to_string(), e, f.to_string(), g, h.to_string(), i.to_string(), j.to_string())));
    b.on_lb_step(|d| dialogs::lb_step(d));
    b.on_lb_open(|| { if let Some(p) = dialogs::lb_current() { let a = ctx().st.borrow().active; open_path(a, &p, false) } });
    b.on_lb_reveal(|| { if let Some(p) = dialogs::lb_current() { let _ = crate::fsops::reveal_item(&p); } });
    b.on_props_open_location(|| {});
    b.on_style_set(|f, v| dialogs::style_set(&f, &v));
    b.on_style_apply(|| dialogs::style_apply());
    b.on_style_reset(|| dialogs::style_reset());
    b.on_dupes_scan(|kb| dialogs::dupes_scan(&kb));
    b.on_dupes_toggle(|i| dialogs::dupes_toggle(i as usize));
    b.on_dupes_delete(|| dialogs::dupes_delete());
    b.on_dupes_cancel(|| crate::fsops::CANCEL.store(true, std::sync::atomic::Ordering::SeqCst));
    b.on_dupes_reveal(|i| dialogs::dupes_reveal(i as usize));
    b.on_usage_open(|p| dialogs::open_usage(Some(p.to_string())));
    b.on_usage_up(|| dialogs::usage_up());
    b.on_cancel_op(|| crate::fsops::CANCEL.store(true, std::sync::atomic::Ordering::SeqCst));

    // ---- settings
    b.on_setting(|k, v| dialogs::apply_setting(&k, &v));
    b.on_custom_add(|a, b2, c, d| dialogs::custom_add(&a, &b2, &c, &d));
    b.on_custom_remove(|id| dialogs::custom_remove(&id));
    b.on_random_add(|a, b2| dialogs::random_add(&a, &b2));
    b.on_random_remove(|id| dialogs::random_remove(&id));
    b.on_menu_toggle(|id, on| dialogs::apply_setting(&format!("menu:{id}"), if on { "1" } else { "0" }));
    b.on_menu_reset(|| dialogs::menu_reset());
    b.on_tag_rename(|id, n| dialogs::tag_rename(&id, &n));
    b.on_reset_settings(|| dialogs::reset_settings());
    b.on_clear_cache(|| dialogs::clear_cache());
    b.on_open_url(|u| { let _ = open::that(u.as_str()); });
    b.on_copy_text(|t| copy_text(&t));

    // ---- keyboard / mouse
    b.on_key(|name, ctrl, shift, alt| crate::keys::handle(&name, ctrl, shift, alt));
    b.on_mouse_nav(|fwd| { let p = ctx().st.borrow().active; if fwd { go_forward(p) } else { go_back(p) } });
    b.on_toast_dismiss(|i| dismiss_toast(i as usize));
}

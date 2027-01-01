use eframe::egui;
use std::path::PathBuf;

use crate::io::{read_alignment, write_alignment, FileFormat};
use crate::model::{Alignment, EditOp, Selection, Sequence};
use crate::view::{blend, color_for, order};

// COMMAND is ⌘ on macOS and Ctrl elsewhere.
const fn cmd(key: egui::Key) -> egui::KeyboardShortcut {
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, key)
}
const SC_OPEN: egui::KeyboardShortcut = cmd(egui::Key::O);
const SC_SAVE: egui::KeyboardShortcut = cmd(egui::Key::S);
const SC_UNDO: egui::KeyboardShortcut = cmd(egui::Key::Z);
const SC_COPY: egui::KeyboardShortcut = cmd(egui::Key::C); // label only, arrives as Event::Copy
const SC_FIND: egui::KeyboardShortcut = cmd(egui::Key::F);

/// On-screen name of a shortcut: "⌘O" on macOS, "Ctrl+O" elsewhere.
///
/// Not `Context::format_shortcut`: with egui's default fonts it gives "Cmd+O" on macOS.
fn keys(shortcut: egui::KeyboardShortcut) -> String {
    let is_mac = cfg!(target_os = "macos");
    let names = if is_mac { egui::ModifierNames::SYMBOLS } else { egui::ModifierNames::NAMES };
    shortcut.format(&names, is_mac)
}

#[derive(Clone, Debug)]
enum Drag {
    Select { anchor: (usize, usize) },
    Row    { from: usize, current_y: f32 },
}

pub struct AlignApp {
    aln: Alignment,
    path: Option<PathBuf>,
    source_format: Option<FileFormat>,
    cell: egui::Vec2,
    name_col_w: f32,
    selection: Option<Selection>,
    drag: Option<Drag>,
    undo: Vec<EditOp>,
    status: String,

    renaming: Option<usize>,   // row currently being renamed
    rename_text: String,
    rename_focus: bool,

    consensus: Vec<u8>,
    consensus_dirty: bool,

    find_open: bool,
    find_query: String,
    find_focus: bool,
    find_cached_query: String,
    find_matches: Vec<(usize, usize, usize)>,
    find_cursor: usize,

    pending_scroll: Option<(usize, usize)>,
}

impl Default for AlignApp {
    fn default() -> Self {
        let demo = Alignment {
            sequences: vec![
                Sequence { name: "seq1".into(), residues: b"ACGTACGT--ACGT".to_vec() },
                Sequence { name: "seq2".into(), residues: b"ACGTACGTAAACGT".to_vec() },
                Sequence { name: "seq3".into(), residues: b"ACGT-CGTAAACGT".to_vec() },
                Sequence { name: "seq4".into(), residues: b"ACGTACGTAA-CGT".to_vec() },
            ],
        };
        Self {
            aln: demo,
            path: None,
            source_format: None,
            cell: egui::vec2(14.0, 18.0),
            name_col_w: 140.0,
            selection: None,
            drag: None,
            undo: Vec::new(),
            status: format!(
                "Ready. {} open · {} save · {} find · drag names to reorder.",
                keys(SC_OPEN), keys(SC_SAVE), keys(SC_FIND),
            ),
            consensus: Vec::new(),
            consensus_dirty: true,
            find_open: false,
            find_query: String::new(),
            find_focus: false,
            find_cached_query: String::new(),
            find_matches: Vec::new(),
            find_cursor: 0,
            pending_scroll: None,
            renaming: None,
            rename_text: String::new(),
            rename_focus: false,
        }
    }
}

impl AlignApp {
    fn draw_rename_window(&mut self, ctx: &egui::Context) {
        let Some(row) = self.renaming else { return; };
        if row >= self.aln.nrows() {
            self.renaming = None;
            return;
        }
        let old_name = self.aln.sequences[row].name.clone();
        let mut commit = false;
        let mut cancel = false;

        egui::Window::new(format!("Rename sequence #{}", row + 1))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_min_width(380.0);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Current name:");
                    ui.monospace(&old_name);
                });
                ui.add_space(8.0);
                ui.label("New name:");
                let edit = ui.add_sized(
                    [360.0, 28.0],
                    egui::TextEdit::singleline(&mut self.rename_text)
                        .font(egui::FontId::monospace(16.0))
                        .hint_text("Type the new name…"),
                );
                if self.rename_focus {
                    edit.request_focus();
                    self.rename_focus = false;
                }
                let enter = edit.lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() || esc { cancel = true; }
                    ui.add_space(ui.available_width() - 80.0);
                    let can_commit = !self.rename_text.trim().is_empty();
                    if ui.add_enabled(can_commit,
                        egui::Button::new("Rename")).clicked() || (enter && can_commit)
                    {
                        commit = true;
                    }
                });
            });

        if commit {
            let new_name = self.rename_text.clone();
            self.commit_rename(new_name);
        }
        if cancel {
            self.renaming = None;
            self.rename_text.clear();
            self.status = "Rename cancelled".into();
        }
    }
    fn try_open_path(&mut self, path: PathBuf) {
        match read_alignment(&path) {
            Ok((aln, fmt)) => {
                self.aln = aln;
                self.source_format = Some(fmt);
                self.status = format!(
                    "Loaded {:?}: {} seqs × {} cols from {}",
                    fmt, self.aln.nrows(), self.aln.ncols(),
                    path.file_name().and_then(|s| s.to_str()).unwrap_or("?")
                );
                self.path = Some(path);
                self.selection = None;
                self.undo.clear();
                self.mark_dirty();
            }
            Err(e) => self.status = format!("Open error: {e}"),
        }
    }
    fn mark_dirty(&mut self) {
        self.consensus_dirty = true;
        self.find_cached_query.clear();
    }
    fn ensure_consensus(&mut self) {
        if self.consensus_dirty {
            self.consensus = self.aln.consensus();
            self.consensus_dirty = false;
        }
    }

    fn action_start_rename(&mut self, row: usize) {
        if row >= self.aln.nrows() { return; }
        self.renaming = Some(row);
        self.rename_text = self.aln.sequences[row].name.clone();
        self.rename_focus = true;
    }

    fn action_rename_selected(&mut self) {
        let Some(sel) = self.selection.clone() else {
            self.status = "Select a sequence first".into(); return;
        };
        self.action_start_rename(sel.rows.start);
    }

    fn commit_rename(&mut self, new_name: String) {
        let Some(row) = self.renaming.take() else { return; };
        if row >= self.aln.nrows() { return; }
        let trimmed = new_name.trim().to_string();
        if trimmed.is_empty() { self.status = "Name cannot be empty".into(); return; }
        if trimmed == self.aln.sequences[row].name { return; }
        let old = std::mem::replace(&mut self.aln.sequences[row].name, trimmed.clone());
        self.undo.push(EditOp::RenameSequence { row, old_name: old });
        self.mark_dirty();
        self.status = format!("Renamed row {} → {}", row + 1, trimmed);
    }

    // ── File ───────────────────────────────────────────────────────
    fn action_open(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Alignments",
                &["fa","fasta","fna","faa","aln","phy","phylip","nex","nexus","nxs","clw","clustal","msf","mase"])
            .add_filter("FASTA",   &["fa","fasta","fna","faa"])
            .add_filter("PHYLIP",  &["phy","phylip"])
            .add_filter("NEXUS",   &["nex","nexus","nxs"])
            .add_filter("CLUSTAL", &["aln","clw","clustal"])
            .add_filter("MSF",     &["msf"])
            .add_filter("MASE",    &["mase"])
            .add_filter("All",     &["*"])
            .pick_file()
        {
            self.try_open_path(path);
        }
    }

    fn action_save_as(&mut self) {
        let default_name = self.path.as_ref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("alignment.fasta")
            .to_string();
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("FASTA",   &["fasta","fa"])
            .add_filter("PHYLIP",  &["phy","phylip"])
            .add_filter("NEXUS",   &["nex","nexus"])
            .add_filter("CLUSTAL", &["aln","clw"])
            .add_filter("MSF",     &["msf"])
            .add_filter("MASE",    &["mase"])
            .set_file_name(default_name)
            .save_file()
        {
            match write_alignment(&path, &self.aln) {
                Ok(fmt) => {
                    self.status = format!("Saved as {:?}: {}", fmt, path.display());
                    self.path = Some(path);
                    self.source_format = Some(fmt);
                }
                Err(e) => self.status = format!("Save error: {e}"),
            }
        }
    }

    // ── Edits ──────────────────────────────────────────────────────
    fn action_insert_gap(&mut self) {
        let Some(sel) = self.selection.clone() else { return; };
        let col = sel.cols.start;
        for r in sel.rows.clone() {
            let s = &mut self.aln.sequences[r];
            while s.residues.len() < col { s.residues.push(b'-'); }
            s.residues.insert(col, b'-');
        }
        self.aln.pad_to_equal_length();
        self.undo.push(EditOp::InsertGapColumn { col, rows: sel.rows.clone() });
        let w = sel.cols.end - sel.cols.start;
        self.selection = Some(Selection { rows: sel.rows, cols: (col+1)..(col+1+w) });
        self.mark_dirty();
        self.status = format!("Inserted gap at col {}", col + 1);
    }

    fn action_delete_columns(&mut self) {
        let Some(sel) = self.selection.clone() else { return; };
        let mut removed: Vec<Vec<u8>> = Vec::new();
        for r in sel.rows.clone() {
            let s = &mut self.aln.sequences[r];
            let end = sel.cols.end.min(s.residues.len());
            let start = sel.cols.start.min(end);
            removed.push(s.residues[start..end].to_vec());
            s.residues.drain(start..end);
        }
        self.aln.pad_to_equal_length();
        self.undo.push(EditOp::DeleteColumns {
            cols: sel.cols.clone(), rows: sel.rows.clone(), removed,
        });
        self.selection = None;
        self.mark_dirty();
        self.status = "Deleted columns".into();
    }

    fn action_write_char(&mut self, byte: u8) {
        let Some(sel) = self.selection.clone() else { return; };
        let col = sel.cols.start;
        for r in sel.rows.clone() {
            let s = &mut self.aln.sequences[r];
            while s.residues.len() < col { s.residues.push(b'-'); }
            s.residues.insert(col, byte);
        }
        self.aln.pad_to_equal_length();
        self.undo.push(EditOp::InsertChars { col, rows: sel.rows.clone() });
        let nc = col + 1;
        let w = sel.cols.end - sel.cols.start;
        self.selection = Some(Selection { rows: sel.rows, cols: nc..(nc + w.max(1)) });
        self.mark_dirty();
        self.status = format!("Inserted '{}' at col {}", byte as char, col + 1);
    }

    fn action_backspace(&mut self) {
        let Some(sel) = self.selection.clone() else { return; };
        let col = sel.cols.start;
        if col == 0 { return; }
        let mut removed: Vec<Vec<u8>> = Vec::new();
        for r in sel.rows.clone() {
            let s = &mut self.aln.sequences[r];
            if col - 1 < s.residues.len() {
                removed.push(vec![s.residues.remove(col - 1)]);
            } else { removed.push(vec![b'-']); }
        }
        self.aln.pad_to_equal_length();
        self.undo.push(EditOp::DeleteColumns {
            cols: (col-1)..col, rows: sel.rows.clone(), removed,
        });
        self.selection = Some(Selection { rows: sel.rows, cols: (col-1)..col });
        self.mark_dirty();
    }

    fn action_move(&mut self, dx: i32, dy: i32) {
        let Some(sel) = self.selection.clone() else { return; };
        let nr = self.aln.nrows() as i32;
        let nc = self.aln.ncols() as i32;
        if nr == 0 || nc == 0 { return; }
        let r = (sel.rows.start as i32 + dy).clamp(0, nr - 1) as usize;
        let c = (sel.cols.start as i32 + dx).clamp(0, nc - 1) as usize;
        self.selection = Some(Selection { rows: r..r+1, cols: c..c+1 });
        self.pending_scroll = Some((r, c));
    }

    fn action_move_row(&mut self, from: usize, to: usize) {
        if from == to { return; }
        let n = self.aln.nrows();
        if from >= n || to >= n { return; }
        let s = self.aln.sequences.remove(from);
        self.aln.sequences.insert(to, s);

        let mut perm: Vec<usize> = (0..n).collect();
        let item = perm.remove(from);
        perm.insert(to, item);
        let mut inverse = vec![0usize; n];
        for (new_pos, &old_pos) in perm.iter().enumerate() {
            inverse[old_pos] = new_pos;
        }
        self.undo.push(EditOp::ReorderRows { perm_inverse: inverse });
        self.selection = None;
        self.mark_dirty();
        self.status = format!("Moved row {} → {}", from + 1, to + 1);
    }

    fn action_undo(&mut self) {
        let Some(op) = self.undo.pop() else { return; };
        match op {
            EditOp::InsertGapColumn { col, rows } => {
                for r in rows {
                    let s = &mut self.aln.sequences[r];
                    if col < s.residues.len() && s.residues[col] == b'-' {
                        s.residues.remove(col);
                    }
                }
            }
            EditOp::InsertChars { col, rows } => {
                for r in rows {
                    let s = &mut self.aln.sequences[r];
                    if col < s.residues.len() { s.residues.remove(col); }
                }
            }
            EditOp::DeleteColumns { cols, rows, removed } => {
                for (i, r) in rows.clone().enumerate() {
                    let s = &mut self.aln.sequences[r];
                    let at = cols.start.min(s.residues.len());
                    s.residues.splice(at..at, removed[i].iter().copied());
                }
            }
            EditOp::ReorderRows { perm_inverse } => {
                let n = perm_inverse.len();
                let mut restored: Vec<Sequence> = vec![Sequence::default(); n];
                for (old_pos, &new_pos) in perm_inverse.iter().enumerate() {
                    if new_pos < self.aln.sequences.len() {
                        restored[old_pos] = self.aln.sequences[new_pos].clone();
                    }
                }
                self.aln.sequences = restored;
            }
            EditOp::RenameSequence { row, old_name } => {
                if row < self.aln.sequences.len() {
                    self.aln.sequences[row].name = old_name;
                }
            }
        }
        self.aln.pad_to_equal_length();
        self.mark_dirty();
        self.status = "Undo".into();
    }

    fn action_copy(&mut self) {
        let Some(sel) = self.selection.clone() else {
            self.status = "Nothing selected to copy".into(); return;
        };
        let mut out = String::new();
        for r in sel.rows.clone() {
            let s = &self.aln.sequences[r];
            let end = sel.cols.end.min(s.residues.len());
            let start = sel.cols.start.min(end);
            out.push_str(&format!(">{}\n", s.name));
            out.push_str(std::str::from_utf8(&s.residues[start..end]).unwrap_or(""));
            out.push('\n');
        }
        match arboard::Clipboard::new() {
            Ok(mut cb) => {
                if cb.set_text(out).is_ok() { self.status = "Copied as FASTA".into(); }
                else { self.status = "Clipboard write failed".into(); }
            }
            Err(e) => self.status = format!("Clipboard error: {e}"),
        }
    }

    // ── Find ───────────────────────────────────────────────────────
    fn ensure_find_index(&mut self) {
        if self.find_cached_query == self.find_query { return; }
        self.find_cached_query = self.find_query.clone();
        self.find_matches.clear();
        let q: Vec<u8> = self.find_query.bytes()
            .filter(|b| !b.is_ascii_whitespace())
            .map(|b| b.to_ascii_uppercase()).collect();
        if q.is_empty() { self.find_cursor = 0; return; }
        for (r, s) in self.aln.sequences.iter().enumerate() {
            if s.residues.len() < q.len() { continue; }
            let mut c = 0;
            while c + q.len() <= s.residues.len() {
                let mut ok = true;
                for k in 0..q.len() {
                    if s.residues[c + k].to_ascii_uppercase() != q[k] { ok = false; break; }
                }
                if ok { self.find_matches.push((r, c, q.len())); }
                c += 1;
            }
        }
        self.find_cursor = 0;
    }

    fn find_next(&mut self) {
        self.ensure_find_index();
        if self.find_matches.is_empty() {
            self.status = "No matches".into(); return;
        }
        let (r, c, len) = self.find_matches[self.find_cursor];
        self.selection = Some(Selection { rows: r..r+1, cols: c..c+len });
        self.pending_scroll = Some((r, c));
        self.find_cursor = (self.find_cursor + 1) % self.find_matches.len();
        self.status = format!("Match {} / {}", self.find_cursor + 1, self.find_matches.len());
    }

    fn find_prev(&mut self) {
        self.ensure_find_index();
        if self.find_matches.is_empty() { self.status = "No matches".into(); return; }
        if self.find_cursor == 0 { self.find_cursor = self.find_matches.len() - 1; }
        else { self.find_cursor -= 1; }
        let (r, c, len) = self.find_matches[self.find_cursor];
        self.selection = Some(Selection { rows: r..r+1, cols: c..c+len });
        self.pending_scroll = Some((r, c));
        self.status = format!("Match {} / {}", self.find_cursor + 1, self.find_matches.len());
    }

    // ── Grid rendering ─────────────────────────────────────────────
    fn draw_grid(&mut self, ui: &mut egui::Ui) {
        self.ensure_consensus();

        let cell = self.cell;
        let name_w = self.name_col_w;
        let ruler_h = cell.y;
        let nrows = self.aln.nrows();
        let ncols = self.aln.ncols();
        if nrows == 0 || ncols == 0 { ui.label("Empty alignment."); return; }

        let visible_rows_total = nrows + 1;

        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                let total = egui::vec2(
                    name_w + cell.x * ncols as f32,
                    ruler_h + cell.y * visible_rows_total as f32,
                );
                let (rect, response) = ui.allocate_exact_size(
                    total, egui::Sense::click_and_drag());
                let origin = rect.min;

                let frozen_name_x  = origin.x + viewport.min.x;
                let frozen_ruler_y = origin.y + viewport.min.y;
                let grid_origin    = origin + egui::vec2(name_w, ruler_h);

                let first_col = (((viewport.min.x - name_w) / cell.x).floor() as isize).max(0) as usize;
                let last_col  = (((viewport.max.x - name_w) / cell.x).ceil() as isize).max(0) as usize;
                let last_col  = last_col.min(ncols);
                let first_row = (((viewport.min.y - ruler_h) / cell.y).floor() as isize).max(0) as usize;
                let last_row  = (((viewport.max.y - ruler_h) / cell.y).ceil() as isize).max(0) as usize;
                let last_row  = last_row.min(nrows);

                let cells_clip = egui::Rect::from_min_max(
                    egui::pos2(frozen_name_x + name_w, frozen_ruler_y + ruler_h),
                    egui::pos2(origin.x + viewport.max.x, origin.y + viewport.max.y),
                );
                let cells_painter = ui.painter_at(cells_clip);
                let font_cell  = egui::FontId::monospace(cell.y * 0.85);
                let font_small = egui::FontId::monospace(cell.y * 0.7);

                // Row band for the sequence being renamed (across all cells)
                if let Some(rr) = self.renaming {
                    if (first_row..last_row).contains(&rr) {
                        let y = grid_origin.y + rr as f32 * cell.y;
                        cells_painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(grid_origin.x + first_col as f32 * cell.x, y),
                                egui::vec2(
                                    (last_col - first_col) as f32 * cell.x,
                                    cell.y,
                                ),
                            ),
                            0.0,
                            egui::Color32::from_rgba_unmultiplied(255, 224, 130, 220),
                        );
                    }
                }

                // Cells
                for r in first_row..last_row {
                    let seq = &self.aln.sequences[r];
                    let row_end = last_col.min(seq.residues.len());
                    for c in first_col..row_end {
                        let ch = seq.residues[c];
                        let pos = grid_origin + egui::vec2(c as f32 * cell.x, r as f32 * cell.y);
                        let cr = egui::Rect::from_min_size(pos, cell);
                        let mut bg = color_for(ch);
                        if let Some(sel) = &self.selection {
                            if sel.rows.contains(&r) && sel.cols.contains(&c) {
                                bg = blend(bg, egui::Color32::from_rgb(80,140,255), 0.45);
                            }
                        }
                        cells_painter.rect_filled(cr, 0.0, bg);
                        cells_painter.text(cr.center(), egui::Align2::CENTER_CENTER,
                            (ch as char).to_string(), font_cell.clone(),
                            egui::Color32::from_gray(20));
                    }
                }

                // Consensus row
                let consensus_y = grid_origin.y + nrows as f32 * cell.y;
                cells_painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(grid_origin.x + first_col as f32 * cell.x, consensus_y),
                        egui::pos2(grid_origin.x + last_col as f32 * cell.x, consensus_y + cell.y),
                    ),
                    0.0, egui::Color32::from_gray(245),
                );
                for c in first_col..last_col {
                    let mark = self.consensus.get(c).copied().unwrap_or(b' ');
                    if mark == b'*' {
                        let cx = grid_origin.x + (c as f32 + 0.5) * cell.x;
                        cells_painter.text(
                            egui::pos2(cx, consensus_y + cell.y * 0.5),
                            egui::Align2::CENTER_CENTER, "*",
                            font_cell.clone(),
                            egui::Color32::from_rgb(40, 90, 40),
                        );
                    }
                }

                // Drop indicator while dragging a row
                if let Some(Drag::Row { current_y, .. }) = self.drag {
                    let target = ((current_y - grid_origin.y) / cell.y).floor() as isize;
                    let target = target.clamp(0, nrows as isize) as f32;
                    let y = grid_origin.y + target * cell.y;
                    cells_painter.line_segment(
                        [egui::pos2(origin.x + viewport.min.x + name_w, y),
                         egui::pos2(origin.x + viewport.max.x, y)],
                        egui::Stroke::new(2.0, egui::Color32::from_rgb(60, 120, 220)),
                    );
                }

                // Ruler
                let ruler_rect = egui::Rect::from_min_max(
                    egui::pos2(frozen_name_x + name_w, frozen_ruler_y),
                    egui::pos2(origin.x + viewport.max.x, frozen_ruler_y + ruler_h),
                );
                let ruler_painter = ui.painter_at(ruler_rect);
                ruler_painter.rect_filled(ruler_rect, 0.0, egui::Color32::from_gray(225));
                for c in first_col..last_col {
                    if (c + 1) % 10 == 0 {
                        let x = grid_origin.x + (c as f32 + 0.5) * cell.x;
                        ruler_painter.text(
                            egui::pos2(x, frozen_ruler_y + ruler_h * 0.5),
                            egui::Align2::CENTER_CENTER,
                            format!("{}", c + 1),
                            font_small.clone(),
                            egui::Color32::from_gray(60),
                        );
                    }
                }

                // Name column (frozen)
                let names_rect = egui::Rect::from_min_max(
                    egui::pos2(frozen_name_x, origin.y + viewport.min.y),
                    egui::pos2(frozen_name_x + name_w, origin.y + viewport.max.y),
                );
                let names_painter = ui.painter_at(names_rect);
                names_painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(frozen_name_x, frozen_ruler_y + ruler_h),
                        egui::pos2(frozen_name_x + name_w, origin.y + viewport.max.y),
                    ), 0.0, egui::Color32::from_gray(235));
                names_painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(frozen_name_x, frozen_ruler_y),
                        egui::pos2(frozen_name_x + name_w, frozen_ruler_y + ruler_h),
                    ), 0.0, egui::Color32::from_gray(215));

                for r in first_row..last_row {
                    let seq = &self.aln.sequences[r];

                    // Yellow band in the name column for the row being renamed.
                    if self.renaming == Some(r) {
                        names_painter.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(frozen_name_x,
                                    grid_origin.y + r as f32 * cell.y),
                                egui::vec2(name_w, cell.y),
                            ),
                            0.0,
                            egui::Color32::from_rgb(255, 224, 130),
                        );
                        continue;
                    }

                    if let Some(Drag::Row { from, .. }) = self.drag {
                        if from == r {
                            names_painter.rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(frozen_name_x,
                                        grid_origin.y + r as f32 * cell.y),
                                    egui::vec2(name_w, cell.y),
                                ),
                                0.0,
                                egui::Color32::from_rgb(210, 225, 250),
                            );
                        }
                    }
                    names_painter.text(
                        egui::pos2(frozen_name_x + 6.0,
                                   grid_origin.y + r as f32 * cell.y + cell.y * 0.5),
                        egui::Align2::LEFT_CENTER,
                        &seq.name,
                        font_cell.clone(),
                        egui::Color32::from_rgb(40, 40, 40),
                    );
                }
                names_painter.text(
                    egui::pos2(frozen_name_x + 6.0,
                        grid_origin.y + nrows as f32 * cell.y + cell.y * 0.5),
                    egui::Align2::LEFT_CENTER,
                    "Consensus",
                    font_cell.clone(),
                    egui::Color32::from_rgb(70, 100, 70),
                );

                // Pointer mapping helpers
                let in_name_col = |p: egui::Pos2| -> bool {
                    p.x >= frozen_name_x && p.x < frozen_name_x + name_w
                        && p.y >= frozen_ruler_y + ruler_h
                };
                let point_to_row = |p: egui::Pos2| -> Option<usize> {
                    let r = ((p.y - grid_origin.y) / cell.y).floor() as isize;
                    if r < 0 { None } else {
                        let r = r as usize;
                        if r >= nrows { None } else { Some(r) }
                    }
                };
                let point_to_cell = |p: egui::Pos2| -> Option<(usize, usize)> {
                    if p.x < frozen_name_x + name_w { return None; }
                    if p.y < frozen_ruler_y + ruler_h { return None; }
                    let c = ((p.x - grid_origin.x) / cell.x).floor() as isize;
                    let r = ((p.y - grid_origin.y) / cell.y).floor() as isize;
                    if r < 0 || c < 0 { return None; }
                    let (r, c) = (r as usize, c as usize);
                    if r >= nrows || c >= ncols { return None; }
                    Some((r, c))
                };

                let press_origin = ui.input(|i| i.pointer.press_origin());

                // Double-click a name → start rename
                if response.double_clicked() {
                    if let Some(p) = press_origin.or(response.interact_pointer_pos()) {
                        if in_name_col(p) {
                            if let Some(r) = point_to_row(p) {
                                self.renaming = Some(r);
                                self.rename_text = self.aln.sequences[r].name.clone();
                                self.rename_focus = true;
                            }
                        }
                    }
                }

                if response.drag_started() {
                    if let Some(p) = press_origin {
                        if in_name_col(p) {
                            if let Some(r) = point_to_row(p) {
                                self.drag = Some(Drag::Row { from: r, current_y: p.y });
                            }
                        } else if let Some(rc) = point_to_cell(p) {
                            self.drag = Some(Drag::Select { anchor: rc });
                            self.selection = Some(Selection {
                                rows: rc.0..rc.0 + 1,
                                cols: rc.1..rc.1 + 1,
                            });
                        }
                    }
                } else if response.dragged() {
                    if let Some(p) = response.interact_pointer_pos() {
                        match self.drag.clone() {
                            Some(Drag::Row { from, .. }) => {
                                self.drag = Some(Drag::Row { from, current_y: p.y });
                            }
                            Some(Drag::Select { anchor }) => {
                                if let Some((r, c)) = point_to_cell(p) {
                                    let (r0, r1) = order(anchor.0, r);
                                    let (c0, c1) = order(anchor.1, c);
                                    self.selection = Some(Selection {
                                        rows: r0..r1 + 1,
                                        cols: c0..c1 + 1,
                                    });
                                }
                            }
                            None => {}
                        }
                    }
                } else if response.drag_stopped() {
                    if let Some(Drag::Row { from, current_y }) = self.drag.clone() {
                        let mut target =
                            ((current_y - grid_origin.y) / cell.y).floor() as isize;
                        target = target.clamp(0, nrows as isize - 1);
                        let to = target as usize;
                        self.action_move_row(from, to);
                    }
                    self.drag = None;
                } else if response.clicked() {
                    if let Some(p) = press_origin.or(response.interact_pointer_pos()) {
                        if let Some(rc) = point_to_cell(p) {
                            self.selection = Some(Selection {
                                rows: rc.0..rc.0 + 1,
                                cols: rc.1..rc.1 + 1,
                            });
                        }
                    }
                }

                if let Some((r, c)) = self.pending_scroll.take() {
                    let pos = grid_origin + egui::vec2(c as f32 * cell.x, r as f32 * cell.y);
                    let rect = egui::Rect::from_min_size(pos, cell);
                    ui.scroll_to_rect(rect, Some(egui::Align::Center));
                }
            });
    }


    // ── Find window ────────────────────────────────────────────────
    fn draw_find_window(&mut self, ctx: &egui::Context) {
        if !self.find_open { return; }
        let mut keep_open = self.find_open;
        egui::Window::new("Find")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 48.0))
            .open(&mut keep_open)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Pattern:");
                    let edit = ui.text_edit_singleline(&mut self.find_query);
                    if self.find_focus { edit.request_focus(); self.find_focus = false; }
                    let entered = edit.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("◀ Prev").clicked() { self.find_prev(); }
                    if ui.button("Next ▶").clicked() || entered { self.find_next(); }
                });
                self.ensure_find_index();
                ui.label(if self.find_query.is_empty() {
                    "Type a residue pattern (e.g. ATG, GCNNTG…)".to_string()
                } else if self.find_matches.is_empty() {
                    "No matches".to_string()
                } else {
                    format!("{} matches", self.find_matches.len())
                });
            });
        self.find_open = keep_open;
    }
}

impl eframe::App for AlignApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut do_open = false;
        let mut do_save = false;
        let mut do_copy = false;
        let mut do_undo = false;
        let mut do_insert_gap = false;
        let mut do_delete = false;
        let mut do_backspace = false;
        let mut do_find_open = false;
        let mut do_find_close = false;
        let mut do_rename = false;
        let mut moves: Vec<(i32, i32)> = Vec::new();
        let mut typed: Vec<u8> = Vec::new();

        ctx.input_mut(|i| {
            if i.consume_shortcut(&SC_OPEN) { do_open = true; }
            if i.consume_shortcut(&SC_SAVE) { do_save = true; }
            if i.consume_shortcut(&SC_UNDO) { do_undo = true; }
            if i.consume_shortcut(&SC_FIND) { do_find_open = true; }
            if i.key_pressed(egui::Key::F2) { do_rename = true; }
        });
        // ── Drag & drop files into the window ──────────────────────
        let mut dropped: Option<PathBuf> = None;
        let mut hovering = false;
        ctx.input(|i| {
            hovering = !i.raw.hovered_files.is_empty();
            if let Some(f) = i.raw.dropped_files.first() {
                if let Some(p) = &f.path {
                    dropped = Some(p.clone());
                }
            }
        });
        if let Some(p) = dropped { self.try_open_path(p); }
        let any_focus = ctx.memory(|m| m.focused().is_some());
        let renaming  = self.renaming.is_some();
        let suppress  = any_focus || renaming;
        ctx.input(|i| {
            if !renaming && i.key_pressed(egui::Key::F2) { do_rename = true; }
        });
        ctx.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Copy => { do_copy = true; }
                    egui::Event::Cut  => { do_copy = true; }
                    egui::Event::Text(text) if !suppress => {
                        if !(i.modifiers.command || i.modifiers.ctrl || i.modifiers.alt) {
                            for ch in text.chars() {
                                if ch == ' ' { do_insert_gap = true; }
                                else if ch.is_ascii()
                                    && (ch.is_ascii_alphanumeric() || "-.*?".contains(ch))
                                {
                                    typed.push(ch.to_ascii_uppercase() as u8);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if i.key_pressed(egui::Key::Escape) && self.find_open {
                do_find_close = true;
            }
            if !suppress {
                if i.key_pressed(egui::Key::Backspace) { do_backspace = true; }
                if i.key_pressed(egui::Key::Delete)    { do_delete    = true; }
                if i.key_pressed(egui::Key::ArrowLeft)  { moves.push((-1, 0)); }
                if i.key_pressed(egui::Key::ArrowRight) { moves.push(( 1, 0)); }
                if i.key_pressed(egui::Key::ArrowUp)    { moves.push(( 0,-1)); }
                if i.key_pressed(egui::Key::ArrowDown)  { moves.push(( 0, 1)); }
            }
        });

        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button(format!("Open…   {}", keys(SC_OPEN))).clicked() { do_open = true; ui.close_menu(); }
                    if ui.button(format!("Save As… {}", keys(SC_SAVE))).clicked() { do_save = true; ui.close_menu(); }
                    ui.separator();
                    if ui.button("Quit").clicked() { std::process::exit(0); }
                });
                ui.menu_button("Edit", |ui| {
                    if ui.button(format!("Undo  {}", keys(SC_UNDO))).clicked() { do_undo = true; ui.close_menu(); }
                    if ui.button(format!("Copy  {}", keys(SC_COPY))).clicked() { do_copy = true; ui.close_menu(); }
                    if ui.button(format!("Find  {}", keys(SC_FIND))).clicked() { do_find_open = true; ui.close_menu(); }
                    ui.separator();
                    if ui.button("Insert gap (Space)").clicked()   { do_insert_gap = true; ui.close_menu(); }
                    if ui.button("Delete columns (Del)").clicked() { do_delete = true; ui.close_menu(); }
                    if ui.button("Rename sequence  F2").clicked() { do_rename = true; ui.close_menu(); }
                });
                ui.menu_button("View", |ui| {
                    ui.label("Cell size");
                    ui.add(egui::Slider::new(&mut self.cell.x, 6.0..=24.0).text("width"));
                    ui.add(egui::Slider::new(&mut self.cell.y, 8.0..=28.0).text("height"));
                });
                ui.separator();
                let fmt = match self.source_format {
                    Some(FileFormat::Fasta)   => "FASTA",
                    Some(FileFormat::Phylip)  => "PHYLIP",
                    Some(FileFormat::Nexus)   => "NEXUS",
                    Some(FileFormat::Clustal) => "CLUSTAL",
                    Some(FileFormat::Msf)     => "MSF",
                    Some(FileFormat::Mase)    => "MASE",
                    None                      => "—",
                };
                ui.label(format!("{} • {} seqs × {} cols",
                    fmt, self.aln.nrows(), self.aln.ncols()));
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(row) = self.renaming {
                    ui.colored_label(
                        egui::Color32::from_rgb(180, 90, 0),
                        format!("✏ Renaming row {} — Enter to confirm, Esc to cancel",
                                row + 1),
                    );
                } else {
                    ui.label(&self.status);
                }
                if let Some(sel) = &self.selection {
                    ui.separator();
                    ui.label(format!(
                        "Sel: rows {}..{}, cols {}..{}",
                        sel.rows.start + 1, sel.rows.end,
                        sel.cols.start + 1, sel.cols.end,
                    ));
                }
            });
        });

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| { self.draw_grid(ui); });
        if hovering {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(screen, 0.0,
                egui::Color32::from_rgba_unmultiplied(80, 140, 255, 60));
            painter.rect_stroke(
                screen.shrink(6.0),
                8.0,
                egui::Stroke::new(3.0, egui::Color32::from_rgb(60, 120, 220)),
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "Drop alignment file to open",
                egui::FontId::proportional(28.0),
                egui::Color32::from_rgb(20, 60, 140),
            );
        }
        if do_find_open  { self.find_open = true; self.find_focus = true; }
        if do_find_close { self.find_open = false; }
        self.draw_find_window(ctx);

        if do_open       { self.action_open(); }
        if do_save       { self.action_save_as(); }
        if do_copy       { self.action_copy(); }
        if do_undo       { self.action_undo(); }
        if do_insert_gap { self.action_insert_gap(); }
        if do_delete     { self.action_delete_columns(); }
        if do_backspace  { self.action_backspace(); }
        if do_rename     { self.action_rename_selected(); }
        for b in typed { self.action_write_char(b); }
        for (dx, dy) in moves { self.action_move(dx, dy); }

        self.draw_rename_window(ctx);
    }
}

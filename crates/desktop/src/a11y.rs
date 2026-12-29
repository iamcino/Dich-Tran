//! Accessibility tree sourced from the same geometry, Host snapshot and hit
//! regions as painted UI. Windows exposes this through AccessKit/UI Automation.
use super::*;
use accesskit::{
    Action as AAction, ActionData, ActionRequest, Live, Node, NodeId, Role, TreeId, TreeInfo,
    TreeUpdate,
};

const ROOT: NodeId = NodeId(1);
const STATUS: NodeId = NodeId(2);
const BOARD: NodeId = NodeId(3);
const REVEAL: NodeId = NodeId(4);
const CAPTURE_RED: NodeId = NodeId(5);
const CAPTURE_BLACK: NodeId = NodeId(6);
const SQUARE_BASE: u64 = 100;
const BUTTON_BASE: u64 = 1000;
fn rect(r: Rect) -> accesskit::Rect {
    accesskit::Rect::new(
        f64::from(r.x),
        f64::from(r.y),
        f64::from(r.x + r.width),
        f64::from(r.y + r.height),
    )
}
fn square_name(index: Square, cell: i8, selected: bool, check: bool, legal: bool) -> String {
    let mut n = if cell == 0 {
        format!("Ô {index}, trống")
    } else {
        let piece = ["", "Tướng", "Sĩ", "Tượng", "Mã", "Xe", "Pháo", "Tốt"]
            [usize::from(cell.unsigned_abs())];
        format!("{} {piece}, ô {index}", if cell > 0 { "Đỏ" } else { "Đen" })
    };
    if selected {
        n.push_str(", đã chọn");
    }
    if check {
        n.push_str(", đang bị chiếu");
    }
    if legal {
        n.push_str(", đích hợp lệ");
    }
    n
}
impl App {
    pub(super) fn accessibility_tree(&self, layout: &Layout) -> TreeUpdate {
        let mut root = Node::new(Role::Window);
        root.set_label("Dịch Trận - Sở Hà Hán Giới");
        let mut nodes = Vec::new();
        let mut children = Vec::new();
        let mut focus = ROOT;
        if self.puzzle_confirm.is_some() {
            let mut status = Node::new(Role::Label);
            status.set_live(Live::Polite);
            status.set_label(self.puzzle_confirm_status());
            nodes.push((STATUS, status));
            children.push(STATUS);
        } else if self.training_modal.is_some() {
            let mut status = Node::new(Role::Label);
            status.set_live(Live::Polite);
            status.set_label(self.training_status());
            nodes.push((STATUS, status));
            children.push(STATUS);
        } else if self.audio_open {
            let mut status = Node::new(Role::Label);
            status.set_label(format!(
                "Âm sắc. Tiếng quân {} phần trăm. Lời xướng {} phần trăm. {}",
                self.cue_volume,
                self.voice_volume,
                sound::VOICE_STATUS
            ));
            nodes.push((STATUS, status));
            children.push(STATUS);
        } else if self.materials_open {
            let mut status = Node::new(Role::Label);
            let pair = self.board.materials();
            status.set_label(format!(
                "Chất liệu. Bàn {}, quân {}.",
                pair.board.label(),
                pair.piece.label()
            ));
            nodes.push((STATUS, status));
            children.push(STATUS);
        } else if self.puzzle_catalog_open || (self.model.home && self.model.puzzle.is_some()) {
            let mut status = Node::new(Role::Label);
            status.set_label(if self.puzzle_catalog_open {
                "Danh mục Cờ thế"
            } else {
                "Trang chủ"
            });
            nodes.push((STATUS, status));
            children.push(STATUS);
        } else if let Some(puzzle) = self.model.puzzle.as_ref() {
            let a = puzzle.attempt();
            let mut status = Node::new(Role::Label);
            status.set_live(Live::Polite);
            let mut text = if let Some(label) = self.model.study_label() {
                format!("Học lời giải, chỉ đọc; {label}")
            } else {
                format!("Cờ thế; {:?}; {} nước", a.phase, a.state.ply)
            };
            if a.solution_seen {
                text.push_str("; Đã xem lời giải");
            }
            if let Some(sq) = self.model.hint_origin {
                text.push_str(&format!("; Gợi ý quân ở ô {sq}"));
            }
            if let Some(mv) = self.model.hint_move {
                text.push_str(&format!("; Gợi ý nước {}{}", mv.from(), mv.to()));
            }
            if let Some(panel) = self.model.puzzle_panel() {
                if a.ready_for_assessment() {
                    text.push_str("; ");
                    text.push_str(panel.standing.label());
                    if let Some(proof) = panel.verified_goal {
                        text.push_str("; ");
                        text.push_str(proof.evidence);
                    }
                    if let Some(report) = panel.last_report {
                        text.push_str("; ");
                        text.push_str(&report.coverage);
                        text.push_str("; ");
                        text.push_str(&report.quality);
                        if let Some(goal) = &report.goal {
                            text.push_str("; ");
                            text.push_str(goal.outcome);
                            text.push_str("; ");
                            text.push_str(&goal.points);
                            text.push_str("; ");
                            text.push_str(goal.comparison);
                        }
                    }
                }
            }
            status.set_label(text);
            nodes.push((STATUS, status));
            children.push(STATUS);
        } else if let Some(covered) = self.model.co_up_state() {
            let live = &covered.snapshot;
            let mut status = Node::new(Role::Label);
            status.set_live(Live::Polite);
            let side = if live.turn == Side::Red {
                "Đỏ"
            } else {
                "Đen"
            };
            let description = if let Some(ply) = self.model.review {
                format!("Cờ úp, đang xem kỳ phổ {ply}/{}", live.ply)
            } else {
                match live.status {
                    Status::Active if self.model.engine_failed() => {
                        "Cờ úp, máy lỗi, chưa ghi nước".into()
                    }
                    Status::Active if self.model.machine_turn() => {
                        format!("Cờ úp, máy {side} đang nghĩ")
                    }
                    Status::Active => format!("Cờ úp, {side} đến lượt"),
                    Status::Paused => "Cờ úp, đã tạm dừng".into(),
                    Status::Finished => match live.winner {
                        Some(Winner::Red) => "Cờ úp, Đỏ thắng".into(),
                        Some(Winner::Black) => "Cờ úp, Đen thắng".into(),
                        _ => "Cờ úp, hòa".into(),
                    },
                }
            };
            status.set_label(format!(
                "{description}, {} nước{}",
                live.ply,
                if self.model.review.is_none() && live.check {
                    "; Chiếu"
                } else {
                    ""
                }
            ));
            nodes.push((STATUS, status));
            children.push(STATUS);
            if let Some(cue) = self
                .co_up_notice
                .as_ref()
                .filter(|cue| self.valid_co_up_cue(cue))
            {
                let mut reveal = Node::new(Role::Label);
                reveal.set_live(Live::Polite);
                reveal.set_label(cue.announcement.clone());
                nodes.push((REVEAL, reveal));
                children.push(REVEAL);
            }
        } else if let Some(live) = self.model.snapshot() {
            let mut status = Node::new(Role::Label);
            status.set_live(Live::Polite);
            let side = if live.turn == Side::Red {
                "Đỏ"
            } else {
                "Đen"
            };
            let description = match live.status {
                Status::Active if self.model.engine_failed() => "Máy lỗi, chưa ghi nước".into(),
                Status::Active if self.model.machine_turn() => format!("Máy {side} đang nghĩ"),
                Status::Active => format!("{side} đến lượt"),
                Status::Paused => "Đã tạm dừng".into(),
                Status::Finished => format!("Ván kết thúc: {:?}", live.winner),
            };
            status.set_label(format!(
                "{}{}, {} nước{}",
                description,
                if live.check { "; Chiếu" } else { "" },
                live.ply,
                if self.model.machine_clock_running() {
                    "; Đợi máy đi xong để xem lại hoặc về trang chủ"
                } else {
                    ""
                }
            ));
            if let Some(offer) = self.model.live.as_ref().and_then(|s| s.draw_offer) {
                status.set_label(format!(
                    "{} đề nghị hòa; {}",
                    if offer.offered_by == Side::Red {
                        "Đỏ"
                    } else {
                        "Đen"
                    },
                    description
                ));
            }
            if let Some(mv) = self.model.hint_move {
                status.set_label(format!("{description}; Gợi ý: {}{}", mv.from(), mv.to()));
            }
            nodes.push((STATUS, status));
            children.push(STATUS);
        }
        if self.model.home
            && !self.puzzle_catalog_open
            && !self.materials_open
            && !self.audio_open
            && self.training_modal.is_none()
            && self.puzzle_confirm.is_none()
        {
            if let Some(label) = self.model.learning_status() {
                let id = NodeId(12);
                let mut state = Node::new(Role::Label);
                state.set_label(label);
                nodes.push((id, state));
                children.push(id);
            }
        }
        if !self.materials_open
            && !self.audio_open
            && self.training_modal.is_none()
            && self.puzzle_confirm.is_none()
            && !self.model.home
            && !self.draw_dialog
            && !self.drawer_open
            && self.model.study_board().is_none()
        {
            let trays = self.model.capture_trays();
            for (id, name, cells) in [
                (CAPTURE_RED, "Đỏ đã ăn", trays.red),
                (CAPTURE_BLACK, "Xanh đã ăn", trays.black),
            ] {
                let mut node = Node::new(Role::Label);
                let labels = cells
                    .iter()
                    .map(|&cell| {
                        let piece = match cell.unsigned_abs() {
                            1 => "Tướng",
                            2 => "Sĩ",
                            3 => "Tượng",
                            4 => "Mã",
                            5 => "Xe",
                            6 => "Pháo",
                            7 => "Tốt",
                            _ => "Quân úp",
                        };
                        format!("{piece} {}", if cell > 0 { "Đỏ" } else { "Đen" })
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                node.set_label(if cells.is_empty() {
                    format!("{name} 0 quân")
                } else {
                    format!("{name} {} quân: {labels}", cells.len())
                });
                nodes.push((id, node));
                children.push(id);
            }
        }
        if !(self.materials_open
            || self.audio_open
            || self.training_modal.is_some()
            || self.puzzle_confirm.is_some()
            || self.model.home
            || self.drawer_open
            || self.draw_dialog)
        {
            if let Some(live) = self.model.co_up_state() {
                let projected = if self.model.review.is_some() {
                    self.model.co_up_board().map(|board| {
                        dt_desktop::co_up_accessibility::read_only_squares(
                            &board, layout.geo, self.focus,
                        )
                    })
                } else {
                    dt_desktop::co_up_accessibility::live_squares(
                        &live.snapshot,
                        layout.geo,
                        self.model.selected,
                        self.focus,
                        !self.confirm_resign,
                    )
                    .ok()
                };
                if let Some(projected) = projected {
                    let mut group = Node::new(Role::Group);
                    group.set_label("Bàn cờ úp công khai, 9 cột, 10 hàng");
                    group.set_bounds(rect(layout.geo.bounds()));
                    let mut squares = Vec::with_capacity(90);
                    for square in projected {
                        let id = NodeId(SQUARE_BASE + square.square.index() as u64);
                        let mut node = Node::new(Role::Button);
                        node.set_label(square.label);
                        node.set_bounds(rect(square.bounds));
                        node.add_action(AAction::Focus);
                        if square.enabled {
                            node.add_action(AAction::Click);
                        } else {
                            node.set_disabled();
                        }
                        if square.focused {
                            focus = id;
                        }
                        squares.push(id);
                        nodes.push((id, node));
                    }
                    group.set_children(squares);
                    children.push(BOARD);
                    nodes.push((BOARD, group));
                }
            } else if let (Some(board), Some(live)) = (self.model.board(), self.model.snapshot()) {
                let mut group = Node::new(Role::Group);
                group.set_label("Bàn cờ 9 cột, 10 hàng");
                group.set_bounds(rect(layout.geo.bounds()));
                let mut squares = Vec::with_capacity(90);
                let selected = self.model.selected;
                let can_play = self.model.can_play();
                for (i, &cell) in board.cells().iter().enumerate() {
                    let sq = Square::from_index(i as u8).expect("board cell");
                    let id = NodeId(SQUARE_BASE + i as u64);
                    let mut node = Node::new(Role::Button);
                    let [x, y] = layout.geo.point(sq);
                    let px = layout.geo.pitch() * layout.geo.scale_at([x, y]) * 0.48;
                    let py = layout.geo.vertical_pitch() * 0.48;
                    node.set_bounds(rect(Rect {
                        x: x - px,
                        y: y - py,
                        width: px * 2.,
                        height: py * 2.,
                    }));
                    let checked = self.model.review.is_none()
                        && self.model.study_board().is_none()
                        && live.check
                        && cell == if live.turn == Side::Red { 1 } else { -1 };
                    let legal = can_play
                        && selected.is_some_and(|from| {
                            live.legal.iter().any(|m| m.from() == from && m.to() == sq)
                        });
                    node.set_label(square_name(sq, cell, selected == Some(sq), checked, legal));
                    node.add_action(AAction::Focus);
                    if can_play {
                        node.add_action(AAction::Click);
                    } else {
                        node.set_disabled();
                    }
                    if self.focus == Some(sq) {
                        focus = id;
                    }
                    squares.push(id);
                    nodes.push((id, node));
                }
                group.set_children(squares);
                children.push(BOARD);
                nodes.push((BOARD, group));
            }
        }
        if !self.materials_open
            && !self.audio_open
            && self.training_modal.is_none()
            && self.puzzle_confirm.is_none()
        {
            if let (Some(draft), Some(geo)) = (self.start_edit.as_ref(), self.setup_geo) {
                if let Ok(board) = draft.board_draft() {
                    let mut group = Node::new(Role::Group);
                    group.set_label("Bàn chọn thế bắt đầu");
                    group.set_bounds(rect(geo.bounds()));
                    let mut squares = Vec::with_capacity(90);
                    for (i, &cell) in board.board.cells().iter().enumerate() {
                        let sq = Square::from_index(i as u8).expect("square");
                        let id = NodeId(SQUARE_BASE + i as u64);
                        let mut node = Node::new(Role::Button);
                        let [x, y] = geo.point(sq);
                        let rx = geo.pitch() * geo.scale_at([x, y]) * 0.48;
                        let ry = geo.vertical_pitch() * 0.48;
                        node.set_bounds(rect(Rect {
                            x: x - rx,
                            y: y - ry,
                            width: rx * 2.,
                            height: ry * 2.,
                        }));
                        let legal = self.setup_selected.is_some_and(|from| {
                            board.legal.iter().any(|m| m.from() == from && m.to() == sq)
                        });
                        let selectable = board.selectable.contains(&sq);
                        let mut label =
                            square_name(sq, cell, self.setup_selected == Some(sq), false, legal);
                        if board.removed.contains(&sq) {
                            label = format!("Ô {sq}, đã bỏ quân, khôi phục");
                        } else if draft.mode == Mode::Pieces && selectable {
                            label.push_str(", bỏ quân");
                        } else if draft.mode == Mode::Moves && selectable && !legal {
                            label.push_str(", có thể chấp nước");
                        }
                        node.set_label(label);
                        node.add_action(AAction::Focus);
                        if selectable || legal {
                            node.add_action(AAction::Click);
                        } else {
                            node.set_disabled();
                        }
                        if self.setup_focus == Some(sq) && self.focus_button.is_none() {
                            focus = id;
                        }
                        squares.push(id);
                        nodes.push((id, node));
                    }
                    group.set_children(squares);
                    nodes.push((BOARD, group));
                    children.push(BOARD);
                }
            }
        }
        for (i, hit) in self.hits.iter().enumerate() {
            let id = NodeId(BUTTON_BASE + hit.action.accessibility_id());
            let mut node = Node::new(if hit.action == Click::StartText {
                Role::TextInput
            } else {
                Role::Button
            });
            node.set_label(hit.label.clone());
            node.set_bounds(rect(hit.rect));
            node.add_action(AAction::Click);
            node.add_action(AAction::Focus);
            if hit.action == Click::StartText {
                if let Some(draft) = self.start_edit.as_ref() {
                    node.set_value(draft.field());
                    node.add_action(AAction::SetValue);
                }
            }
            if self.focus_button == Some(i)
                || (hit.action == Click::StartText && self.editing_start_text)
            {
                focus = id;
            }
            children.push(id);
            nodes.push((id, node));
        }
        root.set_children(children);
        nodes.push((ROOT, root));
        TreeUpdate {
            nodes,
            tree: Some(TreeInfo {
                root: ROOT,
                toolkit_name: Some("Cino UI / winit".into()),
                toolkit_version: Some("0.20".into()),
            }),
            tree_id: TreeId::ROOT,
            focus,
        }
    }
    pub(super) fn publish_accessibility(&mut self) {
        if !self.a11y_active {
            return;
        }
        let Some(layout) = self.layout() else {
            return;
        };
        let tree = self.accessibility_tree(&layout);
        if let Some(adapter) = self.accessibility.as_mut() {
            adapter.update_if_active(|| tree);
        }
    }
    pub(super) fn accessibility_action(&mut self, request: ActionRequest) {
        let id = request.target_node.0;
        if id >= BUTTON_BASE {
            if let Some((index, hit)) = self
                .hits
                .iter()
                .enumerate()
                .find(|(_, h)| BUTTON_BASE + h.action.accessibility_id() == id)
            {
                let a = hit.action;
                self.focus_button = Some(index);
                self.focus = None;
                self.setup_focus = None;
                if a == Click::StartText {
                    self.editing_start_text = true;
                    self.edit_select_all = false;
                    if request.action == AAction::SetValue {
                        if let (Some(draft), Some(ActionData::Value(value))) =
                            (self.start_edit.as_mut(), request.data)
                        {
                            if let Some(field) = draft.field_mut() {
                                field.clear();
                            }
                            draft.append(&value);
                            self.setup_selected = None;
                            self.model.message.clear();
                        }
                    }
                } else {
                    self.editing_start_text = false;
                    self.edit_select_all = false;
                    if request.action == AAction::Click {
                        self.action(a);
                    }
                }
            }
        } else if (SQUARE_BASE..SQUARE_BASE + 90).contains(&id) && self.start_edit.is_some() {
            let sq = Square::from_index((id - SQUARE_BASE) as u8).expect("setup square");
            self.setup_focus = Some(sq);
            self.focus_button = None;
            self.editing_start_text = false;
            self.edit_select_all = false;
            if request.action == AAction::Click {
                self.setup_choose(sq);
            }
        } else if (SQUARE_BASE..SQUARE_BASE + 90).contains(&id)
            && self.puzzle_confirm.is_none()
            && !self.model.home
            && !self.draw_dialog
            && self.layout().is_some_and(|_| !self.drawer_open)
        {
            let sq = Square::from_index((id - SQUARE_BASE) as u8).expect("board cell");
            self.focus = Some(sq);
            self.focus_button = None;
            if request.action == AAction::Click {
                let prior = self.model.selected;
                self.board_intent(sq, None);
                self.selection_changed(prior, None);
            }
        }
        self.request();
        self.publish_accessibility();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readable_piece_and_check_names() {
        let sq = Square::from_index(85).unwrap();
        assert_eq!(
            square_name(sq, 1, true, true, false),
            "Đỏ Tướng, ô e0, đã chọn, đang bị chiếu"
        );
        let target = Square::from_index(67).unwrap();
        assert_eq!(
            square_name(target, 0, false, false, true),
            "Ô e2, trống, đích hợp lệ"
        );
    }
}

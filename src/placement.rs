//! Taskbar positions in screen pixels. Only a confirmed edit changes preferences.
//! Both programs use the same deterministic plan and place only their own window.
use crate::taskbar::{self, Plan};
use crate::win::{px, Rect};

pub const FREE: u8 = 0;
pub const LEFT: u8 = 1;
pub const BEFORE: u8 = 2;
pub const AFTER: u8 = 3;
pub const RIGHT: u8 = 4;
pub const AUTO: u8 = 5;
pub const SMALL: u8 = 2;
pub const LOOK: u8 = 1;
pub const SP: usize = 1;
pub const LINK: usize = 0;
pub fn role() -> usize {
    usize::from(env!("CARGO_PKG_NAME") == "system-pulse")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Prefs {
    pub size: u8, // 0 auto, 1 full, 2 compact, 3 minimal
    pub dock: u8,
    pub priority: u8, // 0 nearest, 1 largest, 2 smallest
    pub locked: bool,
    pub snap: bool,
    pub avoid: bool,
    pub anchor: i32, // logical offset for legacy configurations
    pub span: i32,   // width available to the left edge at the time of the edit
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            size: 0,
            dock: FREE,
            priority: 0,
            locked: true,
            snap: true,
            avoid: true,
            anchor: 8,
            span: 0,
        }
    }
}
impl Prefs {
    pub fn parse(raw: &str) -> Self {
        let mut p = Self::default();
        for line in raw.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let v = value.trim();
            let option = |max: u8| {
                v.parse::<u8>()
                    .ok()
                    .filter(|n| *n <= max)
                    .unwrap_or_default()
            };
            match key.trim() {
                "anchor" => p.anchor = v.parse().unwrap_or(8).clamp(0, 65535),
                "anchor_span" => p.span = v.parse().unwrap_or(0).clamp(0, 65535),
                "widget_size" => p.size = option(3),
                "dock" => p.dock = option(AUTO),
                "layout_priority" => p.priority = option(2),
                "position_locked" => p.locked = v != "false",
                "snap" => p.snap = v != "false",
                "avoid" => p.avoid = v != "false",
                _ => {}
            }
        }
        p
    }
    pub fn encode(self) -> String {
        format!("anchor={}\r\nanchor_span={}\r\nwidget_size={}\r\ndock={}\r\nlayout_priority={}\r\nposition_locked={}\r\nsnap={}\r\navoid={}\r\n",self.anchor,self.span,self.size,self.dock,self.priority,self.locked,self.snap,self.avoid)
    }
    pub fn remember(&mut self, bar: Rect, slot: Rect) {
        self.dock = FREE;
        // A ratio of physical pixels preserves single-pixel keyboard edits at fractional DPI.
        self.span = (bar.w() - slot.w()).clamp(1, 65535);
        self.anchor = (slot.l - bar.l).clamp(0, self.span);
    }
    fn custom(self) -> bool {
        self.dock != AUTO && (self.dock != FREE || self.span > 0 || self.anchor != 8)
    }

    // Only numeric placement hints are exposed on our HWND. No pointers or shared files.
    pub fn bits(self) -> isize {
        (1_i64 << 44
            | self.anchor as i64
            | (self.span as i64) << 16
            | (self.size as i64) << 32
            | (self.dock as i64) << 34
            | (self.priority as i64) << 37
            | (self.avoid as i64) << 39) as isize
    }
    pub fn from_bits(b: isize) -> Option<Self> {
        if b >> 40 != 16 {
            return None;
        }
        let p = Self {
            anchor: (b & 65535) as i32,
            span: ((b >> 16) & 65535) as i32,
            size: ((b >> 32) & 3) as u8,
            dock: ((b >> 34) & 7) as u8,
            priority: ((b >> 37) & 3) as u8,
            avoid: b & (1 << 39) != 0,
            ..Self::default()
        };
        (p.dock <= AUTO && p.priority <= SMALL).then_some(p)
    }
}
#[derive(Clone, Copy, Default)]
pub struct Request {
    pub prefs: Prefs,
    pub peer: Option<Prefs>,
    pub obstacles: [Option<Rect>; 6],
    pub edit: Option<(i32, bool)>, // requested left edge and snap
    pub app: usize,
}
#[cfg(test)]
impl From<i32> for Request {
    fn from(anchor: i32) -> Self {
        Self {
            app: role(),
            prefs: Prefs {
                anchor,
                priority: LOOK,
                ..Default::default()
            },
            ..Default::default()
        }
    }
}
type Gap = (i32, i32);
fn free(left: i32, right: i32, spans: &mut [Gap]) -> Vec<Gap> {
    spans.sort_unstable();
    let mut result = Vec::new();
    let mut l = left;
    for &(x, end) in spans.iter().chain([(right, right)].iter()) {
        if l < x.min(right) {
            result.push((l, x.min(right)))
        }
        l = l.max(end);
    }
    result
}
fn subtract(gaps: &[Gap], slot: Rect, margin: i32) -> Vec<Gap> {
    let mut free = Vec::new();
    for &(l, r) in gaps {
        if l < slot.l - margin {
            free.push((l, r.min(slot.l - margin)))
        }
        if r > slot.r + margin {
            free.push((l.max(slot.r + margin), r))
        }
    }
    free
}
struct Area {
    bar: Rect,
    dpi: i32,
    cluster: Gap,
}
impl Area {
    fn rect(&self, app: usize, size: u8) -> Rect {
        let width = [[208, 128, 76], [188, 98, 81]][app][size as usize - 1];
        let row = self.bar.h() < px(36, self.dpi) || size == 3;
        let scale = if row {
            self.dpi
        } else {
            taskbar::widget_dpi(self.bar.h(), self.dpi)
        };
        let h = px(if row { 24 } else { 42 }, scale);
        Rect::xywh(0, self.bar.t + (self.bar.h() - h) / 2, px(width, scale), h)
    }
    fn sizes(&self, p: Prefs) -> Vec<u8> {
        if p.size != 0 {
            vec![p.size]
        } else if p.priority == SMALL {
            vec![3]
        } else {
            vec![1, 2, 3]
        }
    }
    fn desired(&self, p: Prefs, w: i32) -> i32 {
        match p.dock {
            LEFT => self.bar.l,
            BEFORE => self.cluster.0 - w,
            AFTER => self.cluster.1,
            RIGHT => self.bar.r - w,
            FREE if p.span > 0 => {
                self.bar.l
                    + ((i64::from(p.anchor.min(p.span)) * i64::from(self.bar.w() - w)
                        + i64::from(p.span / 2))
                        / i64::from(p.span)) as i32
            }
            _ => self.bar.l + px(p.anchor, self.dpi),
        }
    }
    fn place(&self, mut rect: Rect, x: i32) -> Rect {
        rect.r = x + rect.w();
        rect.l = x;
        rect
    }
    fn single(
        &self,
        gaps: &[Gap],
        p: Prefs,
        app: usize,
        edit: Option<(i32, bool)>,
    ) -> Option<Rect> {
        let mut best = None;
        let mut rank = (i32::MAX, i32::MAX, i32::MAX);
        for size in self.sizes(p) {
            let rect = self.rect(app, size);
            let w = rect.w();
            let goal = edit.map_or_else(|| self.desired(p, w), |e| e.0);
            for &(l, r) in gaps {
                if r - l < w {
                    continue;
                }
                let mut x = goal.clamp(l, r - w);
                let distance = (goal - x).abs();
                if let Some((_, snap)) = edit {
                    // Refuse to jump over taskbar controls while dragging.
                    let radius = if snap { px(8, self.dpi) } else { 0 };
                    if distance > radius {
                        continue;
                    }
                    let edge = if (l - goal).abs() <= (r - w - goal).abs() {
                        l
                    } else {
                        r - w
                    };
                    if (edge - goal).abs() <= radius {
                        x = edge;
                    }
                } else if !p.avoid && p.dock == FREE && p.custom() && distance > 0 {
                    continue;
                }
                let d = if p.dock == AUTO && edit.is_none() {
                    -(r - l)
                } else {
                    distance
                };
                let key = if edit.is_some() || (p.priority != LOOK && p.custom()) {
                    (d, size as i32, x)
                } else {
                    (size as i32, d, x)
                };
                if key < rank {
                    rank = key;
                    best = Some(self.place(rect, x));
                }
            }
        }
        best
    }
    fn pair(&self, gaps: &[Gap], p: [Prefs; 2]) -> [Option<Rect>; 2] {
        let margin = px(6, self.dpi);
        let mut slots = [None; 2];
        if p.iter().all(|q| !q.custom()) {
            // Give both programs useful space before maximizing either. In a tie,
            // preserve the full performance layout and put the network widget first.
            let mut combos = Vec::new();
            for a in self.sizes(p[LINK]) {
                for b in self.sizes(p[SP]) {
                    let penalty = if p[LINK].priority == LOOK {
                        4 * a + b
                    } else if p[SP].priority == LOOK {
                        4 * b + a
                    } else {
                        a + b + u8::from(a == 3 || b == 3)
                    };
                    combos.push((penalty, b, a));
                }
            }
            combos.sort_unstable();
            for (_, b, a) in combos {
                let link = self.rect(LINK, a);
                let pulse = self.rect(SP, b);
                let total = link.w() + pulse.w() + margin;
                let together =
                    gaps.iter()
                        .filter(|&&(l, r)| r - l >= total)
                        .min_by_key(|&&(l, r)| {
                            if p.iter().any(|q| q.dock == AUTO) {
                                l - r
                            } else {
                                l
                            }
                        });
                if let Some(&(x, _)) = together {
                    return [
                        Some(self.place(link, x)),
                        Some(self.place(pulse, x + link.w() + margin)),
                    ];
                }
                // Independent free intervals can accommodate two large widgets too.
                for first in [LINK, SP] {
                    let other = 1 - first;
                    let exact = [Prefs { size: a, ..p[0] }, Prefs { size: b, ..p[1] }];
                    if let Some(f) = self.single(gaps, exact[first], first, None) {
                        let rest = subtract(gaps, f, margin);
                        if let Some(g) = self.single(&rest, exact[other], other, None) {
                            slots[first] = Some(f);
                            slots[other] = Some(g);
                            return slots;
                        }
                    }
                }
            }
        }
        // The same winner on both sides avoids moving each other back and forth.
        let first = if p[LINK].custom() && !p[SP].custom() {
            LINK
        } else {
            SP
        };
        let second = 1 - first;
        slots[first] = self.single(gaps, p[first], first, None);
        let rest = slots[first].map(|s| subtract(gaps, s, margin));
        slots[second] = self.single(rest.as_deref().unwrap_or(gaps), p[second], second, None);
        // A saved position may split a formerly wide gap. Before hiding a
        // neighbor, try a narrower automatic size at that same preferred edge.
        if slots[second].is_none() && p[first].size == 0 && p[first].priority == 0 {
            if let Some(full) = slots[first] {
                for size in [2, 3] {
                    let smaller = Prefs { size, ..p[first] };
                    if let Some(candidate) = self.single(gaps, smaller, first, None) {
                        let error = |s: Rect| (self.desired(p[first], s.w()) - s.l).abs();
                        if candidate.w() >= full.w() || error(candidate) > error(full) {
                            continue;
                        }
                        let remaining = subtract(gaps, candidate, margin);
                        if let Some(other) = self.single(&remaining, p[second], second, None) {
                            slots[first] = Some(candidate);
                            slots[second] = Some(other);
                            break;
                        }
                    }
                }
            }
        }
        slots
    }
}

pub fn solve(bar: Rect, dpi: i32, buttons: &[Rect], req: Request) -> Plan {
    let left = bar.l + px(8, dpi);
    let right = bar.r - px(150, dpi);
    let margin = px(7, dpi);
    let mut spans: Vec<_> = buttons
        .iter()
        .filter(|&&b| taskbar::on_bar(bar, b))
        .map(|r| (r.l.saturating_sub(margin), r.r.saturating_add(margin)))
        .collect();
    if spans.is_empty() {
        return Plan::default();
    }
    // Find the main group of application buttons, ignoring outer shell reserves.
    let groups = free(left, right, &mut spans);
    let middle = bar.l + bar.w() / 2;
    let (mut l, mut r) = (left, left);
    let mut cluster = (left, left);
    let mut score = 0;
    for &(x, y) in &spans {
        if x >= right || y <= left {
            continue;
        }
        if x > r + px(10, dpi) {
            l = x
        }
        r = r.max(y.min(right));
        let weight = (r - l)
            + if l <= middle && r > middle {
                bar.w()
            } else {
                0
            };
        if weight > score {
            score = weight;
            cluster = (l, r)
        }
    }
    let area = Area { bar, dpi, cluster };
    let mut gaps = groups;
    for s in req
        .obstacles
        .into_iter()
        .flatten()
        .filter(|&s| taskbar::on_bar(bar, s))
    {
        gaps = subtract(&gaps, s, px(6, dpi));
    }
    let gap = Some(gaps.iter().map(|(l, r)| r - l).max().unwrap_or(0));
    let slot = if let Some(peer) = req.peer {
        let mut prefs = [peer; 2];
        prefs[req.app] = req.prefs;
        area.pair(&gaps, prefs)[req.app]
    } else {
        area.single(&gaps, req.prefs, req.app, req.edit)
    };
    Plan { slot, gap }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair(w: i32, app: usize) -> Option<Rect> {
        let bar = Rect::xywh(0, 0, 1200, 48);
        let items = [Rect::xywh(0, 0, 93, 48), Rect::xywh(107 + w, 0, 900, 48)];
        solve(
            bar,
            96,
            &items,
            Request {
                app,
                peer: Some(Prefs::default()),
                ..Default::default()
            },
        )
        .slot
    }
    #[test]
    fn both_processes_agree_at_breakpoints() {
        for (width, left, right) in [
            (402, 208, 188),
            (330, 128, 188),
            (232, 128, 98),
            (163, 76, 81),
        ] {
            let a = pair(width, LINK).unwrap();
            let b = pair(width, SP).unwrap();
            assert_eq!((a.w(), b.w(), b.l - a.r), (left, right, 6));
        }
        assert!(pair(162, LINK).is_none());
        assert_eq!(pair(162, SP).unwrap().w(), 98);
    }
    #[test]
    fn custom_offset_survives_resolution_change_and_temporary_obstacles() {
        let mut p = Prefs::default();
        p.remember(Rect::xywh(0, 0, 1188, 48), Rect::xywh(500, 3, 188, 42));
        let bar = Rect::xywh(0, 0, 2188, 48);
        let req = Request {
            app: SP,
            prefs: p,
            ..Default::default()
        };
        let buttons = [Rect::xywh(0, 0, 100, 48)];
        let r = solve(bar, 96, &buttons, req).slot.unwrap();
        assert_eq!(r.l, 1000);
        let blocked = [buttons[0], Rect::xywh(960, 0, 300, 48)];
        assert_ne!(solve(bar, 96, &blocked, req).slot.unwrap(), r);
        assert!(solve(
            bar,
            96,
            &blocked,
            Request {
                prefs: Prefs { avoid: false, ..p },
                ..req
            }
        )
        .slot
        .is_none());
        assert_eq!(solve(bar, 96, &buttons, req).slot, Some(r));
    }
    #[test]
    fn drag_controls_snap_size_and_priority() {
        let bar = Rect::xywh(0, 0, 1280, 48);
        let controls = [Rect::xywh(0, 0, 93, 48), Rect::xywh(222, 0, 378, 48)];
        let mut req = Request {
            app: SP,
            edit: Some((107, true)),
            ..Default::default()
        };
        let at = |req| solve(bar, 96, &controls, req).slot;
        let r = at(req).unwrap();
        assert_eq!((r.l, r.w()), (100, 98));
        req.edit = Some((107, false));
        assert_eq!(at(req).unwrap().l, 107);
        req.edit = Some((350, true));
        assert!(at(req).is_none());
        req.prefs.remember(bar, r);
        req.edit = None;
        assert_eq!(at(req), Some(r));
        req.prefs.priority = LOOK;
        assert_eq!(at(req).unwrap().w(), 188);
        req.prefs.priority = SMALL;
        assert_eq!(at(req).unwrap().w(), 81);
        req.prefs.size = 2;
        req.prefs.dock = RIGHT;
        assert_eq!(at(req).unwrap().r, 1130);
        req.prefs.dock = BEFORE;
        assert_eq!(at(req).unwrap().r, 215);
        req.prefs.dock = AFTER;
        assert_eq!(at(req).unwrap().l, 607);
    }
    #[test]
    fn size_and_dock_modes_fit_on_short_and_scaled_bars() {
        for dpi in [96, 120, 144, 168, 192] {
            for height in [24, 32, 36, 40, 48] {
                let bar = Rect::xywh(0, 0, px(1920, dpi), px(height, dpi));
                let buttons = [
                    Rect::xywh(0, 0, px(80, dpi), bar.h()),
                    Rect::xywh(px(660, dpi), 0, px(460, dpi), bar.h()),
                    Rect::xywh(px(1550, dpi), 0, px(370, dpi), bar.h()),
                ];
                for dock in [FREE, LEFT, BEFORE, AFTER, RIGHT, AUTO] {
                    for size in 0..=3 {
                        let prefs = Prefs {
                            dock,
                            size,
                            ..Default::default()
                        };
                        let at = |app| {
                            solve(
                                bar,
                                dpi,
                                &buttons,
                                Request {
                                    prefs,
                                    peer: Some(prefs),
                                    app,
                                    ..Default::default()
                                },
                            )
                            .slot
                            .unwrap()
                        };
                        let a = at(LINK);
                        let b = at(SP);
                        assert!(a.r + px(6, dpi) <= b.l || b.r + px(6, dpi) <= a.l);
                        for slot in [a, b] {
                            assert!(taskbar::in_bar(bar, slot));
                            assert!(buttons.iter().all(|r| slot.l >= r.r || slot.r <= r.l));
                        }
                        let own = at(role());
                        assert_eq!(
                            taskbar::widget_width(own, dpi),
                            match size {
                                2 => taskbar::SLIM,
                                3 => taskbar::MINI,
                                _ => taskbar::FULL,
                            }
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn nearby_gap_can_take_priority_over_a_larger_distant_gap() {
        let bar = Rect::xywh(0, 0, 1920, 48);
        let buttons = [
            Rect::xywh(0, 0, 80, 48),
            Rect::xywh(660, 0, 460, 48),
            Rect::xywh(1530, 0, 390, 48),
        ];
        let prefs = Prefs {
            dock: AFTER,
            ..Default::default()
        };
        let link = |priority| {
            solve(
                bar,
                96,
                &buttons,
                Request {
                    app: LINK,
                    prefs: Prefs { priority, ..prefs },
                    peer: Some(prefs),
                    ..Default::default()
                },
            )
            .slot
            .unwrap()
        };
        // 396 px after the buttons. The full pair needs 402 px.
        assert_eq!((link(0).l, link(0).w()), (1321, 128));
        assert_eq!(link(LOOK).w(), 208);
        assert!(link(LOOK).r < 660);
    }
    #[test]
    fn manual_location_can_shrink_to_make_room_but_fixed_size_wins() {
        let bar = Rect::xywh(0, 0, 1200, 48);
        let buttons = [Rect::xywh(0, 0, 93, 48), Rect::xywh(339, 0, 900, 48)];
        let mut pulse = Prefs::default();
        pulse.remember(bar, Rect::xywh(100, 3, 188, 42));
        let at = |p| {
            solve(
                bar,
                96,
                &buttons,
                Request {
                    app: LINK,
                    peer: Some(p),
                    ..Default::default()
                },
            )
            .slot
        };
        assert!(at(pulse).is_some());
        assert!(at(Prefs { size: 1, ..pulse }).is_none());
    }
    #[test]
    fn settings_and_window_hints() {
        let p = Prefs {
            anchor: 457,
            span: 1552,
            priority: LOOK,
            avoid: false,
            dock: RIGHT,
            size: 3,
            ..Default::default()
        };
        assert_eq!(Prefs::parse(&p.encode()), p);
        assert_eq!(Prefs::from_bits(p.bits()), Some(p));
        assert_eq!(Prefs::from_bits(-1), None);
        assert_eq!(
            Prefs::parse("widget_size=44\ndock=66\nanchor=no\n"),
            Prefs::default()
        );
        assert_eq!(Prefs::parse("anchor=511\n").anchor, 511);
        let mut q = p;
        q.locked = false;
        q.snap = false;
        assert_eq!(Prefs::parse(&q.encode()), q);
    }
}

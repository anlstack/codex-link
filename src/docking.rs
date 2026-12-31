//! Windows front end for taskbar placement. Only access our own properties and
//! the public window geometry of the other widget. Never move a peer directly.
use crate::{
    i18n::tr,
    placement::{self, Prefs, Request},
    taskbar,
    win::*,
};
use std::ptr::null;

pub const FIRST: i32 = 40000;
pub const LAST: i32 = 40035;
pub const ADJUST: i32 = 40030;
pub const RESET: i32 = 40034;
pub const PULSE: &str = "SystemPulse.Widget.v5";
pub const CODEX: &str = "CodexLink.Network.Monitor.v3";
const PROPERTY: &str = "TaskbarWidgets.Placement.v1";
#[link(name = "user32")]
extern "system" {
    fn GetPropW(h: H, key: *const u16) -> H;
    fn SetPropW(h: H, key: *const u16, data: H) -> i32;
    fn RemovePropW(h: H, key: *const u16) -> H;
}

pub fn forget(h: H) {
    if h != 0 {
        unsafe {
            RemovePropW(h, wide(PROPERTY).as_ptr());
        }
    }
}

#[derive(Clone, Copy)]
pub struct Drag {
    pub offset: i32,
    pub down: bool,
    pub x: i32,
    pub valid: Option<Rect>,
    pub moved: bool,
    pub original: Rect,
}
impl Drag {
    pub fn new(slot: Rect, start: Option<Point>) -> Self {
        Self {
            offset: start.map_or(0, |p| p.x - slot.l),
            down: start.is_some(),
            x: slot.l,
            valid: Some(slot),
            moved: false,
            original: slot,
        }
    }
    pub fn step(&mut self, delta: i32, bar: Rect) {
        self.x = (self.x + delta).clamp(bar.l, bar.r - 1);
        self.moved = true;
    }
    pub fn update(&mut self, bar: Rect, dpi: i32, snap: bool) -> (i32, bool) {
        if self.down {
            let p = cursor();
            self.x = p.x - self.offset;
            self.moved |= self.x != self.original.l;
            if p.y < bar.t - px(16, dpi) || p.y > bar.b + px(16, dpi) {
                return (-100000, false);
            }
        }
        (
            self.x,
            self.down && self.moved && snap && unsafe { GetAsyncKeyState(16) } >= 0,
        )
    }
    pub fn preview(&mut self, slot: Option<Rect>, dpi: i32, prefs: Prefs) -> u8 {
        self.valid = slot;
        match slot {
            None => 4,
            Some(_) if !self.moved => 1,
            Some(r) if prefs.size == 0 && taskbar::widget_width(r, dpi) < taskbar::FULL => 3,
            _ => 2,
        }
    }
}

pub struct Neighbors {
    pub request: Request,
    pub frozen: bool,
    pub actual: Option<Rect>,
}
fn visible_slot(h: H, bar: Rect) -> Option<Rect> {
    if h == 0 || unsafe { IsWindowVisible(h) } == 0 {
        return None;
    }
    let s = rect(h);
    taskbar::on_bar(bar, s).then_some(s)
}
pub fn neighbors(
    h: H,
    enabled: bool,
    bar: Rect,
    prefs: Prefs,
    edit: Option<(i32, bool)>,
) -> Neighbors {
    let app = placement::role();
    let mut request = Request {
        prefs,
        edit,
        app,
        ..Default::default()
    };
    let key = wide(PROPERTY);
    let mut frozen = false;
    let mut actual = None;
    unsafe {
        let state = if !enabled {
            0
        } else if edit.is_some() {
            -1
        } else {
            prefs.bits()
        };
        if h != 0 && GetPropW(h, key.as_ptr()) != state {
            if state == 0 {
                forget(h)
            } else {
                SetPropW(h, key.as_ptr(), state);
            }
        }
        if enabled {
            let other = if app == placement::SP { CODEX } else { PULSE };
            let peer = FindWindowW(wide(other).as_ptr(), null());
            if peer != 0 {
                actual = visible_slot(peer, bar);
                let value = GetPropW(peer, key.as_ptr());
                frozen = value == -1;
                if edit.is_none() {
                    request.peer = Prefs::from_bits(value);
                }
                if request.peer.is_none() {
                    request.obstacles[0] = actual;
                }
            }
            // Older versions do not participate in the joint planner.
            for (i, class) in [
                "SystemPulse.Widget.v1",
                "SystemPulse.Widget.v3",
                "SystemPulse.Widget.v4",
                "CodexLink.Network.Monitor.v1",
                "CodexLink.Network.Monitor.v2",
            ]
            .iter()
            .enumerate()
            {
                let old = FindWindowW(wide(class).as_ptr(), null());
                request.obstacles[i + 1] = visible_slot(old, bar);
            }
        }
    }
    Neighbors {
        request,
        frozen,
        actual,
    }
}
pub fn separate(a: Rect, b: Rect) -> bool {
    a.r <= b.l || b.r <= a.l || a.b <= b.t || b.b <= a.t
}

pub fn apply(p: &mut Prefs, id: i32) {
    match id {
        40000..=40003 => p.size = (id - 40000) as u8,
        40010..=40015 => p.dock = (id - 40010) as u8,
        40020..=40022 => p.priority = (id - 40020) as u8,
        40031 => p.locked = !p.locked,
        40032 => p.snap = !p.snap,
        40033 => p.avoid = !p.avoid,
        RESET => *p = Default::default(),
        _ => {}
    }
}
unsafe fn item(h: H, id: i32, checked: bool, label: &str) {
    AppendMenuW(
        h,
        if checked { 8 } else { 0 },
        id as usize,
        wide(label).as_ptr(),
    );
}
unsafe fn choices(h: H, title: &str, base: i32, index: u8, labels: &[&str]) {
    let menu = CreatePopupMenu();
    for (i, text) in labels.iter().enumerate() {
        item(menu, base + i as i32, index as usize == i, text)
    }
    AppendMenuW(h, 0x10, menu as usize, wide(title).as_ptr());
}
pub unsafe fn append(h: H, p: Prefs) {
    choices(
        h,
        tr("显示尺寸", "Widget size"),
        40000,
        p.size,
        &[
            tr("自动适配", "Automatic"),
            tr("完整", "Full"),
            tr("紧凑", "Compact"),
            tr("极简", "Minimal"),
        ],
    );
    let menu = CreatePopupMenu();
    for (i, name) in [
        tr("自由定位", "Free placement"),
        tr("左侧停靠", "Left edge"),
        tr("应用图标左侧", "Before app buttons"),
        tr("应用图标右侧", "After app buttons"),
        tr("通知区域左侧", "Before notification area"),
        tr("自动寻找空位", "Largest free space"),
    ]
    .iter()
    .enumerate()
    {
        item(menu, 40010 + i as i32, p.dock as usize == i, name);
    }
    AppendMenuW(menu, 0x800, 0, null());
    choices(
        menu,
        tr("布局优先级", "Layout priority"),
        40020,
        p.priority,
        &[
            tr("保持当前位置", "Keep position"),
            tr("保持完整外观", "Keep full size"),
            tr("节省任务栏空间", "Save space"),
        ],
    );
    item(
        menu,
        40031,
        p.locked,
        tr("锁定位置（Ctrl 可拖动）", "Lock position (Ctrl to drag)"),
    );
    item(menu, 40032, p.snap, tr("自动磁吸", "Snap to edges"));
    item(
        menu,
        40033,
        p.avoid,
        tr("自动避让", "Move around obstacles"),
    );
    AppendMenuW(menu, 0x800, 0, null());
    item(menu, RESET, false, tr("恢复默认布局", "Reset layout"));
    AppendMenuW(
        h,
        0x10,
        menu as usize,
        wide(tr("任务栏位置", "Taskbar position")).as_ptr(),
    );
    item(
        h,
        ADJUST,
        false,
        tr(
            "调整位置…    Ctrl + 拖动",
            "Adjust position…    Ctrl + drag",
        ),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_preview_and_switches_are_independent() {
        let mut p = Prefs::default();
        apply(&mut p, 40031);
        apply(&mut p, 40032);
        apply(&mut p, 40033);
        assert!(!p.locked && !p.snap && !p.avoid);
        apply(&mut p, 40002);
        apply(&mut p, 40014);
        apply(&mut p, 40021);
        assert_eq!(
            (p.size, p.dock, p.priority),
            (2, placement::RIGHT, placement::LOOK)
        );
        apply(&mut p, RESET);
        assert_eq!(p, Prefs::default());
        let r = Rect::xywh(40, 0, taskbar::SLIM, 42);
        let mut d = Drag::new(r, None);
        assert_eq!(d.preview(Some(r), 96, p), 1);
        d.step(1, Rect::xywh(0, 0, 1920, 48));
        assert_eq!(d.x, 41);
        assert_eq!(d.preview(Some(r), 96, p), 3);
        assert_eq!(d.preview(None, 96, p), 4);
        assert!(d.valid.is_none());
    }
}

use crate::i18n::{label as localized, tr, tr_format};
#[cfg(test)]
use crate::quality::Sample;
use crate::{
    appearance::{Appearance, Style},
    dialog::Outcome,
    journal::Report,
    providers::{Comparison, Monitor, Provider, ALL},
    quality::{elapsed_label, Level},
    taskbar,
    win::*,
};
use std::ptr::null_mut;
#[cfg(test)]
use std::time::{Duration, Instant};

pub const KEY: Color = 0x010203;
pub const WIDTH: i32 = 368;
pub const HEIGHT: i32 = 556;
pub const REFRESH: i32 = 1;
pub const VERIFY: i32 = 2;
pub const CLOSE: i32 = 3;
pub const LOG_DIR: i32 = 8;
pub const LOG_TODAY: i32 = 9;
pub const COMPARE: i32 = 100;
pub const BACK: i32 = 101;
pub const TARGET_MENU: i32 = 102;
pub const TAB: i32 = 110;
pub fn target(id: i32) -> Option<Provider> {
    ALL.get(id.checked_sub(TAB)? as usize).copied()
}
fn tab_rect(i: usize) -> Rect {
    Rect::xywh(20 + i as i32 * 110, 49, 108, 30)
}

pub const BUTTONS: [(i32, Rect); 5] = [
    (
        REFRESH,
        Rect {
            l: 20,
            t: 441,
            r: 178,
            b: 479,
        },
    ),
    (
        VERIFY,
        Rect {
            l: 189,
            t: 441,
            r: 348,
            b: 479,
        },
    ),
    (
        CLOSE,
        Rect {
            l: 312,
            t: 9,
            r: 354,
            b: 45,
        },
    ),
    (
        LOG_DIR,
        Rect {
            l: 225,
            t: 515,
            r: 352,
            b: 550,
        },
    ),
    (
        COMPARE,
        Rect {
            l: 197,
            t: 10,
            r: 308,
            b: 44,
        },
    ),
];

pub fn hit(p: Point, comparing: bool) -> i32 {
    if !comparing {
        for i in 0..ALL.len() {
            if tab_rect(i).contains(p) {
                return TAB + i as i32;
            }
        }
    }
    for (id, r) in BUTTONS {
        if r.contains(p) {
            return if comparing {
                match id {
                    REFRESH => COMPARE,
                    VERIFY => BACK,
                    CLOSE => CLOSE,
                    _ => 0,
                }
            } else {
                id
            };
        }
    }
    0
}

#[derive(Default)]
pub struct View {
    pub edit: u8,
    pub report: Report,
    pub location: crate::geo::Lookup,
    pub monitors: [Monitor; ALL.len()],
    pub comparison: Option<Comparison>,
    pub dark: bool,
    pub appearance: Appearance,
    pub hover: i32,
}
impl View {
    pub fn active(&self) -> &Monitor {
        &self.monitors[self.appearance.provider.index()]
    }
    pub fn active_mut(&mut self) -> &mut Monitor {
        &mut self.monitors[self.appearance.provider.index()]
    }
    fn widget_label(&self) -> &'static str {
        self.appearance.provider.name()
    }

    fn title(&self, quality: &'static str) -> &'static str {
        if self.appearance.interval.period().is_none()
            && self.active().history.0.is_empty()
            && !self.active().probing
        {
            "等待手动检测"
        } else {
            quality
        }
    }
    fn network_row(&self) -> (&'static str, String) {
        if self.appearance.vpn
            && self.report.ready
            && !matches!(self.report.link.service, "" | "未安装")
        {
            ("GlobalProtect", self.report.vpn())
        } else {
            (
                tr("自动检测", "Auto checks"),
                self.appearance.interval.label().into(),
            )
        }
    }
    pub fn latest(&self) -> String {
        match self.active().history.0.back() {
            Some(s) if s.success() => format!("{} ms", s.ms),
            Some(s) if s.result.is_ok() => s.display_reason(),
            _ => "—".into(),
        }
    }
    pub fn rate(&self) -> String {
        self.active()
            .history
            .summary()
            .rate
            .map_or_else(|| "—".into(), |v| format!("{v}%"))
    }
    fn widget_latency(&self) -> (String, &'static str) {
        let Some(s) = self.active().history.0.back().filter(|s| s.success()) else {
            return ("--".into(), "");
        };
        match s.ms {
            0..=9999 => (s.ms.to_string(), "ms"),
            10000..=99949 => (format!("{:.1}", s.ms as f64 / 1000.), "s"),
            _ => (">99".into(), "s"),
        }
    }
    pub fn dialogue_text(&self) -> String {
        if self.active().verifying {
            return tr("正在等待回复…", "Waiting for reply…").into();
        }
        self.active().dialogue.map_or_else(
            || tr("尚未验证", "Not verified").into(),
            |(status, _, _)| localized(status.label()).into(),
        )
    }
    pub fn tip(&self) -> String {
        let last = self
            .active()
            .dialogue
            .map(|(_, _, t)| format!(" · {}", elapsed_label(t)))
            .unwrap_or_default();
        let mut tip = tr_format!(
            "{} 网络 · {}\n最近 {}  ·  成功率 {}\n对话 · {}{}",
            "{} · {}\nLatest {}  ·  Success {}\nChat · {}{}",
            self.widget_label(),
            localized(self.title(self.active().history.summary().title)),
            self.latest(),
            self.rate(),
            self.dialogue_text(),
            last
        );
        if self.appearance.geo {
            tip.push_str(tr("\n出口 · IP.SB  ", "\nExit · IP.SB  "));
            tip.push_str(&self.location.detail());
        }
        tip
    }
}
const fn rgb(hex: u32) -> Color {
    ((hex & 255) << 16) | (hex & 0xff00) | ((hex >> 16) & 255)
}
pub fn accent(level: Level, dark: bool) -> Color {
    rgb(match (level, dark) {
        (Level::Good, false) => 0x008461,
        (Level::Good, true) => 0x58DEB1,
        (Level::Fair, false) => 0xAF7900,
        (Level::Fair, true) => 0xF5CD63,
        (Level::Poor, false) => 0xCA5907,
        (Level::Poor, true) => 0xFFA35E,
        (Level::Down, false) => 0xD43542,
        (Level::Down, true) => 0xFF8186,
        (Level::Waiting, false) => 0x49749D,
        (Level::Waiting, true) => 0x9CC6F6,
    })
}

struct Canvas {
    dc: H,
    dpi: i32,
    panel: bool,
    dark: bool,
    ink: Color,
    dim: Color,
    bg: Color,
    hair: Color,
    pale: Color,
}
impl Canvas {
    fn new(dc: H, dpi: i32, panel: bool, v: &View) -> Self {
        let dark = v.appearance.dark(v.dark);
        let [ink, dim, bg, hair, pale] = match (panel, dark) {
            (true, true) => [0xF0F5FB, 0xAFBBCC, 0x20242A, 0x414953, 0x292F38],
            (true, false) => [0x132238, 0x57687D, 0xFFFFFF, 0xD7DFE8, 0xF1F6FA],
            (false, true) => [0xF5F6F9, 0xBEC6D1, 0x222630, 0x414858, 0x303743],
            (false, false) => [0x191E2B, 0x505A6D, 0xF9FBFF, 0xD5DDE9, 0xEBF1FA],
        };
        Self {
            dc,
            dpi,
            panel,
            dark,
            ink: rgb(ink),
            dim: rgb(dim),
            bg: rgb(bg),
            hair: rgb(hair),
            pale: rgb(pale),
        }
    }
    fn p(&self, x: i32) -> i32 {
        px(x, self.dpi)
    }
    fn shape(&self, xywh: (i32, i32, i32, i32), radius: i32, fill: Color, edge: Color) {
        let (x, y, w, h) = xywh;
        let (l, t, r, b) = (self.p(x), self.p(y), self.p(x + w), self.p(y + h));
        unsafe {
            let pen = CreatePen(0, 1, edge);
            let brush = CreateSolidBrush(fill);
            let oldpen = SelectObject(self.dc, pen);
            let oldbrush = SelectObject(self.dc, brush);
            if radius < 0 {
                Ellipse(self.dc, l, t, r, b);
            } else {
                let rad = self.p(radius * 2);
                RoundRect(self.dc, l, t, r, b, rad, rad);
            }
            SelectObject(self.dc, oldbrush);
            SelectObject(self.dc, oldpen);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }
    fn line(&self, from: (i32, i32), to: (i32, i32), width: i32, color: Color) {
        unsafe {
            let pen = CreatePen(0, self.p(width), color);
            let old = SelectObject(self.dc, pen);
            MoveToEx(self.dc, self.p(from.0), self.p(from.1), null_mut());
            LineTo(self.dc, self.p(to.0), self.p(to.1));
            SelectObject(self.dc, old);
            DeleteObject(pen);
        }
    }
    fn text(&self, xywh: (i32, i32, i32, i32), style: (i32, i32, Color, u32), s: &str) {
        let (x, y, w, h) = xywh;
        let (size, weight, color, align) = style;
        let mut r = Rect {
            l: self.p(x),
            t: self.p(y),
            r: self.p(x + w),
            b: self.p(y + h),
        };
        let face = wide(if crate::i18n::english() || (!self.panel && s.is_ascii()) {
            "Segoe UI"
        } else {
            "Microsoft YaHei UI"
        });
        let text = wide(s);
        let mut height = self.p(size);
        unsafe {
            SetTextColor(self.dc, color);
            loop {
                let font = CreateFontW(
                    -height,
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    1,
                    0,
                    0,
                    5,
                    0,
                    face.as_ptr(),
                );
                let old = SelectObject(self.dc, font);
                // GDI rounds individual glyphs at fractional DPI. Fit the actual run.
                if !self.panel || crate::i18n::english() {
                    let mut bounds = Rect::default();
                    DrawTextW(
                        self.dc,
                        text.as_ptr(),
                        -1,
                        &mut bounds,
                        0x20 | 0x400 | 0x800,
                    );
                    if bounds.w() > r.w() && height > self.p(9) {
                        SelectObject(self.dc, old);
                        DeleteObject(font);
                        height -= 1;
                        continue;
                    }
                    #[cfg(test)]
                    assert!(
                        self.panel || (bounds.w() > 0 && bounds.w() <= r.w()),
                        "{s} at {} DPI needs {} px, available {} px",
                        self.dpi,
                        bounds.w(),
                        r.w()
                    );
                }
                DrawTextW(
                    self.dc,
                    text.as_ptr(),
                    -1,
                    &mut r,
                    0x20 | 4 | 0x800 | 0x8000 | align,
                );
                SelectObject(self.dc, old);
                DeleteObject(font);
                break;
            }
        }
    }
    fn chart(&self, area: (i32, i32, i32, i32), view: &View, color: Color, mini: bool) {
        let (x, y, w, h) = area;
        let data = &view.active().history.0;
        let count = data.len();
        if !mini {
            for i in [0, 1, 2] {
                self.line((x, y + h * i / 2), (x + w, y + h * i / 2), 1, self.hair);
            }
        }
        let max = data
            .iter()
            .filter(|s| s.success())
            .map(|s| s.ms)
            .max()
            .unwrap_or(0)
            .max(if mini { 450 } else { 900 });
        let mut prev = None;
        for (i, s) in data.iter().enumerate() {
            let xx = x + w - ((count - 1 - i) as i32 * w) / ((count.max(20) - 1) as i32);
            if !s.success() {
                let red = accent(Level::Down, self.dark);
                self.line((xx, y + h - 5), (xx, y + h + 1), 2, red);
                prev = None;
                continue;
            }
            let yy = y + h - ((s.ms as u64 * h as u64) / max as u64) as i32;
            if let Some(a) = prev {
                self.line(a, (xx, yy), 2, color);
            }
            if prev.is_none() || i + 1 == count {
                self.shape((xx - 2, yy - 2, 5, 5), -1, color, color);
            }
            prev = Some((xx, yy));
        }
    }
    fn row(&self, w: i32, v: &View) {
        let h = taskbar::ROW;
        self.shape((0, 0, w, h), 6, self.bg, self.hair);
        let q = v.active().history.summary();
        let col = accent(q.level, self.dark);
        let (digits, unit) = v.widget_latency();
        let latency = format!("{digits}{unit}");
        self.shape((6, 8, 8, 8), -1, col, col);
        let start = if w == taskbar::FULL {
            self.text((17, 0, 52, h), (13, 600, self.ink, 1), v.widget_label());
            if v.appearance.geo {
                self.text(
                    (69, 0, 21, h),
                    (11, 600, self.dim, 1),
                    v.location.short(true),
                );
                90
            } else {
                70
            }
        } else {
            self.text(
                (15, 0, 19, h),
                (11, 600, self.ink, 1),
                v.appearance.provider.short(),
            );
            if w != taskbar::MINI && v.appearance.geo {
                self.text(
                    (34, 0, 20, h),
                    (11, 600, self.dim, 1),
                    v.location.short(true),
                );
                54
            } else {
                34
            }
        };
        if w == taskbar::MINI {
            self.text(
                (start, 0, w - start - 3, h),
                (14, 700, self.ink, 1),
                &latency,
            );
        } else {
            let split = w - if w == taskbar::FULL { 58 } else { 35 };
            self.text(
                (start, 0, split - start - 2, h),
                (14, 700, self.ink, 1),
                &latency,
            );
            self.line((split, 4), (split, h - 4), 1, self.hair);
            self.text(
                (split + 1, 0, w - split - 3, h),
                (13, 600, self.ink, 1),
                &v.rate(),
            );
        }
    }

    fn widget(&self, w: i32, v: &View) {
        let q = v.active().history.summary();
        let slim = w == taskbar::SLIM;
        let col = accent(q.level, self.dark);
        let status = match q.level {
            Level::Good | Level::Waiting => self.ink,
            _ => col,
        };
        let short = match v.title(q.title) {
            "等待手动检测" => tr("手动", "Idle"),
            "连接中断" => tr("断开", "Down"),
            "连接异常" => tr("异常", "Error"),
            "访问受限" => tr("受限", "Limit"),
            "服务异常" => tr("故障", "Error"),
            "检测中" => tr("检测中", "Wait"),
            "不稳定" => tr("不稳定", "Poor"),
            "待确认" => tr("待确认", "N/A"),
            "可达" => tr("可达", "OK"),
            title => localized(title),
        };
        let (digits, unit) = v.widget_latency();
        let latency = if unit.is_empty() || slim {
            format!("{digits}{unit}")
        } else {
            format!("{digits} {unit}")
        };
        let rate = q.rate.map_or_else(|| "--".into(), |r| format!("{r}%"));
        self.shape((0, 0, w, taskbar::HEIGHT), 7, self.bg, self.hair);
        match v.appearance.style {
            Style::Dashboard => {
                let (split, x, size) = if slim { (68, 5, 11) } else { (133, 9, 15) };
                self.line((split, 6), (split, 36), 1, self.hair);
                self.line((x, 21), (split - x, 21), 1, self.hair);
                self.metric_icons(x);
                for (y, label, value) in [
                    (0, tr("延迟", "Latency"), latency),
                    (21, tr("成功率", "Success"), rate),
                ] {
                    if !slim {
                        self.text(
                            (27, y, if crate::i18n::english() { 43 } else { 39 }, 21),
                            (12, 600, self.dim, 0),
                            label,
                        );
                    }
                    let start = if slim {
                        20
                    } else if crate::i18n::english() {
                        70
                    } else if y == 0 {
                        55
                    } else {
                        66
                    };
                    self.text(
                        (start, y, split - x - start, 21),
                        (size, 700, self.ink, 2),
                        &value,
                    );
                }
                let dot = split + (w - split - 55) / 2;
                self.shape((dot, 7, 8, 8), -1, col, col);
                self.text(
                    (dot + 11, 0, w - dot - 13, 21),
                    (12, 600, self.ink, 0),
                    v.widget_label(),
                );
                if v.appearance.geo {
                    let state = format!("{} {}", v.location.short(true), short);
                    self.text(
                        (split + 1, 19, w - split - 2, 21),
                        (if slim { 11 } else { 13 }, 700, status, 1),
                        &state,
                    );
                } else {
                    self.text(
                        (split, 18, w - split, 22),
                        (if slim { 15 } else { 17 }, 700, status, 1),
                        short,
                    );
                }
            }
            Style::Large => {
                let split = if slim { 66 } else { 97 };
                self.large_latency(split, slim, &digits, unit);
                self.line((split, 6), (split, 36), 1, self.hair);
                if slim {
                    self.shape((72, 7, 8, 8), -1, col, col);
                    self.text((82, 0, 44, 21), (12, 700, self.ink, 1), v.widget_label());
                    if v.appearance.geo {
                        self.text(
                            (68, 19, 20, 22),
                            (11, 600, self.dim, 1),
                            v.location.short(true),
                        );
                        self.text((89, 19, 35, 22), (13, 700, self.ink, 2), &rate);
                    } else {
                        self.text((67, 19, 59, 22), (15, 700, self.ink, 1), &rate);
                    }
                } else {
                    self.shape((105, 7, 8, 8), -1, col, col);
                    self.text((116, 0, 46, 21), (12, 600, self.ink, 0), v.widget_label());
                    self.text((163, 0, 39, 21), (13, 700, status, 2), short);
                    self.text(
                        (106, 20, 42, 21),
                        (13, 500, self.dim, 0),
                        if v.appearance.geo {
                            v.location.short(true)
                        } else {
                            tr("成功率", "Success")
                        },
                    );
                    self.text((150, 19, 50, 22), (16, 700, self.ink, 2), &rate);
                }
            }
            Style::Trend => {
                if slim {
                    self.shape((5, 7, 7, 7), -1, col, col);
                    self.text(
                        (15, 0, 34, 21),
                        (11, 700, self.ink, 0),
                        v.appearance.provider.short(),
                    );
                    self.text((50, 0, 39, 21), (11, 700, self.ink, 2), &latency);
                    self.text((94, 0, 29, 21), (11, 700, self.ink, 2), &rate);
                } else {
                    self.shape((9, 7, 8, 8), -1, col, col);
                    self.text((21, 0, 47, 21), (12, 600, self.ink, 0), v.widget_label());
                    self.text((68, 0, 34, 21), (12, 700, status, 0), short);
                    self.text((103, 0, 53, 21), (14, 700, self.ink, 2), &latency);
                    self.text((162, 0, 38, 21), (14, 700, self.ink, 2), &rate);
                }
                let start = if v.appearance.geo {
                    self.text(
                        (5, 19, 20, 20),
                        (11, 600, self.dim, 1),
                        v.location.short(true),
                    );
                    30
                } else {
                    10
                };
                if v.active().history.0.len() < 2 {
                    self.text(
                        (start, 19, w - start - 10, 20),
                        (11, 400, self.dim, 1),
                        tr("采样中", "Waiting"),
                    );
                } else {
                    self.chart((start, 24, w - start - 10, 11), v, col, true);
                }
            }
        }
    }
    fn metric_icons(&self, x: i32) {
        self.shape((x, 5, 13, 13), -1, self.bg, self.dim);
        self.line((x + 4, 3), (x + 9, 3), 1, self.dim);
        self.line((x + 6, 7), (x + 6, 11), 1, self.dim);
        self.line((x + 6, 11), (x + 10, 13), 1, self.dim);
        self.shape((x, 25, 13, 13), -1, self.bg, self.dim);
        self.line((x + 3, 31), (x + 5, 33), 1, self.dim);
        self.line((x + 5, 33), (x + 10, 28), 1, self.dim);
    }
    fn large_latency(&self, split: i32, slim: bool, digits: &str, unit: &str) {
        let size = match (slim, digits.len() >= 4) {
            (false, false) => 30,
            (false, true) => 26,
            (true, false) => 21,
            (true, true) => 17,
        };
        if unit.is_empty() {
            self.text((0, 0, split, 40), (size, 700, self.dim, 1), digits);
            return;
        }
        let small = if slim { 10 } else { 13 };
        let suffix = if unit == "ms" {
            small * 3 / 2
        } else {
            small / 2
        };
        let end = (split + digits.len() as i32 * size * 57 / 100 - suffix - 3) / 2;
        self.text((1, 0, end - 1, 40), (size, 700, self.ink, 2), digits);
        let y = (size - small) / 3;
        self.text(
            (end + 3, y, split - end - 4, 40),
            (small, 600, self.dim, 0),
            unit,
        );
    }
    fn panel(&self, v: &View) {
        let q = v.active().history.summary();
        let col = accent(q.level, self.dark);
        self.shape((0, 0, WIDTH, HEIGHT), 14, self.bg, self.hair);
        let blue = rgb(if self.dark { 0x8ABFFF } else { 0x0964C4 });
        self.line((20, 27), (25, 27), 2, blue);
        self.line((25, 27), (29, 18), 2, blue);
        self.line((29, 18), (34, 33), 2, blue);
        self.line((34, 33), (38, 24), 2, blue);
        self.line((38, 24), (44, 24), 2, blue);
        self.text(
            (52, 10, 142, 34),
            (15, 600, self.ink, 0),
            tr("AI 连接助手", "AI Link Check"),
        );
        if v.hover == CLOSE {
            self.shape((316, 12, 34, 30), 6, self.pale, self.pale);
        }
        self.text((312, 9, 42, 36), (21, 400, self.dim, 1), "×");
        if let Some(batch) = &v.comparison {
            self.comparison(v, batch, blue);
            return;
        }
        if v.hover == COMPARE {
            self.shape((197, 10, 111, 34), 6, self.pale, self.pale);
        }
        self.text(
            (197, 10, 111, 34),
            (13, 600, blue, 1),
            tr("全平台检测  ›", "Check all  ›"),
        );
        self.shape((18, 47, 332, 34), 8, self.pale, self.pale);
        for target in ALL {
            let i = target.index();
            let r = tab_rect(i);
            let selected = target == v.appearance.provider;
            let area = (r.l, r.t, r.w(), r.h());
            if selected || v.hover == TAB + i as i32 {
                self.shape(area, 6, self.bg, if selected { self.hair } else { self.bg });
            }
            self.text(
                area,
                (13, 600, if selected { blue } else { self.dim }, 1),
                target.name(),
            );
        }
        self.shape((21, 98, 14, 14), -1, col, col);
        self.text(
            (44, 85, 158, 39),
            (22, 700, self.ink, 0),
            localized(v.title(q.title)),
        );
        let recent = if v.active().probing {
            tr("正在检测…", "Checking…").into()
        } else {
            v.active()
                .history
                .0
                .back()
                .map(|s| elapsed_label(s.when))
                .unwrap_or_default()
        };
        self.text((202, 91, 146, 28), (12, 400, self.dim, 2), &recent);
        self.text(
            (20, 122, 328, 21),
            (12, 400, self.dim, 0),
            &tr_format!(
                "近 10 分钟 · {} 次检测 · 连续失败 {} 次",
                "Last 10 min · Checks {} · Failures in a row {}",
                v.active().history.0.len(),
                q.failed
            ),
        );
        self.chart((23, 151, 322, 38), v, col, false);
        let ms = |m: Option<u32>| m.map_or_else(|| "—".into(), |n| format!("{n} ms"));
        for (i, (name, s)) in [
            (tr("响应中位数", "Median latency"), ms(q.median)),
            (tr("请求成功率", "Success rate"), v.rate()),
            (tr("延迟波动", "Jitter"), ms(q.jitter)),
        ]
        .iter()
        .enumerate()
        {
            let x = 16 + i as i32 * 112;
            if i > 0 {
                self.line((x, 207), (x, 246), 1, self.hair);
            }
            self.text((x, 201, 112, 20), (12, 400, self.dim, 1), name);
            self.text((x, 221, 112, 28), (17, 600, self.ink, 1), s);
        }
        self.line((20, 259), (348, 259), 1, self.hair);
        let http = v.active().history.0.back().map_or_else(
            || tr("等待检测", "Pending").into(),
            |s| format!("{} · {} ms", s.display_reason(), s.ms),
        );
        let ws = if v.active().ws_busy {
            tr("检测中…", "Checking…").into()
        } else {
            v.active()
                .ws
                .map(|s| {
                    if s.result == Ok(101) {
                        tr("握手成功", "Handshake OK").to_string()
                    } else {
                        tr_format!("未确认 · {}", "Unverified · {}", s.display_reason())
                    }
                })
                .unwrap_or_else(|| tr("待检测", "Pending").into())
        };
        let (key, value) = v.network_row();
        let (mut y, step) = if v.appearance.geo {
            (262, 22)
        } else {
            (267, 25)
        };
        let exit = v
            .appearance
            .geo
            .then(|| (tr("出口位置 · IP.SB", "Exit · IP.SB"), v.location.detail()));
        let rows = [
            (tr("接入网络", "Network"), v.report.network()),
            (key, value),
        ];
        for (key, value) in rows.into_iter().chain(exit).chain([
            (v.appearance.provider.host(), http),
            if v.appearance.provider == Provider::Codex {
                (tr("匿名 WebSocket", "Guest WebSocket"), ws)
            } else {
                (
                    tr("验证客户端", "Chat client"),
                    v.appearance.provider.client().into(),
                )
            },
        ]) {
            self.text((20, y, 137, step.min(24)), (13, 400, self.dim, 0), key);
            self.text((158, y, 190, step.min(24)), (13, 500, self.ink, 2), &value);
            y += step;
        }
        self.shape((17, 374, 334, 57), 7, self.pale, self.pale);
        self.text(
            (28, 378, 88, 24),
            (13, 600, self.ink, 0),
            tr("对话验证", "Chat check"),
        );
        let hue = match v.active().dialogue {
            _ if v.active().verifying => blue,
            Some((Outcome::Ok, _, _)) => accent(Level::Good, self.dark),
            Some(_) => accent(Level::Poor, self.dark),
            None => self.dim,
        };
        self.text((116, 378, 224, 24), (13, 600, hue, 2), &v.dialogue_text());
        let note = if v.active().verifying {
            tr(
                "独立目录 · 最多等待约 90 秒",
                "Separate folder · Up to 90 seconds",
            )
            .into()
        } else if let Some((_, d, t)) = v.active().dialogue {
            tr_format!(
                "{} · 用时 {:.1} 秒",
                "{} · Took {:.1} s",
                elapsed_label(t),
                d.as_secs_f32()
            )
        } else {
            tr(
                "网络可达性与实际对话分别检测",
                "Site and chat checks run separately",
            )
            .into()
        };
        self.text((28, 402, 312, 22), (12, 400, self.dim, 0), &note);
        for (id, r) in &BUTTONS[..2] {
            let primary = *id == VERIFY;
            let busy = if primary {
                v.active().verifying
            } else {
                v.active().probing || v.active().ws_busy
            };
            let hover = *id == v.hover;
            let fill = match (primary, hover, busy) {
                (_, _, true) => self.pale,
                (true, true, _) => rgb(0x0654AB),
                (true, false, _) => rgb(0x0767CC),
                (false, true, _) => self.pale,
                _ => self.bg,
            };
            let fg = if busy {
                self.dim
            } else if primary {
                rgb(0xFFFFFF)
            } else {
                self.ink
            };
            let name = match (primary, busy) {
                (true, true) => tr("验证中…", "Verifying…"),
                (false, true) => tr("检测中…", "Checking…"),
                (true, _) => tr("验证对话", "Verify chat"),
                _ => tr("重新检测", "Check again"),
            };
            self.shape(
                (r.l, r.t, r.w(), r.h()),
                7,
                fill,
                if primary && !busy { fill } else { self.hair },
            );
            self.text((r.l, r.t, r.w(), r.h()), (14, 600, fg, 1), name);
        }
        self.text(
            (10, 482, 348, 26),
            (12, 400, self.dim, 1),
            tr(
                "仅手动验证对话会使用对应平台额度",
                "Only manual chat checks use your quota",
            ),
        );
        self.line((20, 510), (348, 510), 1, self.hair);
        let (status, dot) = if v.appearance.pause_logs {
            (tr("已暂停写入日志", "Logging paused"), self.dim)
        } else if !v.report.ready {
            (tr("正在初始化日志", "Starting logging"), self.dim)
        } else if v.report.logging {
            (
                tr("本地日志记录中", "Local logging on"),
                accent(Level::Good, self.dark),
            )
        } else {
            (
                tr("日志写入失败，正在重试", "Log write failed · Retrying"),
                accent(Level::Poor, self.dark),
            )
        };
        self.shape((21, 529, 8, 8), -1, dot, dot);
        self.text((37, 517, 184, 30), (12, 400, self.dim, 0), status);
        if v.hover == LOG_DIR {
            self.shape((239, 517, 113, 30), 6, self.pale, self.pale);
        }
        self.text(
            (225, 515, 120, 35),
            (13, 500, blue, 2),
            tr("打开日志目录  ›", "Open log folder  ›"),
        );
    }
    fn comparison(&self, v: &View, batch: &Comparison, blue: Color) {
        self.line((20, 53), (348, 53), 1, self.hair);
        self.text(
            (20, 65, 204, 34),
            (20, 700, self.ink, 0),
            tr("全平台检测", "All platforms"),
        );
        let count = batch.reachable();
        self.text(
            (220, 65, 128, 34),
            (14, 600, blue, 2),
            &tr_format!("{count} / 3 可达", "{count} / 3 reachable"),
        );
        let network = v.report.network();
        self.text((20, 103, 328, 22), (13, 400, self.dim, 0), &network);
        if v.appearance.geo {
            self.text(
                (20, 126, 328, 22),
                (13, 400, self.dim, 0),
                &format!("IP.SB · {}", v.location.detail()),
            );
        }
        for p in ALL {
            let y = 161 + p.index() as i32 * 73;
            let row = batch.rows[p.index()];
            let (state, color, latency, detail) = match row {
                None => (
                    tr("检测中…", "Checking…"),
                    blue,
                    String::new(),
                    p.host().to_owned(),
                ),
                Some(s) => {
                    let ok = s.success();
                    let color = accent(
                        if ok {
                            Level::Good
                        } else if s.result.is_err() {
                            Level::Down
                        } else {
                            Level::Poor
                        },
                        self.dark,
                    );
                    let latency = if ok {
                        format!("{} ms", s.ms)
                    } else {
                        "—".into()
                    };
                    (
                        localized(s.site_status()),
                        color,
                        latency,
                        format!("{} · {}", p.host(), s.display_reason()),
                    )
                }
            };
            self.shape((18, y, 332, 65), 8, self.pale, self.pale);
            self.shape((30, y + 17, 9, 9), -1, color, color);
            self.text((48, y + 6, 94, 30), (15, 600, self.ink, 0), p.name());
            self.text((144, y + 6, 92, 30), (14, 600, self.ink, 2), &latency);
            self.text((240, y + 6, 98, 30), (13, 600, color, 2), state);
            self.text((48, y + 34, 290, 23), (12, 400, self.dim, 0), &detail);
        }
        let last = batch.rows.iter().flatten().map(|s| s.when).max();
        let status = if batch.pending() {
            tr("正在检测…", "Checking…").into()
        } else {
            last.map(elapsed_label).unwrap_or_default()
        };
        self.text(
            (20, 387, 328, 32),
            (13, 500, self.dim, 1),
            &tr_format!("{} 开始 · {}", "Started {} · {}", batch.started, status),
        );
        for (i, id) in [COMPARE, BACK].into_iter().enumerate() {
            let r = BUTTONS[i].1;
            let area = (r.l, r.t, r.w(), r.h());
            let busy = id == COMPARE && batch.pending();
            let label = if busy {
                tr("检测中…", "Checking…")
            } else if id == COMPARE {
                tr("重新检测全部", "Check all again")
            } else {
                tr("返回详情", "Back to details")
            };
            let fill = if v.hover == id || busy {
                self.pale
            } else {
                self.bg
            };
            self.shape(area, 7, fill, self.hair);
            self.text(
                area,
                (14, 600, if busy { self.dim } else { blue }, 1),
                label,
            );
        }
        self.text(
            (16, 486, 336, 26),
            (12, 400, self.dim, 1),
            tr(
                "仅检测公开网站，不发送对话",
                "Public sites only. No chat requests.",
            ),
        );
        self.text(
            (16, 512, 336, 26),
            (12, 400, self.dim, 1),
            &tr_format!("常驻监测 · {}", "Monitoring · {}", v.widget_label()),
        );
    }
}

#[cfg(test)]
#[path = "preview.rs"]
mod preview;

pub fn draw(hwnd: H, dpi: i32, panel: bool, v: &View) {
    unsafe {
        let mut ps: Paint = std::mem::zeroed();
        let dst = BeginPaint(hwnd, &mut ps);
        let mut r = Rect::default();
        GetClientRect(hwnd, &mut r);
        let dc = CreateCompatibleDC(dst);
        let bmp = CreateCompatibleBitmap(dst, r.w(), r.h());
        let old = SelectObject(dc, bmp);
        SetBkMode(dc, 1);
        let brush = CreateSolidBrush(KEY);
        FillRect(dc, &r, brush);
        DeleteObject(brush);
        let scale = if panel {
            dpi
        } else {
            taskbar::widget_dpi(r.h(), dpi)
        };
        let c = Canvas::new(dc, scale, panel, v);
        if panel {
            c.panel(v)
        } else {
            let width = taskbar::widget_width(r, dpi);
            if r.h() == px(taskbar::ROW, dpi) || width == taskbar::MINI {
                c.row(width, v)
            } else {
                c.widget(width, v)
            }
        }
        if !panel && v.edit != 0 {
            let col = rgb(match v.edit {
                2 => 0x13b779,
                3 => 0xf2a212,
                4 => 0xf04452,
                _ => 0x318cff,
            });
            let w = r.w() * 96 / scale;
            let h = r.h() * 96 / scale;
            for x in (4..w - 3).step_by(7) {
                for y in [1, h - 2] {
                    c.line((x, y), ((x + 4).min(w - 3), y), 2, col);
                }
            }
            for y in (4..h - 3).step_by(7) {
                for x in [1, w - 2] {
                    c.line((x, y), (x, (y + 4).min(h - 3)), 2, col);
                }
            }
        }
        BitBlt(dst, 0, 0, r.w(), r.h(), dc, 0, 0, 0x00CC0020);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        EndPaint(hwnd, &ps);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::Theme;

    fn sample(ms: u32, result: Result<u16, u32>) -> Sample {
        Sample {
            when: Instant::now(),
            ms,
            result,
        }
    }

    #[test]
    fn tabs_and_comparison_never_launch_a_dialogue() {
        for p in ALL {
            let r = tab_rect(p.index());
            let point = Point {
                x: r.l + 2,
                y: r.t + 2,
            };
            assert_eq!(target(hit(point, false)), Some(p));
            assert_eq!(hit(point, true), 0);
        }
        let point = Point { x: 220, y: 455 };
        assert_eq!(hit(point, false), VERIFY);
        assert_eq!(hit(point, true), BACK);
        assert_eq!(hit(Point { x: 40, y: 455 }, true), COMPARE);
    }
    #[test]
    fn translated_status_does_not_change_log_values() {
        use crate::i18n::Language;
        Language::English.apply();
        let mut v = View::default();
        let failed = sample(10, Err(12002));
        v.active_mut().history.push(failed);
        v.report.link.medium = "有线";
        v.report.gp.tunnel = "已连接";
        v.report.ready = true;
        assert_eq!(v.report.network(), "Ethernet");
        assert_eq!(v.report.vpn(), "Connected");
        assert_eq!(failed.display_reason(), "Timed out");
        assert_eq!(failed.reason(), "连接超时");
        assert!(v.tip().contains("Network error"));
        Language::Chinese.apply();
        assert!(v.tip().contains("连接异常"));
    }

    #[test]
    fn vpn_row_is_opt_in_and_hidden_when_absent() {
        let mut v = View::default();
        v.report.ready = true;
        v.report.link.service = "运行中";
        assert_eq!(v.network_row().0, "自动检测");
        v.appearance.vpn = true;
        assert_eq!(v.network_row().0, "GlobalProtect");
        v.report.link.service = "未安装";
        assert_eq!(v.network_row().0, "自动检测");
        v.appearance.interval = crate::appearance::Interval::Manual;
        assert_eq!(v.title("检测中"), "等待手动检测");
    }
    #[test]
    fn failures_do_not_keep_a_stale_latency() {
        let mut v = View::default();
        assert_eq!(v.widget_latency(), ("--".into(), ""));
        v.active_mut().history.push(sample(326, Ok(200)));
        assert_eq!(v.widget_latency(), ("326".into(), "ms"));
        v.active_mut().history.push(sample(10400, Ok(200)));
        assert_eq!(v.widget_latency(), ("10.4".into(), "s"));
        for error in [Ok(403), Err(12002)] {
            v.active_mut().history.push(sample(6500, error));
            assert_eq!(v.widget_latency(), ("--".into(), ""));
        }
    }

    #[test]
    fn system_and_explicit_themes_match_in_both_windows() {
        let mut view = View::default();
        for system_dark in [false, true] {
            view.dark = system_dark;
            for (theme, want) in [
                (Theme::System, system_dark),
                (Theme::Dark, true),
                (Theme::Light, false),
            ] {
                view.appearance.theme = theme;
                let panel = Canvas::new(0, 96, true, &view);
                assert_eq!(panel.dark, want);
                assert_eq!(panel.dark, Canvas::new(0, 96, false, &view).dark);
                assert_eq!(panel.bg, rgb(if want { 0x20242A } else { 0xFFFFFF }));
            }
        }
    }

    #[test]
    fn widget_text_fits_and_panel_follows_widget_theme() {
        let dc = unsafe { CreateCompatibleDC(0) };
        assert_ne!(dc, 0);
        unsafe { SetBkMode(dc, 1) };
        for language in [
            crate::i18n::Language::Chinese,
            crate::i18n::Language::English,
        ] {
            language.apply();
            for dpi in [
                82, 87, 91, 94, 96, 103, 114, 120, 144, 168, 192, 216, 240, 288,
            ] {
                for style in [Style::Dashboard, Style::Large, Style::Trend] {
                    for theme in [Theme::Light, Theme::Dark] {
                        let mut v = View {
                            dark: theme == Theme::Light,
                            appearance: Appearance {
                                style,
                                theme,
                                ..Default::default()
                            },
                            ..View::default()
                        };
                        let panel = Canvas::new(dc, dpi, true, &v);
                        let c = Canvas::new(dc, dpi, false, &v);
                        assert_ne!(c.dark, v.dark);
                        assert_eq!(panel.dark, c.dark);
                        for width in [taskbar::FULL, taskbar::SLIM] {
                            v.active_mut().history.0.clear();
                            v.appearance.geo = false;
                            c.widget(width, &v);
                            c.row(width, &v);
                            c.row(taskbar::MINI, &v);
                            v.appearance.geo = true;
                            v.location = Default::default();
                            let id = v.location.start(Instant::now(), true).unwrap();
                            v.location.finish(
                                id,
                                crate::geo::parse(
                                    br#"{"country_code":"SG","country":"Singapore"}"#,
                                ),
                            );
                            assert!(v.tip().contains("IP.SB"));
                            for target in ALL {
                                v.appearance.provider = target;
                                assert!(v.tip().contains(target.name()));
                                c.widget(width, &v);
                                c.row(width, &v);
                                c.row(taskbar::MINI, &v);
                            }
                            v.appearance.provider = Provider::Codex;
                            c.widget(width, &v);
                            for ms in [1, 25, 326, 9999, 12345, 99999] {
                                v.active_mut().history.push(sample(ms, Ok(200)));
                                c.widget(width, &v);
                                c.row(width, &v);
                                c.row(taskbar::MINI, &v);
                            }
                            for result in [Ok(403), Err(12002), Err(12002), Err(12002)] {
                                v.active_mut().history.push(sample(6500, result));
                                c.widget(width, &v);
                                c.row(width, &v);
                                c.row(taskbar::MINI, &v);
                            }
                        }
                    }
                }
            }
        }
        crate::i18n::Language::Chinese.apply();
        unsafe { DeleteDC(dc) };
    }
}

use crate::{
    appearance::{Appearance, Style},
    dialog::Outcome,
    journal::Report,
    probe,
    quality::{elapsed_label, History, Level, Sample},
    taskbar,
    win::*,
};
use std::ptr::null_mut;
use std::time::{Duration, Instant};

pub const KEY: Color = 0x010203;
pub const WIDTH: i32 = 368;
pub const HEIGHT: i32 = 556;
pub const REFRESH: i32 = 1;
pub const VERIFY: i32 = 2;
pub const CLOSE: i32 = 3;
pub const LOG_DIR: i32 = 8;
pub const LOG_TODAY: i32 = 9;
pub const BUTTONS: [(i32, Rect); 4] = [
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
];

#[derive(Default)]
pub struct View {
    pub report: Report,
    pub history: History,
    pub ws: Option<Sample>,
    pub probing: bool,
    pub ws_busy: bool,
    pub dialogue: Option<(Outcome, Duration, Instant)>,
    pub verifying: bool,
    pub dark: bool,
    pub appearance: Appearance,
    pub hover: i32,
}
impl View {
    fn title(&self, quality: &'static str) -> &'static str {
        if self.appearance.interval.period().is_none() && self.history.0.is_empty() && !self.probing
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
            ("自动检测", self.appearance.interval.label().into())
        }
    }
    pub fn latest(&self) -> String {
        match self.history.0.back() {
            Some(s) if s.success() => format!("{} ms", s.ms),
            Some(s) if s.result.is_ok() => s.reason(),
            _ => "—".into(),
        }
    }
    pub fn rate(&self) -> String {
        self.history
            .summary()
            .rate
            .map_or_else(|| "—".into(), |v| format!("{v}%"))
    }
    fn widget_latency(&self) -> (String, &'static str) {
        let Some(s) = self.history.0.back().filter(|s| s.success()) else {
            return ("--".into(), "");
        };
        match s.ms {
            0..=9999 => (s.ms.to_string(), "ms"),
            10000..=99949 => (format!("{:.1}", s.ms as f64 / 1000.), "s"),
            _ => (">99".into(), "s"),
        }
    }
    pub fn dialogue_text(&self) -> String {
        if self.verifying {
            return "正在等待 Codex 回复…".into();
        }
        self.dialogue
            .map_or_else(|| "尚未验证".into(), |(status, _, _)| status.label().into())
    }
    pub fn tip(&self) -> String {
        let last = self
            .dialogue
            .map(|(_, _, t)| format!(" · {}", elapsed_label(t)))
            .unwrap_or_default();
        format!(
            "Codex 网络 · {}\n最近 {}  ·  成功率 {}\n对话 · {}{}",
            self.title(self.history.summary().title),
            self.latest(),
            self.rate(),
            self.dialogue_text(),
            last
        )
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
        let dark = if panel {
            v.dark
        } else {
            v.appearance.dark(v.dark)
        };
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
        let face = wide(if !self.panel && s.is_ascii() {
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
                if !self.panel {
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
                        bounds.w() > 0 && bounds.w() <= r.w(),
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
        let data = &view.history.0;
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
    fn widget(&self, w: i32, v: &View) {
        let q = v.history.summary();
        let slim = w == taskbar::SLIM;
        let col = accent(q.level, self.dark);
        let status = match q.level {
            Level::Good | Level::Waiting => self.ink,
            _ => col,
        };
        let short = match v.title(q.title) {
            "等待手动检测" => "手动",
            "连接中断" => "断开",
            "连接异常" => "异常",
            "访问受限" => "受限",
            "服务异常" => "故障",
            title => title,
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
                for (y, label, value) in [(0, "延迟", latency), (21, "成功率", rate)] {
                    if !slim {
                        self.text((27, y, 39, 21), (12, 600, self.dim, 0), label);
                    }
                    let start = if slim {
                        20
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
                let dot = split + (w - split - 50) / 2;
                self.shape((dot, 7, 8, 8), -1, col, col);
                self.text((dot + 12, 0, 40, 21), (12, 600, self.ink, 0), "Codex");
                let size = if slim { 15 } else { 17 };
                self.text((split, 18, w - split, 22), (size, 700, status, 1), short);
            }
            Style::Large => {
                let split = if slim { 66 } else { 97 };
                self.large_latency(split, slim, &digits, unit);
                self.line((split, 6), (split, 36), 1, self.hair);
                if slim {
                    self.shape((72, 7, 8, 8), -1, col, col);
                    self.text((82, 0, 42, 21), (12, 700, status, 1), short);
                    self.text((67, 19, 59, 22), (15, 700, self.ink, 1), &rate);
                } else {
                    self.shape((105, 7, 8, 8), -1, col, col);
                    self.text((117, 0, 40, 21), (12, 600, self.ink, 0), "Codex");
                    self.text((159, 0, 41, 21), (13, 700, status, 2), short);
                    self.text((106, 20, 42, 21), (13, 500, self.dim, 0), "成功率");
                    self.text((150, 19, 50, 22), (16, 700, self.ink, 2), &rate);
                }
            }
            Style::Trend => {
                if slim {
                    self.shape((5, 7, 7, 7), -1, col, col);
                    self.text((15, 0, 34, 21), (11, 700, status, 0), short);
                    self.text((50, 0, 39, 21), (11, 700, self.ink, 2), &latency);
                    self.text((94, 0, 29, 21), (11, 700, self.ink, 2), &rate);
                } else {
                    self.shape((9, 7, 8, 8), -1, col, col);
                    self.text((21, 0, 40, 21), (12, 600, self.ink, 0), "Codex");
                    self.text((64, 0, 38, 21), (12, 700, status, 0), short);
                    self.text((103, 0, 53, 21), (14, 700, self.ink, 2), &latency);
                    self.text((162, 0, 38, 21), (14, 700, self.ink, 2), &rate);
                }
                if v.history.0.len() < 2 {
                    self.text((5, 19, w - 10, 20), (11, 400, self.dim, 1), "采样中");
                } else {
                    self.chart((10, 24, w - 20, 11), v, col, true);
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
        let q = v.history.summary();
        let col = accent(q.level, v.dark);
        self.shape((0, 0, WIDTH, HEIGHT), 14, self.bg, self.hair);
        let blue = rgb(if v.dark { 0x8ABFFF } else { 0x0964C4 });
        self.line((20, 27), (25, 27), 2, blue);
        self.line((25, 27), (29, 18), 2, blue);
        self.line((29, 18), (34, 33), 2, blue);
        self.line((34, 33), (38, 24), 2, blue);
        self.line((38, 24), (44, 24), 2, blue);
        self.text((52, 10, 244, 34), (15, 600, self.ink, 0), "Codex 连接助手");
        if v.hover == CLOSE {
            self.shape((316, 12, 34, 30), 6, self.pale, self.pale);
        }
        self.text((312, 9, 42, 36), (21, 400, self.dim, 1), "×");
        self.line((20, 53), (348, 53), 1, self.hair);
        self.shape((21, 73, 14, 14), -1, col, col);
        self.text((44, 60, 158, 39), (22, 700, self.ink, 0), v.title(q.title));
        let recent = if v.probing {
            "正在检测…".into()
        } else {
            v.history
                .0
                .back()
                .map(|s| elapsed_label(s.when))
                .unwrap_or_default()
        };
        self.text((202, 66, 146, 28), (12, 400, self.dim, 2), &recent);
        self.text(
            (20, 100, 328, 21),
            (12, 400, self.dim, 0),
            &format!(
                "近 10 分钟 · {} 次检测 · 连续失败 {} 次",
                v.history.0.len(),
                q.failed
            ),
        );
        self.chart((23, 135, 322, 53), v, col, false);
        let ms = |m: Option<u32>| m.map_or_else(|| "—".into(), |n| format!("{n} ms"));
        for (i, (name, s)) in [
            ("响应中位数", ms(q.median)),
            ("请求成功率", v.rate()),
            ("延迟波动", ms(q.jitter)),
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
        let http = v.history.0.back().map_or_else(
            || "等待检测".into(),
            |s| format!("{} · {} ms", s.reason(), s.ms),
        );
        let ws = if v.ws_busy {
            "检测中…".into()
        } else {
            v.ws.map(probe::ws_label).unwrap_or_else(|| "待检测".into())
        };
        let (key, value) = v.network_row();
        for (y, key, value) in [
            (267, "接入网络", v.report.network()),
            (292, key, value),
            (317, "ChatGPT HTTPS", http),
            (342, "匿名 WebSocket", ws),
        ] {
            self.text((20, y, 117, 24), (13, 400, self.dim, 0), key);
            self.text((138, y, 210, 24), (13, 500, self.ink, 2), &value);
        }
        self.shape((17, 374, 334, 57), 7, self.pale, self.pale);
        self.text((28, 378, 88, 24), (13, 600, self.ink, 0), "对话验证");
        let hue = match v.dialogue {
            _ if v.verifying => blue,
            Some((Outcome::Ok, _, _)) => accent(Level::Good, v.dark),
            Some(_) => accent(Level::Poor, v.dark),
            None => self.dim,
        };
        self.text((116, 378, 224, 24), (13, 600, hue, 2), &v.dialogue_text());
        let note = if v.verifying {
            "临时只读会话 · 最多等待约 90 秒".into()
        } else if let Some((_, d, t)) = v.dialogue {
            format!("{} · 用时 {:.1} 秒", elapsed_label(t), d.as_secs_f32())
        } else {
            "网络可达性与实际对话分别检测".into()
        };
        self.text((28, 402, 312, 22), (12, 400, self.dim, 0), &note);
        for (id, r) in &BUTTONS[..2] {
            let primary = *id == VERIFY;
            let busy = if primary {
                v.verifying
            } else {
                v.probing || v.ws_busy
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
                (true, true) => "验证中…",
                (false, true) => "检测中…",
                (true, _) => "验证对话",
                _ => "重新检测",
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
            "仅手动验证对话会使用 Codex 额度",
        );
        self.line((20, 510), (348, 510), 1, self.hair);
        let (status, dot) = if v.appearance.pause_logs {
            ("已暂停写入日志", self.dim)
        } else if !v.report.ready {
            ("正在初始化日志", self.dim)
        } else if v.report.logging {
            ("本地日志记录中", accent(Level::Good, v.dark))
        } else {
            ("日志写入失败，正在重试", accent(Level::Poor, v.dark))
        };
        self.shape((21, 529, 8, 8), -1, dot, dot);
        self.text((37, 517, 184, 30), (12, 400, self.dim, 0), status);
        if v.hover == LOG_DIR {
            self.shape((239, 517, 113, 30), 6, self.pale, self.pale);
        }
        self.text((225, 515, 120, 35), (13, 500, blue, 2), "打开日志目录  ›");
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
        let c = Canvas::new(dc, dpi, panel, v);
        if panel {
            c.panel(v)
        } else {
            c.widget(
                if r.w() >= px(taskbar::FULL, dpi) {
                    taskbar::FULL
                } else {
                    taskbar::SLIM
                },
                v,
            )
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
        v.history.push(sample(326, Ok(200)));
        assert_eq!(v.widget_latency(), ("326".into(), "ms"));
        v.history.push(sample(10400, Ok(200)));
        assert_eq!(v.widget_latency(), ("10.4".into(), "s"));
        for error in [Ok(403), Err(12002)] {
            v.history.push(sample(6500, error));
            assert_eq!(v.widget_latency(), ("--".into(), ""));
        }
    }

    #[test]
    fn widget_text_fits_and_theme_does_not_change_panel() {
        let dc = unsafe { CreateCompatibleDC(0) };
        assert_ne!(dc, 0);
        unsafe { SetBkMode(dc, 1) };
        for dpi in [96, 120, 144, 168, 192, 216, 240, 288] {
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
                    assert_eq!(Canvas::new(dc, dpi, true, &v).dark, v.dark);
                    let c = Canvas::new(dc, dpi, false, &v);
                    assert_ne!(c.dark, v.dark);
                    for width in [taskbar::FULL, taskbar::SLIM] {
                        v.history.0.clear();
                        c.widget(width, &v);
                        for ms in [1, 25, 326, 9999, 12345, 99999] {
                            v.history.push(sample(ms, Ok(200)));
                            c.widget(width, &v);
                        }
                        for result in [Ok(403), Err(12002), Err(12002), Err(12002)] {
                            v.history.push(sample(6500, result));
                            c.widget(width, &v);
                        }
                    }
                }
            }
        }
        unsafe { DeleteDC(dc) };
    }
}

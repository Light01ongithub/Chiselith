use crate::config::{AppConfig, ColorMode, FitMode, Rotation, WallpaperHistory};
use std::cell::RefCell;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicIsize, Ordering};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, GetDC,
    GetDeviceCaps, InvalidateRect, LineTo, MoveToEx, PtInRect, ReleaseDC, RoundRect,
    ScreenToClient, SelectObject, SetBkColor, SetBkMode, SetTextColor, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DEFAULT_QUALITY, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL,
    FW_SEMIBOLD, HBRUSH, HDC, HFONT, HGDIOBJ, LOGPIXELSX, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    PS_NULL, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, GetOpenFileNameW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, OFN_FILEMUSTEXIST,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GetClientRect, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, LoadCursorW, LoadIconW, PostMessageW, RegisterClassW, SendMessageW, SetCursor,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW, ShowWindow, CREATESTRUCTW,
    CS_HREDRAW, CS_VREDRAW, EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, GWLP_USERDATA,
    GWLP_WNDPROC, HCURSOR, HICON, HTCLIENT, IDC_ARROW, IDC_HAND, SM_CXSCREEN, SM_CYSCREEN,
    SW_HIDE, SW_RESTORE, SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_SETFONT, WNDCLASSW, WNDPROC,
    WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP,
    WS_VISIBLE,
};

const WM_MOUSEWHEEL: u32 = 0x020A;
const HIST_PAGE_ROWS: usize = 9;

const RAMP_STANDARD: &str = " .:-=+*#%@";
const RAMP_DENSE: &str =
    " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$";
const RAMP_BLOCKS: &str = " \u{2591}\u{2592}\u{2593}\u{2588}";

const ID_RAMP_EDIT: usize = 201;

const CLIENT_W: i32 = 480;
const CLIENT_H: i32 = 752;

// Dark theme palette matching mockup (#161A20 base, #1D222A cards, #2BB3F3 sky-blue, #22E568 apply)
const C_BG: COLORREF = cr(22, 26, 32);
const C_CARD: COLORREF = cr(29, 34, 42);
const C_CARD_BORDER: COLORREF = cr(44, 51, 63);
const C_RECESSED: COLORREF = cr(20, 24, 31);
const C_RECESSED_BORDER: COLORREF = cr(43, 50, 62);
const C_BTN: COLORREF = cr(35, 41, 51);
const C_BTN_HOVER: COLORREF = cr(44, 52, 65);
const C_BTN_BORDER: COLORREF = cr(54, 63, 78);
const C_ACCENT: COLORREF = cr(43, 179, 243);
const C_ACCENT_LIGHT: COLORREF = cr(105, 206, 250);
const C_APPLY: COLORREF = cr(34, 229, 104);
const C_APPLY_HOVER: COLORREF = cr(54, 238, 118);
const C_APPLY_PRESS: COLORREF = cr(27, 199, 88);
const C_APPLY_TEXT: COLORREF = cr(7, 33, 16);
const C_GREEN: COLORREF = cr(48, 232, 110);
const C_AMBER: COLORREF = cr(245, 158, 11);
const C_TEXT: COLORREF = cr(234, 240, 247);
const C_MUTED: COLORREF = cr(150, 162, 178);
const C_DIM: COLORREF = cr(110, 122, 138);
const C_TRACK: COLORREF = cr(43, 51, 64);
const C_DIVIDER: COLORREF = cr(38, 45, 56);
const C_WHITE: COLORREF = cr(248, 250, 252);
const C_DANGER: COLORREF = cr(205, 62, 68);
const C_DANGER_HOVER: COLORREF = cr(230, 82, 88);

const fn cr(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    None,
    OpenSettings,
    Quit,
}

pub struct TrayController {
    _tray: TrayIcon,
    open_id: MenuId,
    quit_id: MenuId,
}

impl TrayController {
    pub fn new() -> Result<Self, String> {
        let menu = Menu::new();
        let open_item = MenuItem::new("Open Settings", true, None);
        let quit_item = MenuItem::new("Quit", true, None);
        let open_id = open_item.id().clone();
        let quit_id = quit_item.id().clone();
        menu.append(&open_item)
            .map_err(|e| format!("Tray menu append failed: {e}"))?;
        menu.append(&quit_item)
            .map_err(|e| format!("Tray menu append failed: {e}"))?;

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("Chiselith")
            .with_icon(build_tray_icon()?)
            .build()
            .map_err(|e| format!("TrayIconBuilder::build failed: {e}"))?;

        Ok(Self {
            _tray: tray,
            open_id,
            quit_id,
        })
    }

    pub fn poll_action(&self) -> TrayAction {
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.quit_id {
                return TrayAction::Quit;
            }
            if ev.id == self.open_id {
                return TrayAction::OpenSettings;
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if matches!(
                ev,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            ) {
                return TrayAction::OpenSettings;
            }
        }
        TrayAction::None
    }
}

#[derive(Debug, Clone)]
pub enum UiEvent {
    Preview(Box<AppConfig>),
    Apply(Box<AppConfig>),
    DeleteHistory(Vec<usize>),
    ClearHistory,
    CloseWindow,
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiTab {
    Settings,
    History,
}

thread_local! {
    static UI_EVENTS: RefCell<Vec<UiEvent>> = const { RefCell::new(Vec::new()) };
}

pub fn drain_ui_events() -> Vec<UiEvent> {
    UI_EVENTS.with(|q| q.borrow_mut().drain(..).collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RampPreset {
    Standard,
    Dense,
    Blocks,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    Tab(usize),
    ChooseMedia,
    ClearMedia,
    ColorMode(usize),
    FgColor,
    BgColor,
    RampPreset(usize),
    Slider(usize),
    FitMode(usize),
    Rotation(usize),
    AutoPause,
    StartWithWindows,
    Apply,
    Reset,
    Quit,
    HistorySelectAll,
    HistoryDeleteSelected,
    HistoryClearAll,
    HistoryCheck(usize),
    HistoryDeleteOne(usize),
    HistoryLoad(usize),
}

struct UiLayout {
    dpi: i32,
    badge: RECT,
    title: RECT,
    subtitle: RECT,
    tab_seg: RECT,
    divider_y: i32,
    cards: [RECT; 6],
    choose_media: RECT,
    clear_media: RECT,
    media_pill: RECT,
    color_seg: RECT,
    fg_swatch: RECT,
    fg_hex: RECT,
    fg_hit: RECT,
    bg_swatch: RECT,
    bg_hex: RECT,
    bg_hit: RECT,
    ramp_seg: RECT,
    ramp_frame: RECT,
    ramp_edit: RECT,
    slider_rows: [i32; 4],
    slider_tracks: [RECT; 4],
    slider_hits: [RECT; 4],
    slider_vals: [RECT; 4],
    fit_seg: RECT,
    rot_seg: RECT,
    toggle_pill: RECT,
    toggle_hit: RECT,
    startup_pill: RECT,
    startup_hit: RECT,
    apply_btn: RECT,
    reset_btn: RECT,
    quit_btn: RECT,
    hist_bar: RECT,
    hist_select_all: RECT,
    hist_delete_sel: RECT,
    hist_clear_all: RECT,
    hist_list_card: RECT,
    hist_back_btn: RECT,
}

impl UiLayout {
    fn new(dpi: i32) -> Self {
        let s = |v: i32| (v * dpi) / 96;
        let r = |x: i32, y: i32, right: i32, bottom: i32| RECT {
            left: s(x),
            top: s(y),
            right: s(right),
            bottom: s(bottom),
        };
        let slider_rows = [s(398), s(422), s(446), s(470)];
        let slider_tracks = slider_rows.map(|y| RECT {
            left: s(142),
            top: y + s(9),
            right: s(386),
            bottom: y + s(13),
        });
        let slider_hits = slider_rows.map(|y| RECT {
            left: s(134),
            top: y,
            right: s(394),
            bottom: y + s(22),
        });
        let slider_vals = slider_rows.map(|y| RECT {
            left: s(396),
            top: y,
            right: s(452),
            bottom: y + s(22),
        });

        Self {
            dpi,
            badge: r(16, 16, 48, 48),
            title: r(60, 14, 314, 34),
            subtitle: r(60, 34, 314, 52),
            tab_seg: r(322, 18, 464, 46),
            divider_y: s(60),
            cards: [
                r(16, 68, 464, 164),
                r(16, 172, 464, 262),
                r(16, 270, 464, 360),
                r(16, 368, 464, 496),
                r(16, 504, 464, 594),
                r(16, 602, 464, 690),
            ],
            choose_media: r(28, 98, 386, 128),
            clear_media: r(394, 98, 452, 128),
            media_pill: r(28, 134, 452, 156),
            color_seg: r(136, 202, 452, 228),
            fg_swatch: r(136, 233, 160, 255),
            fg_hex: r(166, 233, 234, 255),
            fg_hit: r(136, 233, 234, 255),
            bg_swatch: r(346, 233, 370, 255),
            bg_hex: r(376, 233, 452, 255),
            bg_hit: r(346, 233, 452, 255),
            ramp_seg: r(136, 300, 452, 326),
            ramp_frame: r(136, 330, 452, 354),
            ramp_edit: r(144, 334, 444, 350),
            slider_rows,
            slider_tracks,
            slider_hits,
            slider_vals,
            fit_seg: r(136, 534, 452, 560),
            rot_seg: r(136, 564, 452, 590),
            toggle_pill: r(28, 633, 64, 651),
            toggle_hit: r(28, 629, 340, 655),
            startup_pill: r(28, 661, 64, 679),
            startup_hit: r(28, 657, 360, 683),
            apply_btn: r(16, 702, 272, 738),
            reset_btn: r(280, 702, 396, 738),
            quit_btn: r(404, 702, 464, 738),
            hist_bar: r(16, 68, 464, 110),
            hist_select_all: r(198, 76, 274, 102),
            hist_delete_sel: r(280, 76, 384, 102),
            hist_clear_all: r(390, 76, 454, 102),
            hist_list_card: r(16, 116, 464, 692),
            hist_back_btn: r(16, 702, 396, 738),
        }
    }

    fn s(&self, v: i32) -> i32 {
        (v * self.dpi) / 96
    }

    fn hist_row_rects(&self, visible_idx: usize) -> (RECT, RECT, RECT) {
        let top = self.s(124 + visible_idx as i32 * 60);
        let row = RECT {
            left: self.s(26),
            top,
            right: self.s(454),
            bottom: top + self.s(54),
        };
        let chk = RECT {
            left: row.left + self.s(10),
            top: row.top + self.s(18),
            right: row.left + self.s(28),
            bottom: row.top + self.s(36),
        };
        let del = RECT {
            left: row.right - self.s(34),
            top: row.top + self.s(15),
            right: row.right - self.s(10),
            bottom: row.top + self.s(39),
        };
        (row, chk, del)
    }

    fn seg_rect(&self, container: RECT, count: usize, index: usize) -> RECT {
        let inset = self.s(2);
        let inner_l = container.left + inset;
        let inner_w = (container.right - container.left - inset * 2).max(1);
        let left = inner_l + (inner_w * index as i32) / count as i32;
        let right = inner_l + (inner_w * (index + 1) as i32) / count as i32;
        RECT {
            left,
            top: container.top + inset,
            right,
            bottom: container.bottom - inset,
        }
    }

    fn hit_test(&self, x: i32, y: i32, tab: UiTab, hist_len: usize, scroll: usize) -> Option<HitTarget> {
        let pt = POINT { x, y };
        let inside = |rc: RECT| unsafe { PtInRect(&rc, pt) }.as_bool();

        for i in 0..2 {
            if inside(self.seg_rect(self.tab_seg, 2, i)) {
                return Some(HitTarget::Tab(i));
            }
        }

        if tab == UiTab::History {
            if inside(self.hist_select_all) {
                return Some(HitTarget::HistorySelectAll);
            }
            if inside(self.hist_delete_sel) {
                return Some(HitTarget::HistoryDeleteSelected);
            }
            if inside(self.hist_clear_all) {
                return Some(HitTarget::HistoryClearAll);
            }
            let end = (scroll + HIST_PAGE_ROWS).min(hist_len);
            for (vis, idx) in (scroll..end).enumerate() {
                let (row, chk, del) = self.hist_row_rects(vis);
                if inside(chk) {
                    return Some(HitTarget::HistoryCheck(idx));
                }
                if inside(del) {
                    return Some(HitTarget::HistoryDeleteOne(idx));
                }
                if inside(row) {
                    return Some(HitTarget::HistoryLoad(idx));
                }
            }
            if inside(self.hist_back_btn) {
                return Some(HitTarget::Tab(0));
            }
            if inside(self.quit_btn) {
                return Some(HitTarget::Quit);
            }
            return None;
        }

        if inside(self.choose_media) {
            return Some(HitTarget::ChooseMedia);
        }
        if inside(self.clear_media) {
            return Some(HitTarget::ClearMedia);
        }
        for i in 0..2 {
            if inside(self.seg_rect(self.color_seg, 2, i)) {
                return Some(HitTarget::ColorMode(i));
            }
        }
        if inside(self.fg_hit) {
            return Some(HitTarget::FgColor);
        }
        if inside(self.bg_hit) {
            return Some(HitTarget::BgColor);
        }
        for i in 0..4 {
            if inside(self.seg_rect(self.ramp_seg, 4, i)) {
                return Some(HitTarget::RampPreset(i));
            }
        }
        for (i, &rc) in self.slider_hits.iter().enumerate() {
            if inside(rc) {
                return Some(HitTarget::Slider(i));
            }
        }
        for i in 0..3 {
            if inside(self.seg_rect(self.fit_seg, 3, i)) {
                return Some(HitTarget::FitMode(i));
            }
        }
        for i in 0..4 {
            if inside(self.seg_rect(self.rot_seg, 4, i)) {
                return Some(HitTarget::Rotation(i));
            }
        }
        if inside(self.toggle_hit) {
            return Some(HitTarget::AutoPause);
        }
        if inside(self.startup_hit) {
            return Some(HitTarget::StartWithWindows);
        }
        if inside(self.apply_btn) {
            return Some(HitTarget::Apply);
        }
        if inside(self.reset_btn) {
            return Some(HitTarget::Reset);
        }
        if inside(self.quit_btn) {
            return Some(HitTarget::Quit);
        }
        None
    }
}

struct WindowState {
    tab: UiTab,
    draft: AppConfig,
    active_snapshot: AppConfig,
    last_preview_sent: AppConfig,
    history: WallpaperHistory,
    selected_history: Vec<bool>,
    history_scroll: usize,
    start_with_windows: bool,
    active_start_with_windows: bool,
    monitor_count: usize,
    status_text: String,
    has_error: bool,
    layout: UiLayout,
    font_title: HFONT,
    font_card: HFONT,
    font_normal: HFONT,
    font_small: HFONT,
    font_mono: HFONT,
    font_bold: HFONT,
    ramp_edit: HWND,
    edit_bg_brush: HBRUSH,
    edit_focused: bool,
    suppress_edit_change: bool,
    custom_mode_pinned: bool,
    hover: Option<HitTarget>,
    pressed: Option<HitTarget>,
    active_slider: Option<usize>,
}

pub struct SettingsWindow {
    hwnd: HWND,
    state_ptr: *mut WindowState,
}

impl SettingsWindow {
    pub fn open(
        active_cfg: &AppConfig,
        monitor_count: usize,
        media_error: Option<&str>,
        history: &WallpaperHistory,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let class_name = to_wide("ChiselithSettingsDarkWnd");
        let hicon = unsafe { LoadIconW(Some(hinstance.into()), windows::core::w!("#1")) }
            .unwrap_or(HICON(null_mut()));
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinstance.into(),
            hIcon: hicon,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or(HCURSOR(null_mut())) },
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        let dpi = unsafe {
            let hdc = GetDC(None);
            if hdc.0.is_null() {
                96
            } else {
                let d = GetDeviceCaps(Some(hdc), LOGPIXELSX);
                ReleaseDC(None, hdc);
                d.max(96)
            }
        };
        let layout = UiLayout::new(dpi);

        let style = WINDOW_STYLE(
            WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0,
        );
        let mut win_rc = RECT {
            left: 0,
            top: 0,
            right: layout.s(CLIENT_W),
            bottom: layout.s(CLIENT_H),
        };
        unsafe {
            let _ = AdjustWindowRectEx(&mut win_rc, style, false, WINDOW_EX_STYLE(0));
        }
        let win_w = win_rc.right - win_rc.left;
        let win_h = win_rc.bottom - win_rc.top;
        let scr_w = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let scr_h = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let pos_x = ((scr_w - win_w) / 2).max(0);
        let pos_y = ((scr_h - win_h) / 2).max(0);

        let font_title = make_ui_font(layout.s(17), FW_SEMIBOLD.0 as i32, "Segoe UI");
        let font_card = make_ui_font(layout.s(14), FW_SEMIBOLD.0 as i32, "Segoe UI");
        let font_normal = make_ui_font(layout.s(13), FW_NORMAL.0 as i32, "Segoe UI");
        let font_bold = make_ui_font(layout.s(13), FW_SEMIBOLD.0 as i32, "Segoe UI");
        let font_small = make_ui_font(layout.s(12), FW_NORMAL.0 as i32, "Segoe UI");
        let font_mono = make_ui_font(layout.s(13), FW_NORMAL.0 as i32, "Consolas");
        let edit_bg_brush = unsafe { CreateSolidBrush(C_RECESSED) };

        let status_text = media_error.unwrap_or("Active on Desktop").to_string();
        let startup_enabled = crate::win32::is_startup_enabled();
        let state = Box::new(WindowState {
            tab: UiTab::Settings,
            draft: active_cfg.clone(),
            active_snapshot: active_cfg.clone(),
            last_preview_sent: active_cfg.clone(),
            history: history.clone(),
            selected_history: vec![false; history.entries.len()],
            history_scroll: 0,
            start_with_windows: startup_enabled,
            active_start_with_windows: startup_enabled,
            monitor_count,
            status_text,
            has_error: media_error.is_some(),
            layout,
            font_title,
            font_card,
            font_normal,
            font_small,
            font_mono,
            font_bold,
            ramp_edit: HWND(null_mut()),
            edit_bg_brush,
            edit_focused: false,
            suppress_edit_change: false,
            custom_mode_pinned: classify_ramp(&active_cfg.char_ramp) == RampPreset::Custom,
            hover: None,
            pressed: None,
            active_slider: None,
        });
        let state_ptr = Box::into_raw(state);

        let title_w = to_wide("Chiselith Settings");
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(title_w.as_ptr()),
                style,
                pos_x,
                pos_y,
                win_w,
                win_h,
                None,
                None,
                Some(hinstance.into()),
                Some(state_ptr as *const _),
            )
        };
        let Ok(hwnd) = hwnd else {
            unsafe {
                drop(Box::from_raw(state_ptr));
            }
            return Err("CreateWindowExW failed for settings window".into());
        };

        apply_dark_dwm_chrome(hwnd);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }

        Ok(Self { hwnd, state_ptr })
    }

    pub fn hwnd_raw(&self) -> isize {
        self.hwnd.0 as isize
    }

    pub fn focus(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn set_status(&self, text: &str) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.active_snapshot = st.draft.clone();
            st.last_preview_sent = st.draft.clone();
            st.active_start_with_windows = st.start_with_windows;
            st.status_text = text.to_string();
            st.has_error = text.to_ascii_lowercase().contains("error")
                || text.to_ascii_lowercase().contains("failed");
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_history(&self, history: &WallpaperHistory) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.history = history.clone();
            st.selected_history = vec![false; st.history.entries.len()];
            let max_scroll = st.history.entries.len().saturating_sub(HIST_PAGE_ROWS);
            st.history_scroll = st.history_scroll.min(max_scroll);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_monitor_count(&self, count: usize) {
        unsafe {
            let st = &mut *self.state_ptr;
            if st.monitor_count != count {
                st.monitor_count = count;
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.0.is_null() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            if !self.state_ptr.is_null() {
                let st = Box::from_raw(self.state_ptr);
                for f in [
                    st.font_title,
                    st.font_card,
                    st.font_normal,
                    st.font_small,
                    st.font_mono,
                    st.font_bold,
                ] {
                    if !f.0.is_null() {
                        let _ = DeleteObject(HGDIOBJ(f.0));
                    }
                }
                if !st.edit_bg_brush.0.is_null() {
                    let _ = DeleteObject(HGDIOBJ(st.edit_bg_brush.0));
                }
            }
        }
    }
}

fn apply_dark_dwm_chrome(hwnd: HWND) {
    let dark: i32 = 1;
    let cap: u32 = C_BG.0;
    let txt: u32 = C_TEXT.0;
    let brd: u32 = C_CARD_BORDER.0;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            4,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &cap as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &txt as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &brd as *const _ as *const _, 4);
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let state_ptr = cs.lpCreateParams as *mut WindowState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        let st = &mut *state_ptr;
        let rc = st.layout.ramp_edit;
        let edit = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(to_wide("EDIT").as_ptr()),
            PCWSTR(to_wide(&st.draft.char_ramp).as_ptr()),
            WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32),
            rc.left,
            rc.top,
            rc.right - rc.left,
            rc.bottom - rc.top,
            Some(hwnd),
            Some(windows::Win32::UI::WindowsAndMessaging::HMENU(
                ID_RAMP_EDIT as *mut _,
            )),
            None,
            None,
        )
        .unwrap_or(HWND(null_mut()));
        if !edit.0.is_null() {
            let _ = SendMessageW(
                edit,
                WM_SETFONT,
                Some(WPARAM(st.font_mono.0 as usize)),
                Some(LPARAM(1)),
            );
            SetWindowLongPtrW(edit, GWLP_USERDATA, hwnd.0 as isize);
            let prev = SetWindowLongPtrW(
                edit,
                GWLP_WNDPROC,
                ramp_edit_wnd_proc as *const () as isize,
            );
            EDIT_ORIG_PROC.store(prev, Ordering::Relaxed);
        }
        st.ramp_edit = edit;
        return LRESULT(0);
    }

    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WindowState;
    if state_ptr.is_null() {
        return match msg {
            WM_CLOSE => {
                UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::CloseWindow));
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        };
    }
    let st = &mut *state_ptr;

    match msg {
        WM_CLOSE => {
            UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::CloseWindow));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_RETURN.0 {
                handle_click(hwnd, st, HitTarget::Apply);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::CloseWindow));
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => LRESULT(0),
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                    let cursor_id = if st
                        .layout
                        .hit_test(pt.x, pt.y, st.tab, st.history.entries.len(), st.history_scroll)
                        .is_some()
                        || st.active_slider.is_some()
                    {
                        IDC_HAND
                    } else {
                        IDC_ARROW
                    };
                    if let Ok(cur) = LoadCursorW(None, cursor_id) {
                        let _ = SetCursor(Some(cur));
                        return LRESULT(1);
                    }
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            SetTextColor(hdc, C_TEXT);
            SetBkColor(hdc, C_RECESSED);
            LRESULT(st.edit_bg_brush.0 as isize)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == ID_RAMP_EDIT {
                match code {
                    EN_CHANGE if !st.suppress_edit_change => {
                        let txt = get_hwnd_text(st.ramp_edit);
                        st.draft.char_ramp = txt;
                        st.custom_mode_pinned =
                            classify_ramp(&st.draft.char_ramp) == RampPreset::Custom;
                        emit_preview(st);
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    EN_SETFOCUS => {
                        st.edit_focused = true;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    EN_KILLFOCUS => {
                        st.edit_focused = false;
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some(idx) = st.active_slider {
                update_slider_from_x(st, idx, x);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            let new_hover =
                st.layout
                    .hit_test(x, y, st.tab, st.history.entries.len(), st.history_scroll);
            if new_hover != st.hover {
                st.hover = new_hover;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if st.tab == UiTab::History {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                let max_scroll = st.history.entries.len().saturating_sub(HIST_PAGE_ROWS);
                if delta < 0 {
                    st.history_scroll = (st.history_scroll + 1).min(max_scroll);
                } else if delta > 0 {
                    st.history_scroll = st.history_scroll.saturating_sub(1);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hit =
                st.layout
                    .hit_test(x, y, st.tab, st.history.entries.len(), st.history_scroll);
            st.pressed = hit;
            if let Some(HitTarget::Slider(idx)) = hit {
                st.active_slider = Some(idx);
                let _ = SetCapture(hwnd);
                update_slider_from_x(st, idx, x);
                let _ = SetFocus(Some(hwnd));
            } else if hit.is_some() {
                let _ = SetFocus(Some(hwnd));
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if st.active_slider.take().is_some() {
                let _ = ReleaseCapture();
                emit_preview(st);
            }
            let pressed = st.pressed.take();
            let hit =
                st.layout
                    .hit_test(x, y, st.tab, st.history.entries.len(), st.history_scroll);
            if pressed.is_some() && pressed == hit {
                if let Some(target) = hit {
                    handle_click(hwnd, st, target);
                }
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = RECT::default();
            let _ = GetClientRect(hwnd, &mut client);
            let w = (client.right - client.left).max(1);
            let h = (client.bottom - client.top).max(1);

            let mem_dc = CreateCompatibleDC(Some(hdc));
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(mem_dc, HGDIOBJ(bmp.0));

            paint_window(mem_dc, st, client);

            let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn emit_preview(st: &mut WindowState) {
    let mut cfg = st.draft.clone();
    if cfg.char_ramp.trim().is_empty() {
        cfg.char_ramp = RAMP_STANDARD.to_string();
    }
    let cfg = cfg.clamped();
    if cfg != st.last_preview_sent {
        st.last_preview_sent = cfg.clone();
        UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::Preview(Box::new(cfg))));
    }
}

unsafe fn switch_tab(st: &mut WindowState, tab: UiTab) {
    st.tab = tab;
    st.hover = None;
    st.pressed = None;
    if !st.ramp_edit.0.is_null() {
        let cmd = if tab == UiTab::Settings {
            SW_SHOW
        } else {
            SW_HIDE
        };
        let _ = ShowWindow(st.ramp_edit, cmd);
    }
}

unsafe fn handle_click(hwnd: HWND, st: &mut WindowState, target: HitTarget) {
    match target {
        HitTarget::Tab(i) => {
            switch_tab(st, if i == 0 { UiTab::Settings } else { UiTab::History });
        }
        HitTarget::ChooseMedia => {
            if let Some(path) = spawn_file_picker() {
                st.draft.media_path = Some(path);
                emit_preview(st);
            }
        }
        HitTarget::ClearMedia => {
            st.draft.media_path = None;
            emit_preview(st);
        }
        HitTarget::ColorMode(i) => {
            st.draft.color_mode = if i == 0 {
                ColorMode::TrueColor
            } else {
                ColorMode::Monochrome
            };
            emit_preview(st);
        }
        HitTarget::FgColor => {
            if let Some(rgb) = pick_color_dialog(hwnd, st.draft.fg_color) {
                st.draft.fg_color = rgb;
                emit_preview(st);
            }
        }
        HitTarget::BgColor => {
            if let Some(rgb) = pick_color_dialog(hwnd, st.draft.bg_color) {
                st.draft.bg_color = rgb;
                emit_preview(st);
            }
        }
        HitTarget::RampPreset(i) => match i {
            0 => {
                st.custom_mode_pinned = false;
                set_ramp_text(st, RAMP_STANDARD);
                emit_preview(st);
            }
            1 => {
                st.custom_mode_pinned = false;
                set_ramp_text(st, RAMP_DENSE);
                emit_preview(st);
            }
            2 => {
                st.custom_mode_pinned = false;
                set_ramp_text(st, RAMP_BLOCKS);
                emit_preview(st);
            }
            _ => {
                st.custom_mode_pinned = true;
                if !st.ramp_edit.0.is_null() {
                    let _ = SetFocus(Some(st.ramp_edit));
                }
            }
        },
        HitTarget::Slider(_) => {}
        HitTarget::FitMode(i) => {
            st.draft.fit_mode = match i {
                0 => FitMode::Cover,
                1 => FitMode::Contain,
                _ => FitMode::Stretch,
            };
            emit_preview(st);
        }
        HitTarget::Rotation(i) => {
            st.draft.rotation = match i {
                0 => Rotation::Deg0,
                1 => Rotation::Deg90,
                2 => Rotation::Deg180,
                _ => Rotation::Deg270,
            };
            emit_preview(st);
        }
        HitTarget::AutoPause => {
            st.draft.auto_pause = !st.draft.auto_pause;
        }
        HitTarget::StartWithWindows => {
            st.start_with_windows = !st.start_with_windows;
        }
        HitTarget::Apply => {
            st.draft.char_ramp = get_hwnd_text(st.ramp_edit);
            if st.draft.char_ramp.trim().is_empty() {
                set_ramp_text(st, RAMP_STANDARD);
            }
            if st.start_with_windows != st.active_start_with_windows {
                if let Err(err) = crate::win32::set_startup_enabled(st.start_with_windows) {
                    crate::win32::show_error_box("Startup Setting Error", &err);
                    st.start_with_windows = st.active_start_with_windows;
                } else {
                    st.active_start_with_windows = st.start_with_windows;
                }
            }
            let cfg = st.draft.clone().clamped();
            st.draft = cfg.clone();
            st.last_preview_sent = cfg.clone();
            UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::Apply(Box::new(cfg))));
        }
        HitTarget::Reset => {
            let kept_media = st.draft.media_path.clone();
            st.draft = AppConfig {
                media_path: kept_media,
                ..Default::default()
            };
            st.custom_mode_pinned = false;
            set_ramp_text(st, &st.draft.char_ramp.clone());
            emit_preview(st);
        }
        HitTarget::Quit => {
            UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::Quit));
        }
        HitTarget::HistorySelectAll => {
            let all_selected = !st.selected_history.is_empty()
                && st.selected_history.iter().all(|&b| b);
            st.selected_history.fill(!all_selected);
        }
        HitTarget::HistoryDeleteSelected => {
            let indices: Vec<usize> = st
                .selected_history
                .iter()
                .enumerate()
                .filter_map(|(i, &sel)| sel.then_some(i))
                .collect();
            if !indices.is_empty() {
                UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::DeleteHistory(indices)));
            }
        }
        HitTarget::HistoryClearAll => {
            if !st.history.entries.is_empty() {
                UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::ClearHistory));
            }
        }
        HitTarget::HistoryCheck(idx) => {
            if let Some(sel) = st.selected_history.get_mut(idx) {
                *sel = !*sel;
            }
        }
        HitTarget::HistoryDeleteOne(idx) => {
            if idx < st.history.entries.len() {
                UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::DeleteHistory(vec![idx])));
            }
        }
        HitTarget::HistoryLoad(idx) => {
            if let Some(entry) = st.history.entries.get(idx).cloned() {
                st.draft = entry.config.clone().clamped();
                st.custom_mode_pinned = classify_ramp(&st.draft.char_ramp) == RampPreset::Custom;
                let ramp = st.draft.char_ramp.clone();
                set_ramp_text(st, &ramp);
                switch_tab(st, UiTab::Settings);
                let cfg = st.draft.clone();
                st.last_preview_sent = cfg.clone();
                UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::Apply(Box::new(cfg))));
            }
        }
    }
}

unsafe fn set_ramp_text(st: &mut WindowState, text: &str) {
    st.draft.char_ramp = text.to_string();
    if !st.ramp_edit.0.is_null() {
        st.suppress_edit_change = true;
        set_hwnd_text(st.ramp_edit, text);
        st.suppress_edit_change = false;
    }
}

fn update_slider_from_x(st: &mut WindowState, idx: usize, x: i32) {
    let track = st.layout.slider_tracks[idx];
    let t = ((x - track.left) as f32 / (track.right - track.left).max(1) as f32).clamp(0.0, 1.0);
    match idx {
        0 => st.draft.cell_size = cell_from_t(t),
        1 => st.draft.brightness = brightness_from_t(t),
        2 => st.draft.contrast = contrast_from_t(t),
        _ => st.draft.fps_cap = fps_from_t(t),
    }
}

unsafe fn paint_window(hdc: HDC, st: &WindowState, client: RECT) {
    let l = &st.layout;
    fill_solid(hdc, client, C_BG);
    SetBkMode(hdc, TRANSPARENT);

    // Header
    draw_round_rect(hdc, l.badge, l.s(8), C_BTN, C_BTN_BORDER);
    let badge_font = make_ui_font(l.s(11), FW_BOLD.0 as i32, "Consolas");
    draw_text(
        hdc,
        l.badge,
        "ASCII",
        badge_font,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
    let _ = DeleteObject(HGDIOBJ(badge_font.0));

    draw_text(
        hdc,
        l.title,
        "Chiselith Settings",
        st.font_title,
        C_TEXT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_header_status(hdc, st);
    draw_segmented(
        hdc,
        st,
        l.tab_seg,
        &["Settings", "History"],
        usize::from(st.tab == UiTab::History),
        HitTarget::Tab,
    );
    draw_hline(hdc, l.s(16), l.s(464), l.divider_y, C_DIVIDER);

    if st.tab == UiTab::History {
        paint_history_tab(hdc, st);
        return;
    }

    // Cards background
    for card in l.cards {
        draw_round_rect(hdc, card, l.s(10), C_CARD, C_CARD_BORDER);
    }

    // 1. Media Source
    draw_card_title(hdc, st, l.cards[0], "Media Source");
    let choose_bg = if st.hover == Some(HitTarget::ChooseMedia) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.choose_media, l.s(7), choose_bg, C_BTN_BORDER);
    let mut choose_txt = l.choose_media;
    choose_txt.left += l.s(30);
    draw_upload_icon(
        hdc,
        l.choose_media.left + l.s(14),
        (l.choose_media.top + l.choose_media.bottom) / 2,
        l.s(1),
        C_MUTED,
    );
    draw_text(
        hdc,
        choose_txt,
        "Choose Media (JPG, PNG, MP4)",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let clear_bg = if st.hover == Some(HitTarget::ClearMedia) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.clear_media, l.s(7), clear_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.clear_media,
        "Clear",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    draw_round_rect(hdc, l.media_pill, l.s(6), C_RECESSED, C_RECESSED_BORDER);
    let mut pill_txt = l.media_pill;
    pill_txt.left += l.s(10);
    pill_txt.right -= l.s(10);
    let summary = format_media_summary(st.draft.media_path.as_deref());
    draw_text(
        hdc,
        pill_txt,
        &summary,
        st.font_small,
        C_MUTED,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    // 2. Color & Appearance
    draw_card_title(hdc, st, l.cards[1], "Color & Appearance");
    draw_row_label(hdc, st, l.s(28), l.color_seg.top, l.s(26), "Color Mode");
    let color_idx = usize::from(st.draft.color_mode == ColorMode::Monochrome);
    draw_segmented(
        hdc,
        st,
        l.color_seg,
        &["True Color", "Monochrome"],
        color_idx,
        HitTarget::ColorMode,
    );

    let fg_dim = st.draft.color_mode == ColorMode::TrueColor;
    let fg_label_col = if fg_dim { C_DIM } else { C_MUTED };
    draw_row_label_color(hdc, st, l.s(28), l.s(232), l.s(24), "Glyph Color", fg_label_col);
    draw_round_rect(
        hdc,
        l.fg_swatch,
        l.s(6),
        rgb_to_colorref(st.draft.fg_color),
        if st.hover == Some(HitTarget::FgColor) {
            C_ACCENT
        } else {
            C_BTN_BORDER
        },
    );
    draw_round_rect(
        hdc,
        l.fg_hex,
        l.s(6),
        C_RECESSED,
        if st.hover == Some(HitTarget::FgColor) {
            C_ACCENT
        } else {
            C_RECESSED_BORDER
        },
    );
    draw_text(
        hdc,
        l.fg_hex,
        &rgb_hex(st.draft.fg_color),
        st.font_small,
        if fg_dim { C_MUTED } else { C_TEXT },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    draw_row_label(hdc, st, l.s(250), l.s(232), l.s(24), "Background");
    draw_round_rect(
        hdc,
        l.bg_swatch,
        l.s(6),
        rgb_to_colorref(st.draft.bg_color),
        if st.hover == Some(HitTarget::BgColor) {
            C_ACCENT
        } else {
            C_BTN_BORDER
        },
    );
    draw_round_rect(
        hdc,
        l.bg_hex,
        l.s(6),
        C_RECESSED,
        if st.hover == Some(HitTarget::BgColor) {
            C_ACCENT
        } else {
            C_RECESSED_BORDER
        },
    );
    draw_text(
        hdc,
        l.bg_hex,
        &rgb_hex(st.draft.bg_color),
        st.font_small,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    // 3. ASCII Character Set
    draw_card_title(hdc, st, l.cards[2], "ASCII Character Set");
    draw_row_label(hdc, st, l.s(28), l.ramp_seg.top, l.s(26), "Ramp Type");
    let preset = if st.custom_mode_pinned {
        RampPreset::Custom
    } else {
        classify_ramp(&st.draft.char_ramp)
    };
    let ramp_idx = match preset {
        RampPreset::Standard => 0,
        RampPreset::Dense => 1,
        RampPreset::Blocks => 2,
        RampPreset::Custom => 3,
    };
    draw_segmented(
        hdc,
        st,
        l.ramp_seg,
        &["Standard", "Dense", "Blocks", "Custom"],
        ramp_idx,
        HitTarget::RampPreset,
    );
    draw_row_label(hdc, st, l.s(28), l.s(330), l.s(24), "Character Ramp");
    let frame_border = if st.edit_focused {
        C_ACCENT
    } else {
        C_RECESSED_BORDER
    };
    draw_round_rect(hdc, l.ramp_frame, l.s(6), C_RECESSED, frame_border);

    // 4. Adjustments
    draw_card_title(hdc, st, l.cards[3], "Adjustments");
    let sliders: [(&str, f32, String); 4] = [
        (
            "Cell Size",
            ((st.draft.cell_size - 2.0) / 46.0).clamp(0.0, 1.0),
            format!("{} px", st.draft.cell_size.round() as i32),
        ),
        (
            "Brightness",
            (st.draft.brightness + 0.5).clamp(0.0, 1.0),
            format!("{:+.2}", st.draft.brightness),
        ),
        (
            "Contrast",
            ((st.draft.contrast - 0.2) / 2.8).clamp(0.0, 1.0),
            format!("{:.2}x", st.draft.contrast),
        ),
        (
            "Video FPS",
            ((st.draft.fps_cap as f32 - 5.0) / 55.0).clamp(0.0, 1.0),
            format!("{} fps", st.draft.fps_cap),
        ),
    ];
    for (idx, (label, t, val_text)) in sliders.iter().enumerate() {
        let row_y = l.slider_rows[idx];
        draw_slider_icon(hdc, idx, l.s(34), row_y + l.s(11), l.s(1), C_MUTED);
        draw_row_label(hdc, st, l.s(48), row_y, l.s(22), label);
        let tr = l.slider_tracks[idx];
        draw_round_rect(hdc, tr, l.s(4), C_TRACK, C_TRACK);
        let knob_x = tr.left + ((tr.right - tr.left) as f32 * *t).round() as i32;
        if knob_x > tr.left {
            let filled = RECT {
                left: tr.left,
                top: tr.top,
                right: knob_x.min(tr.right),
                bottom: tr.bottom,
            };
            draw_round_rect(hdc, filled, l.s(4), C_ACCENT, C_ACCENT);
        }
        let active = st.hover == Some(HitTarget::Slider(idx)) || st.active_slider == Some(idx);
        let kr = if active { l.s(6) } else { l.s(5) };
        let cy = (tr.top + tr.bottom) / 2;
        draw_circle(
            hdc,
            knob_x,
            cy,
            kr,
            if active { C_WHITE } else { C_ACCENT_LIGHT },
            C_ACCENT,
        );
        draw_text(
            hdc,
            l.slider_vals[idx],
            val_text,
            st.font_small,
            C_TEXT,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }

    // 5. Display & Layout
    draw_card_title(hdc, st, l.cards[4], "Display & Layout");
    draw_fit_icon(hdc, l.s(34), l.fit_seg.top + l.s(13), l.s(1), C_MUTED);
    draw_row_label(hdc, st, l.s(48), l.fit_seg.top, l.s(26), "Fit Mode");
    let fit_idx = match st.draft.fit_mode {
        FitMode::Cover => 0,
        FitMode::Contain => 1,
        FitMode::Stretch => 2,
    };
    draw_segmented(
        hdc,
        st,
        l.fit_seg,
        &["Cover", "Contain", "Stretch"],
        fit_idx,
        HitTarget::FitMode,
    );

    draw_rot_icon(hdc, l.s(34), l.rot_seg.top + l.s(13), l.s(1), C_MUTED);
    draw_row_label(hdc, st, l.s(48), l.rot_seg.top, l.s(26), "Rotation");
    let rot_idx = match st.draft.rotation {
        Rotation::Deg0 => 0,
        Rotation::Deg90 => 1,
        Rotation::Deg180 => 2,
        Rotation::Deg270 => 3,
    };
    draw_segmented(
        hdc,
        st,
        l.rot_seg,
        &["0\u{00B0}", "90\u{00B0}", "180\u{00B0}", "270\u{00B0}"],
        rot_idx,
        HitTarget::Rotation,
    );

    // 6. Preferences & Settings
    draw_card_title(hdc, st, l.cards[5], "Preferences & Settings");
    draw_toggle_row(
        hdc,
        st,
        l.toggle_pill,
        st.draft.auto_pause,
        st.hover == Some(HitTarget::AutoPause),
        "Auto-pause on fullscreen app or lock",
    );
    draw_toggle_row(
        hdc,
        st,
        l.startup_pill,
        st.start_with_windows,
        st.hover == Some(HitTarget::StartWithWindows),
        "Start with Windows (minimized in tray)",
    );

    // Bottom Action Bar
    let apply_bg = if st.pressed == Some(HitTarget::Apply) {
        C_APPLY_PRESS
    } else if st.hover == Some(HitTarget::Apply) {
        C_APPLY_HOVER
    } else {
        C_APPLY
    };
    draw_round_rect(hdc, l.apply_btn, l.s(8), apply_bg, apply_bg);
    let apply_cx = (l.apply_btn.left + l.apply_btn.right) / 2;
    let apply_cy = (l.apply_btn.top + l.apply_btn.bottom) / 2;
    draw_checkmark(hdc, apply_cx - l.s(54), apply_cy, l.s(1).max(2), C_APPLY_TEXT);
    let mut apply_txt = l.apply_btn;
    apply_txt.left += l.s(18);
    draw_text(
        hdc,
        apply_txt,
        "Apply Settings",
        st.font_bold,
        C_APPLY_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let reset_bg = if st.hover == Some(HitTarget::Reset) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.reset_btn, l.s(8), reset_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.reset_btn,
        "Reset Defaults",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let quit_bg = if st.hover == Some(HitTarget::Quit) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.quit_btn, l.s(8), quit_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.quit_btn,
        "Quit",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn paint_history_tab(hdc: HDC, st: &WindowState) {
    let l = &st.layout;
    let total = st.history.entries.len();
    let sel_count = st.selected_history.iter().filter(|&&b| b).count();

    draw_round_rect(hdc, l.hist_bar, l.s(10), C_CARD, C_CARD_BORDER);
    let title_rc = RECT {
        left: l.hist_bar.left + l.s(12),
        top: l.hist_bar.top,
        right: l.hist_select_all.left - l.s(6),
        bottom: l.hist_bar.bottom,
    };
    draw_text(
        hdc,
        title_rc,
        &format!("Saved Wallpapers ({total})"),
        st.font_card,
        C_TEXT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let all_sel = total > 0 && sel_count == total;
    let sel_bg = if st.hover == Some(HitTarget::HistorySelectAll) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.hist_select_all, l.s(6), sel_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.hist_select_all,
        if all_sel { "Unselect" } else { "Select All" },
        st.font_small,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let del_bg = if sel_count == 0 {
        C_RECESSED
    } else if st.hover == Some(HitTarget::HistoryDeleteSelected) {
        C_DANGER_HOVER
    } else {
        C_DANGER
    };
    let del_border = if sel_count == 0 { C_RECESSED_BORDER } else { del_bg };
    draw_round_rect(hdc, l.hist_delete_sel, l.s(6), del_bg, del_border);
    let del_lbl = if sel_count > 0 {
        format!("Delete ({sel_count})")
    } else {
        "Delete".to_string()
    };
    draw_text(
        hdc,
        l.hist_delete_sel,
        &del_lbl,
        st.font_small,
        if sel_count > 0 { C_WHITE } else { C_DIM },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let clr_bg = if st.hover == Some(HitTarget::HistoryClearAll) && total > 0 {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.hist_clear_all, l.s(6), clr_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.hist_clear_all,
        "Clear",
        st.font_small,
        if total > 0 { C_TEXT } else { C_DIM },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    draw_round_rect(hdc, l.hist_list_card, l.s(10), C_CARD, C_CARD_BORDER);
    if total == 0 {
        let empty_rc = RECT {
            left: l.hist_list_card.left + l.s(20),
            top: l.hist_list_card.top + l.s(180),
            right: l.hist_list_card.right - l.s(20),
            bottom: l.hist_list_card.top + l.s(210),
        };
        draw_text(
            hdc,
            empty_rc,
            "No wallpapers saved in history yet.",
            st.font_normal,
            C_TEXT,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        let hint_rc = RECT {
            left: empty_rc.left,
            top: empty_rc.bottom + l.s(4),
            right: empty_rc.right,
            bottom: empty_rc.bottom + l.s(28),
        };
        draw_text(
            hdc,
            hint_rc,
            "Click Apply Settings on any image or video to save it here.",
            st.font_small,
            C_MUTED,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    } else {
        let end = (st.history_scroll + HIST_PAGE_ROWS).min(total);
        for (vis, idx) in (st.history_scroll..end).enumerate() {
            let entry = &st.history.entries[idx];
            let (row, chk, del) = l.hist_row_rects(vis);
            let is_active = st.draft.media_path.as_ref() == Some(&entry.path);
            let hovered_row = matches!(
                st.hover,
                Some(HitTarget::HistoryLoad(i) | HitTarget::HistoryCheck(i) | HitTarget::HistoryDeleteOne(i)) if i == idx
            );
            let row_bg = if hovered_row { C_BTN } else { C_RECESSED };
            let row_border = if is_active { C_ACCENT } else { C_RECESSED_BORDER };
            draw_round_rect(hdc, row, l.s(8), row_bg, row_border);

            let checked = st.selected_history.get(idx).copied().unwrap_or(false);
            let chk_bg = if checked { C_ACCENT } else { C_CARD };
            let chk_border = if st.hover == Some(HitTarget::HistoryCheck(idx)) || checked {
                C_ACCENT
            } else {
                C_BTN_BORDER
            };
            draw_round_rect(hdc, chk, l.s(4), chk_bg, chk_border);
            if checked {
                draw_checkmark(
                    hdc,
                    (chk.left + chk.right) / 2,
                    (chk.top + chk.bottom) / 2,
                    l.s(1),
                    C_WHITE,
                );
            }

            let badge = RECT {
                left: chk.right + l.s(10),
                top: row.top + l.s(10),
                right: chk.right + l.s(44),
                bottom: row.top + l.s(28),
            };
            let badge_col = if entry.is_video { C_AMBER } else { C_ACCENT };
            draw_round_rect(hdc, badge, l.s(5), C_CARD, badge_col);
            draw_text(
                hdc,
                badge,
                if entry.is_video { "VID" } else { "IMG" },
                st.font_small,
                badge_col,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );

            let fname = entry
                .path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Unknown");
            let missing = !entry.path.is_file();
            let title_text = if missing {
                format!("{fname}  (missing)")
            } else {
                fname.to_string()
            };
            let name_rc = RECT {
                left: badge.right + l.s(8),
                top: row.top + l.s(7),
                right: del.left - l.s(8),
                bottom: row.top + l.s(28),
            };
            draw_text(
                hdc,
                name_rc,
                &title_text,
                st.font_bold,
                if missing { C_AMBER } else { C_TEXT },
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );

            let mode_s = if entry.config.color_mode == ColorMode::TrueColor {
                "True Color"
            } else {
                "Mono"
            };
            let rot_s = match entry.config.rotation {
                Rotation::Deg0 => "0\u{00B0}",
                Rotation::Deg90 => "90\u{00B0}",
                Rotation::Deg180 => "180\u{00B0}",
                Rotation::Deg270 => "270\u{00B0}",
            };
            let meta_line = format!(
                "{mode_s} \u{2022} {}px \u{2022} {rot_s} \u{2022} {}",
                entry.config.cell_size.round() as i32,
                format_bytes(entry.file_size)
            );
            let meta_rc = RECT {
                left: badge.left,
                top: row.top + l.s(29),
                right: del.left - l.s(8),
                bottom: row.top + l.s(47),
            };
            draw_text(
                hdc,
                meta_rc,
                &meta_line,
                st.font_small,
                C_MUTED,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );

            let del_row_bg = if st.hover == Some(HitTarget::HistoryDeleteOne(idx)) {
                C_DANGER
            } else {
                C_BTN
            };
            draw_round_rect(hdc, del, l.s(6), del_row_bg, C_BTN_BORDER);
            let cx = (del.left + del.right) / 2;
            let cy = (del.top + del.bottom) / 2;
            let d = l.s(4).max(3);
            let x_col = if st.hover == Some(HitTarget::HistoryDeleteOne(idx)) {
                C_WHITE
            } else {
                C_MUTED
            };
            draw_stroke(hdc, &[(cx - d, cy - d), (cx + d, cy + d)], 1, x_col);
            draw_stroke(hdc, &[(cx + d, cy - d), (cx - d, cy + d)], 1, x_col);
        }

        if total > HIST_PAGE_ROWS {
            let foot_rc = RECT {
                left: l.hist_list_card.left + l.s(12),
                top: l.hist_list_card.bottom - l.s(24),
                right: l.hist_list_card.right - l.s(12),
                bottom: l.hist_list_card.bottom - l.s(4),
            };
            draw_text(
                hdc,
                foot_rc,
                &format!(
                    "Showing {}-{} of {total} (scroll wheel for more)",
                    st.history_scroll + 1,
                    end
                ),
                st.font_small,
                C_DIM,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    let back_bg = if st.hover == Some(HitTarget::Tab(0)) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.hist_back_btn, l.s(8), back_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.hist_back_btn,
        "Back to Settings",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let quit_bg = if st.hover == Some(HitTarget::Quit) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, l.quit_btn, l.s(8), quit_bg, C_BTN_BORDER);
    draw_text(
        hdc,
        l.quit_btn,
        "Quit",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn measure_text_width(hdc: HDC, font: HFONT, text: &str) -> i32 {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return 0;
    }
    let old_font = SelectObject(hdc, HGDIOBJ(font.0));
    let mut rc = RECT::default();
    let _ = DrawTextW(
        hdc,
        &mut wide,
        &mut rc,
        DT_LEFT | DT_SINGLELINE | DT_CALCRECT | DT_NOPREFIX,
    );
    SelectObject(hdc, old_font);
    rc.right - rc.left
}

unsafe fn draw_header_status(hdc: HDC, st: &WindowState) {
    let l = &st.layout;
    let dirty =
        st.draft != st.active_snapshot || st.start_with_windows != st.active_start_with_windows;
    let (dot_col, state_label) = if st.has_error {
        (C_AMBER, "Error")
    } else if dirty {
        (C_AMBER, "Unsaved")
    } else {
        (C_GREEN, "Running")
    };

    let dot_r = l.s(3).max(3);
    let state_w = measure_text_width(hdc, st.font_small, state_label);
    let badge_reserved = l.s(10) + dot_r * 2 + l.s(6) + state_w;
    let prefix = format!("Monitors: {} | {}", st.monitor_count, st.status_text);
    let prefix_w = measure_text_width(hdc, st.font_small, &prefix);
    let prefix_max_right = (l.subtitle.right - badge_reserved).max(l.subtitle.left + l.s(40));
    let prefix_rc = RECT {
        left: l.subtitle.left,
        top: l.subtitle.top,
        right: prefix_max_right,
        bottom: l.subtitle.bottom,
    };
    draw_text(
        hdc,
        prefix_rc,
        &prefix,
        st.font_small,
        C_MUTED,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let dot_x = (l.subtitle.left + prefix_w).min(prefix_max_right) + l.s(10);
    let dot_y = (l.subtitle.top + l.subtitle.bottom) / 2;
    draw_circle(hdc, dot_x, dot_y, dot_r, dot_col, dot_col);
    let badge_rect = RECT {
        left: dot_x + dot_r + l.s(5),
        top: l.subtitle.top,
        right: l.subtitle.right,
        bottom: l.subtitle.bottom,
    };
    draw_text(
        hdc,
        badge_rect,
        state_label,
        st.font_small,
        dot_col,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn draw_card_title(hdc: HDC, st: &WindowState, card: RECT, title: &str) {
    let rc = RECT {
        left: card.left + st.layout.s(12),
        top: card.top + st.layout.s(8),
        right: card.right - st.layout.s(12),
        bottom: card.top + st.layout.s(26),
    };
    draw_text(
        hdc,
        rc,
        title,
        st.font_card,
        C_TEXT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn draw_toggle_row(
    hdc: HDC,
    st: &WindowState,
    pill: RECT,
    enabled: bool,
    hovered: bool,
    label: &str,
) {
    let l = &st.layout;
    let pill_bg = if enabled { C_ACCENT } else { C_TRACK };
    draw_round_rect(
        hdc,
        pill,
        pill.bottom - pill.top,
        pill_bg,
        if hovered { C_ACCENT_LIGHT } else { pill_bg },
    );
    let knob_cx = if enabled {
        pill.right - l.s(9)
    } else {
        pill.left + l.s(9)
    };
    let knob_cy = (pill.top + pill.bottom) / 2;
    draw_circle(hdc, knob_cx, knob_cy, l.s(6), C_WHITE, C_WHITE);
    let lbl_rc = RECT {
        left: pill.right + l.s(10),
        top: pill.top - l.s(2),
        right: l.cards[5].right - l.s(12),
        bottom: pill.bottom + l.s(2),
    };
    draw_text(
        hdc,
        lbl_rc,
        label,
        st.font_normal,
        C_TEXT,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn draw_row_label(hdc: HDC, st: &WindowState, x: i32, y: i32, h: i32, text: &str) {
    draw_row_label_color(hdc, st, x, y, h, text, C_MUTED);
}

unsafe fn draw_row_label_color(
    hdc: HDC,
    st: &WindowState,
    x: i32,
    y: i32,
    h: i32,
    text: &str,
    color: COLORREF,
) {
    let rc = RECT {
        left: x,
        top: y,
        right: st.layout.s(134),
        bottom: y + h,
    };
    draw_text(
        hdc,
        rc,
        text,
        st.font_small,
        color,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn draw_segmented<F: Fn(usize) -> HitTarget>(
    hdc: HDC,
    st: &WindowState,
    container: RECT,
    labels: &[&str],
    selected: usize,
    make_target: F,
) {
    let l = &st.layout;
    draw_round_rect(hdc, container, l.s(6), C_RECESSED, C_RECESSED_BORDER);
    for (i, label) in labels.iter().enumerate() {
        let seg = l.seg_rect(container, labels.len(), i);
        let target = make_target(i);
        if i == selected {
            draw_round_rect(hdc, seg, l.s(5), C_ACCENT, C_ACCENT);
        } else if st.hover == Some(target) {
            draw_round_rect(hdc, seg, l.s(5), C_BTN, C_BTN);
        }
        draw_text(
            hdc,
            seg,
            label,
            if i == selected { st.font_bold } else { st.font_small },
            if i == selected { C_WHITE } else { C_MUTED },
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

unsafe fn fill_solid(hdc: HDC, rc: RECT, color: COLORREF) {
    let br = CreateSolidBrush(color);
    FillRect(hdc, &rc, br);
    let _ = DeleteObject(HGDIOBJ(br.0));
}

unsafe fn draw_round_rect(hdc: HDC, rc: RECT, radius: i32, fill: COLORREF, border: COLORREF) {
    let br = CreateSolidBrush(fill);
    let pen = if fill == border {
        CreatePen(PS_NULL, 0, border)
    } else {
        CreatePen(PS_SOLID, 1, border)
    };
    let old_br = SelectObject(hdc, HGDIOBJ(br.0));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_br);
    let _ = DeleteObject(HGDIOBJ(pen.0));
    let _ = DeleteObject(HGDIOBJ(br.0));
}

unsafe fn draw_circle(hdc: HDC, cx: i32, cy: i32, r: i32, fill: COLORREF, border: COLORREF) {
    let br = CreateSolidBrush(fill);
    let pen = CreatePen(PS_SOLID, 1, border);
    let old_br = SelectObject(hdc, HGDIOBJ(br.0));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_br);
    let _ = DeleteObject(HGDIOBJ(pen.0));
    let _ = DeleteObject(HGDIOBJ(br.0));
}

unsafe fn draw_hline(hdc: HDC, x1: i32, x2: i32, y: i32, color: COLORREF) {
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = MoveToEx(hdc, x1, y, None);
    let _ = LineTo(hdc, x2, y);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

unsafe fn draw_stroke(hdc: HDC, pts: &[(i32, i32)], width: i32, color: COLORREF) {
    if pts.len() < 2 {
        return;
    }
    let pen = CreatePen(PS_SOLID, width, color);
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = MoveToEx(hdc, pts[0].0, pts[0].1, None);
    for &(x, y) in &pts[1..] {
        let _ = LineTo(hdc, x, y);
    }
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

unsafe fn draw_checkmark(hdc: HDC, x: i32, y: i32, w: i32, color: COLORREF) {
    let s = w.max(1);
    draw_stroke(
        hdc,
        &[(x - 4 * s, y), (x - s, y + 3 * s), (x + 5 * s, y - 3 * s)],
        2,
        color,
    );
}

unsafe fn draw_upload_icon(hdc: HDC, cx: i32, cy: i32, unit: i32, color: COLORREF) {
    let u = unit.max(1);
    draw_stroke(hdc, &[(cx, cy + 2 * u), (cx, cy - 5 * u)], 1, color);
    draw_stroke(
        hdc,
        &[(cx - 3 * u, cy - 2 * u), (cx, cy - 5 * u), (cx + 3 * u, cy - 2 * u)],
        1,
        color,
    );
    draw_stroke(
        hdc,
        &[
            (cx - 5 * u, cy + 2 * u),
            (cx - 5 * u, cy + 5 * u),
            (cx + 5 * u, cy + 5 * u),
            (cx + 5 * u, cy + 2 * u),
        ],
        1,
        color,
    );
}

unsafe fn draw_slider_icon(hdc: HDC, idx: usize, cx: i32, cy: i32, unit: i32, color: COLORREF) {
    let u = unit.max(1);
    match idx {
        0 => {
            // Cell size grid icon
            draw_round_rect(
                hdc,
                RECT {
                    left: cx - 5 * u,
                    top: cy - 5 * u,
                    right: cx + 5 * u,
                    bottom: cy + 5 * u,
                },
                2 * u,
                C_CARD,
                color,
            );
            draw_stroke(hdc, &[(cx, cy - 4 * u), (cx, cy + 4 * u)], 1, color);
            draw_stroke(hdc, &[(cx - 4 * u, cy), (cx + 4 * u, cy)], 1, color);
        }
        1 => {
            // Brightness sun icon
            draw_circle(hdc, cx, cy, 3 * u, C_CARD, color);
            for (dx, dy) in [(0, -5), (0, 5), (-5, 0), (5, 0)] {
                draw_stroke(
                    hdc,
                    &[(cx + dx * u, cy + dy * u), (cx + (dx * 6 / 5) * u, cy + (dy * 6 / 5) * u)],
                    1,
                    color,
                );
            }
        }
        2 => {
            // Contrast half-circle icon
            draw_circle(hdc, cx, cy, 4 * u, C_CARD, color);
            draw_stroke(hdc, &[(cx, cy - 4 * u), (cx, cy + 4 * u)], 1, color);
        }
        _ => {
            // Video FPS frame icon
            draw_round_rect(
                hdc,
                RECT {
                    left: cx - 5 * u,
                    top: cy - 4 * u,
                    right: cx + 5 * u,
                    bottom: cy + 4 * u,
                },
                2 * u,
                C_CARD,
                color,
            );
            draw_stroke(
                hdc,
                &[(cx - u, cy - 2 * u), (cx + 2 * u, cy), (cx - u, cy + 2 * u)],
                1,
                color,
            );
        }
    }
}

unsafe fn draw_fit_icon(hdc: HDC, cx: i32, cy: i32, unit: i32, color: COLORREF) {
    let u = unit.max(1);
    draw_stroke(
        hdc,
        &[(cx - 5 * u, cy - 2 * u), (cx - 5 * u, cy - 5 * u), (cx - 2 * u, cy - 5 * u)],
        1,
        color,
    );
    draw_stroke(
        hdc,
        &[(cx + 2 * u, cy - 5 * u), (cx + 5 * u, cy - 5 * u), (cx + 5 * u, cy - 2 * u)],
        1,
        color,
    );
    draw_stroke(
        hdc,
        &[(cx - 5 * u, cy + 2 * u), (cx - 5 * u, cy + 5 * u), (cx - 2 * u, cy + 5 * u)],
        1,
        color,
    );
    draw_stroke(
        hdc,
        &[(cx + 2 * u, cy + 5 * u), (cx + 5 * u, cy + 5 * u), (cx + 5 * u, cy + 2 * u)],
        1,
        color,
    );
}

unsafe fn draw_rot_icon(hdc: HDC, cx: i32, cy: i32, unit: i32, color: COLORREF) {
    let u = unit.max(1);
    draw_circle(hdc, cx, cy, 4 * u, C_CARD, color);
    draw_stroke(
        hdc,
        &[(cx + 2 * u, cy - 5 * u), (cx + 4 * u, cy - 3 * u), (cx + u, cy - 2 * u)],
        1,
        color,
    );
}

unsafe fn draw_text(
    hdc: HDC,
    mut rc: RECT,
    text: &str,
    font: HFONT,
    color: COLORREF,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    let old_font = SelectObject(hdc, HGDIOBJ(font.0));
    SetTextColor(hdc, color);
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if !wide.is_empty() {
        let _ = DrawTextW(hdc, &mut wide, &mut rc, flags | DT_NOPREFIX);
    }
    SelectObject(hdc, old_font);
}

fn classify_ramp(ramp: &str) -> RampPreset {
    if ramp == RAMP_STANDARD {
        RampPreset::Standard
    } else if ramp == RAMP_DENSE {
        RampPreset::Dense
    } else if ramp == RAMP_BLOCKS {
        RampPreset::Blocks
    } else {
        RampPreset::Custom
    }
}

fn format_media_summary(path: Option<&Path>) -> String {
    let Some(p) = path else {
        return "Selected: No media selected".to_string();
    };
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Unknown");
    let ext = p
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = match ext.as_str() {
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "gif" => "Video",
        _ => "Image",
    };
    if let Ok(meta) = std::fs::metadata(p) {
        format!("Selected: {name} \u{2022} {kind} ({})", format_bytes(meta.len()))
    } else {
        format!("Selected: {name} \u{2022} {kind}")
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn cell_from_t(t: f32) -> f32 {
    (2.0 + t.clamp(0.0, 1.0) * 46.0).round()
}

fn brightness_from_t(t: f32) -> f32 {
    ((t.clamp(0.0, 1.0) - 0.5) * 100.0).round() / 100.0
}

fn contrast_from_t(t: f32) -> f32 {
    ((0.2 + t.clamp(0.0, 1.0) * 2.8) * 100.0).round() / 100.0
}

fn fps_from_t(t: f32) -> u32 {
    (5.0 + t.clamp(0.0, 1.0) * 55.0).round() as u32
}

fn rgb_to_colorref(rgb: [f32; 3]) -> COLORREF {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0) as u32;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0) as u32;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0) as u32;
    COLORREF(r | (g << 8) | (b << 16))
}

fn rgb_hex(rgb: [f32; 3]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn pick_color_dialog(owner: HWND, current: [f32; 3]) -> Option<[f32; 3]> {
    let mut custom = [COLORREF(0); 16];
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: owner,
        rgbResult: rgb_to_colorref(current),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    if unsafe { ChooseColorW(&mut cc) }.as_bool() {
        let c = cc.rgbResult.0;
        Some([
            (c & 0xFF) as f32 / 255.0,
            ((c >> 8) & 0xFF) as f32 / 255.0,
            ((c >> 16) & 0xFF) as f32 / 255.0,
        ])
    } else {
        None
    }
}

// Run file dialog in a short-lived child process so shell32/OneDrive DLLs never bloat main RAM.
fn spawn_file_picker() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut cmd = Command::new(exe);
    cmd.arg("--pick-file");
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if line.is_empty() {
        None
    } else {
        Some(PathBuf::from(line))
    }
}

pub fn run_file_picker_and_print() {
    let filter: Vec<u16> =
        "Media Files\0*.jpg;*.jpeg;*.png;*.mp4;*.mkv;*.webm;*.mov;*.avi;*.gif\0All Files\0*.*\0\0"
            .encode_utf16()
            .collect();
    let mut file_buf = vec![0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        let len = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        let path = String::from_utf16_lossy(&file_buf[..len]);
        println!("{path}");
    }
}

fn make_ui_font(height: i32, weight: i32, face: &str) -> HFONT {
    unsafe {
        CreateFontW(
            -height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(to_wide(face).as_ptr()),
        )
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

unsafe fn set_hwnd_text(hwnd: HWND, text: &str) {
    let _ = SetWindowTextW(hwnd, PCWSTR(to_wide(text).as_ptr()));
}

unsafe fn get_hwnd_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let read = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..read.max(0) as usize])
}

static EDIT_ORIG_PROC: AtomicIsize = AtomicIsize::new(0);

unsafe extern "system" fn ramp_edit_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let vk = wparam.0 as u16;
    if msg == WM_KEYDOWN && (vk == VK_RETURN.0 || vk == VK_ESCAPE.0) {
        let parent = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
        if !parent.0.is_null() {
            let _ = PostMessageW(Some(parent), WM_KEYDOWN, wparam, lparam);
        }
        return LRESULT(0);
    }
    if msg == WM_CHAR && (wparam.0 == 13 || wparam.0 == 27) {
        return LRESULT(0);
    }
    let orig = EDIT_ORIG_PROC.load(Ordering::Relaxed);
    let proc: WNDPROC = std::mem::transmute(orig);
    CallWindowProcW(proc, hwnd, msg, wparam, lparam)
}

fn build_tray_icon() -> Result<Icon, String> {
    let rgba = include_bytes!("../assets/tray_32.rgba");
    Icon::from_rgba(rgba.to_vec(), 32, 32)
        .map_err(|e| format!("Icon::from_rgba failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_presets_classify_cleanly() {
        assert_eq!(classify_ramp(RAMP_STANDARD), RampPreset::Standard);
        assert_eq!(classify_ramp(RAMP_DENSE), RampPreset::Dense);
        assert_eq!(classify_ramp(RAMP_BLOCKS), RampPreset::Blocks);
        assert_eq!(classify_ramp(" .oO@"), RampPreset::Custom);
    }

    #[test]
    fn slider_mappings_stay_within_bounds() {
        assert_eq!(cell_from_t(-1.0), 2.0);
        assert_eq!(cell_from_t(2.0), 48.0);
        assert_eq!(brightness_from_t(0.0), -0.5);
        assert_eq!(brightness_from_t(1.0), 0.5);
        assert_eq!(contrast_from_t(0.0), 0.2);
        assert_eq!(contrast_from_t(1.0), 3.0);
        assert_eq!(fps_from_t(0.0), 5);
        assert_eq!(fps_from_t(1.0), 60);
    }

    #[test]
    fn byte_formatting_and_empty_media_summary() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(2_516_582), "2.4 MB");
        assert_eq!(format_media_summary(None), "Selected: No media selected");
    }

    #[test]
    fn history_tab_hit_test_prioritizes_checkbox_and_delete_over_row_load() {
        let l = UiLayout::new(96);
        let tab_hist = l.seg_rect(l.tab_seg, 2, 1);
        assert_eq!(
            l.hit_test(
                (tab_hist.left + tab_hist.right) / 2,
                (tab_hist.top + tab_hist.bottom) / 2,
                UiTab::Settings,
                0,
                0
            ),
            Some(HitTarget::Tab(1))
        );

        let (row, chk, del) = l.hist_row_rects(0);
        assert_eq!(
            l.hit_test((chk.left + chk.right) / 2, (chk.top + chk.bottom) / 2, UiTab::History, 3, 0),
            Some(HitTarget::HistoryCheck(0))
        );
        assert_eq!(
            l.hit_test((del.left + del.right) / 2, (del.top + del.bottom) / 2, UiTab::History, 3, 0),
            Some(HitTarget::HistoryDeleteOne(0))
        );
        assert_eq!(
            l.hit_test((row.left + row.right) / 2, (row.top + row.bottom) / 2, UiTab::History, 3, 0),
            Some(HitTarget::HistoryLoad(0))
        );
    }
}

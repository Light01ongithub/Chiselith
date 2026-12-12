use crate::config::{AppConfig, ColorMode, FitMode, Rotation, WallpaperHistory};
use std::cell::RefCell;
use std::ffi::OsStr;
use std::mem::ManuallyDrop;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows::core::{implement, Error as WinError, IUnknown, Result as WinResult, BSTR, PCWSTR};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint, FillRect, GetDC,
    GetDeviceCaps, GetStockObject, IntersectClipRect, InvalidateRect, LineTo, MoveToEx, PtInRect,
    ReleaseDC, RestoreDC, RoundRect, SaveDC, ScreenToClient, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, SetViewportOrgEx, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DEFAULT_QUALITY, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HDC, HFONT, HGDIOBJ,
    LOGPIXELSX, NULL_BRUSH, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_NULL, PS_SOLID, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_BSTR, VT_I4};
use windows::Win32::UI::Accessibility::{
    IRawElementProviderSimple, IRawElementProviderSimple_Impl, ProviderOptions,
    ProviderOptions_ServerSideProvider, UIA_AutomationFocusChangedEventId,
    UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_ControlTypePropertyId,
    UIA_EditControlTypeId, UIA_ListItemControlTypeId, UIA_NamePropertyId, UIA_PROPERTY_ID,
    UIA_PATTERN_ID, UIA_SliderControlTypeId, UIA_TabControlTypeId, UIA_ValueValuePropertyId,
    UIA_WindowControlTypeId, UiaClientsAreListening, UiaHostProviderFromHwnd,
    UiaRaiseAutomationEvent, UiaReturnRawElementProvider, UiaRootObjectId,
};
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, GetOpenFileNameW, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, OFN_FILEMUSTEXIST,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE,
    VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    GetClientRect, GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowTextLengthW,
    GetWindowTextW, IsWindow, KillTimer, LoadCursorW, LoadIconW, MoveWindow, PostMessageW,
    RegisterClassW, SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowTextW, ShowWindow, SystemParametersInfoW, CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW,
    EN_CHANGE, EN_KILLFOCUS, EN_SETFOCUS, ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, HCURSOR,
    HICON, HTCLIENT, IDC_ARROW, IDC_HAND, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SW_HIDE,
    SW_RESTORE, SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND,
    WM_GETOBJECT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR,
    WM_SETFONT, WM_TIMER, WNDCLASSW, WNDPROC, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const WM_MOUSEWHEEL: u32 = 0x020A;
const EM_SETSEL: u32 = 0x00B1;
const ID_CONFIRM_TIMER: usize = 301;
const HIST_PAGE_ROWS: usize = 8;

const RAMP_STANDARD: &str = " .:-=+*#%@";
const RAMP_DENSE: &str =
    " .'`^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$";
const RAMP_BLOCKS: &str = " \u{2591}\u{2592}\u{2593}\u{2588}";

const ID_RAMP_EDIT: usize = 201;

const CLIENT_W: i32 = 480;
const CLIENT_H: i32 = 632;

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
const C_ACCENT_TEXT: COLORREF = cr(6, 19, 29);
const C_APPLY: COLORREF = cr(34, 229, 104);
const C_APPLY_HOVER: COLORREF = cr(54, 238, 118);
const C_APPLY_PRESS: COLORREF = cr(27, 199, 88);
const C_APPLY_TEXT: COLORREF = cr(7, 33, 16);
const C_GREEN: COLORREF = cr(48, 232, 110);
const C_AMBER: COLORREF = cr(245, 158, 11);
const C_TEXT: COLORREF = cr(234, 240, 247);
const C_MUTED: COLORREF = cr(150, 162, 178);
const C_DIM: COLORREF = cr(136, 148, 165);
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
    RampEdit,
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
    HistoryScroll,
    HistoryBack,
    SettingsScroll,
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
    hist_scroll_track: RECT,
    hist_scroll_hit: RECT,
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
        let slider_rows = [s(336), s(357), s(378), s(399)];
        let slider_tracks = slider_rows.map(|y| RECT {
            left: s(142),
            top: y + s(8),
            right: s(376),
            bottom: y + s(12),
        });
        let slider_hits = slider_rows.map(|y| RECT {
            left: s(134),
            top: y,
            right: s(382),
            bottom: y + s(20),
        });
        let slider_vals = slider_rows.map(|y| RECT {
            left: s(384),
            top: y,
            right: s(452),
            bottom: y + s(20),
        });

        Self {
            dpi,
            badge: r(16, 10, 46, 40),
            title: r(56, 8, 314, 26),
            subtitle: r(56, 26, 314, 42),
            tab_seg: r(322, 12, 464, 38),
            divider_y: s(46),
            cards: [
                r(16, 52, 464, 134),
                r(16, 140, 464, 219),
                r(16, 225, 464, 306),
                r(16, 312, 464, 424),
                r(16, 430, 464, 511),
                r(16, 517, 464, 586),
            ],
            choose_media: r(28, 77, 386, 103),
            clear_media: r(394, 77, 452, 103),
            media_pill: r(28, 107, 452, 128),
            color_seg: r(136, 165, 452, 188),
            fg_swatch: r(136, 192, 160, 213),
            fg_hex: r(166, 192, 234, 213),
            fg_hit: r(136, 192, 234, 213),
            bg_swatch: r(346, 192, 370, 213),
            bg_hex: r(376, 192, 452, 213),
            bg_hit: r(346, 192, 452, 213),
            ramp_seg: r(136, 250, 452, 273),
            ramp_frame: r(136, 277, 452, 300),
            ramp_edit: r(144, 281, 444, 297),
            slider_rows,
            slider_tracks,
            slider_hits,
            slider_vals,
            fit_seg: r(136, 455, 452, 478),
            rot_seg: r(136, 482, 452, 505),
            toggle_pill: r(28, 542, 64, 560),
            toggle_hit: r(28, 540, 340, 562),
            startup_pill: r(28, 564, 64, 582),
            startup_hit: r(28, 562, 360, 584),
            apply_btn: r(16, 592, 252, 625),
            reset_btn: r(260, 592, 370, 625),
            quit_btn: r(378, 592, 464, 625),
            hist_bar: r(16, 52, 464, 90),
            hist_select_all: r(194, 58, 270, 84),
            hist_delete_sel: r(276, 58, 380, 84),
            hist_clear_all: r(386, 58, 454, 84),
            hist_list_card: r(16, 96, 464, 586),
            hist_scroll_track: r(448, 104, 454, 555),
            hist_scroll_hit: r(443, 104, 459, 555),
            hist_back_btn: r(16, 592, 370, 625),
        }
    }

    fn s(&self, v: i32) -> i32 {
        (v * self.dpi) / 96
    }

    fn hist_row_rects(&self, visible_idx: usize) -> (RECT, RECT, RECT) {
        let top = self.s(104 + visible_idx as i32 * 57);
        let row = RECT {
            left: self.s(26),
            top,
            right: self.s(442),
            bottom: top + self.s(52),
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

    fn hist_adaptive(&self, client_h: i32) -> (RECT, RECT, RECT, RECT, RECT, usize) {
        let base_h = self.s(CLIENT_H);
        if client_h >= base_h {
            return (
                self.hist_list_card,
                self.hist_scroll_track,
                self.hist_scroll_hit,
                self.hist_back_btn,
                self.quit_btn,
                HIST_PAGE_ROWS,
            );
        }
        let btn_top = (client_h - self.s(40)).max(self.hist_bar.bottom + self.s(70));
        let btn_bottom = btn_top + self.s(33);
        let back_btn = RECT {
            top: btn_top,
            bottom: btn_bottom,
            ..self.hist_back_btn
        };
        let quit_btn = RECT {
            top: btn_top,
            bottom: btn_bottom,
            ..self.quit_btn
        };
        let list_card = RECT {
            bottom: (btn_top - self.s(6)).max(self.hist_list_card.top + self.s(60)),
            ..self.hist_list_card
        };
        let card_inner_h = (list_card.bottom - list_card.top - self.s(32)).max(self.s(57));
        let vis_rows = ((card_inner_h / self.s(57)).max(1) as usize).min(HIST_PAGE_ROWS);
        let track_bottom = (list_card.bottom - self.s(28)).max(self.hist_scroll_track.top + self.s(24));
        let scroll_track = RECT {
            bottom: track_bottom,
            ..self.hist_scroll_track
        };
        let scroll_hit = RECT {
            bottom: track_bottom,
            ..self.hist_scroll_hit
        };
        (list_card, scroll_track, scroll_hit, back_btn, quit_btn, vis_rows)
    }

    fn settings_scroll_tracks(&self, client_h: i32) -> (RECT, RECT) {
        let track = RECT {
            left: self.s(470),
            top: self.divider_y + self.s(6),
            right: self.s(475),
            bottom: (client_h - self.s(6)).max(self.divider_y + self.s(30)),
        };
        let hit = RECT {
            left: self.s(465),
            top: track.top,
            right: self.s(480),
            bottom: track.bottom,
        };
        (track, hit)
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

    #[allow(clippy::too_many_arguments)]
    fn hit_test(
        &self,
        x: i32,
        y: i32,
        tab: UiTab,
        hist_len: usize,
        hist_scroll: usize,
        client_h: i32,
        settings_scroll: i32,
        settings_max_scroll: i32,
    ) -> Option<HitTarget> {
        let pt = POINT { x, y };
        let inside = |rc: RECT| unsafe { PtInRect(&rc, pt) }.as_bool();

        for i in 0..2 {
            if inside(self.seg_rect(self.tab_seg, 2, i)) {
                return Some(HitTarget::Tab(i));
            }
        }

        if tab == UiTab::History {
            let (_, _, scroll_hit, back_btn, quit_btn, vis_rows) = self.hist_adaptive(client_h);
            if inside(self.hist_select_all) {
                return Some(HitTarget::HistorySelectAll);
            }
            if inside(self.hist_delete_sel) {
                return Some(HitTarget::HistoryDeleteSelected);
            }
            if inside(self.hist_clear_all) {
                return Some(HitTarget::HistoryClearAll);
            }
            let end = (hist_scroll + vis_rows).min(hist_len);
            for (vis, idx) in (hist_scroll..end).enumerate() {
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
            if hist_len > vis_rows && inside(scroll_hit) {
                return Some(HitTarget::HistoryScroll);
            }
            if inside(back_btn) {
                return Some(HitTarget::HistoryBack);
            }
            if inside(quit_btn) {
                return Some(HitTarget::Quit);
            }
            return None;
        }

        if settings_max_scroll > 0 {
            let (_, scr_hit) = self.settings_scroll_tracks(client_h);
            if inside(scr_hit) {
                return Some(HitTarget::SettingsScroll);
            }
        }

        if y <= self.divider_y {
            return None;
        }
        let body_pt = POINT {
            x,
            y: y + settings_scroll,
        };
        let inside_body = |rc: RECT| unsafe { PtInRect(&rc, body_pt) }.as_bool();

        if inside_body(self.choose_media) {
            return Some(HitTarget::ChooseMedia);
        }
        if inside_body(self.clear_media) {
            return Some(HitTarget::ClearMedia);
        }
        for i in 0..2 {
            if inside_body(self.seg_rect(self.color_seg, 2, i)) {
                return Some(HitTarget::ColorMode(i));
            }
        }
        if inside_body(self.fg_hit) {
            return Some(HitTarget::FgColor);
        }
        if inside_body(self.bg_hit) {
            return Some(HitTarget::BgColor);
        }
        for i in 0..4 {
            if inside_body(self.seg_rect(self.ramp_seg, 4, i)) {
                return Some(HitTarget::RampPreset(i));
            }
        }
        for (i, &rc) in self.slider_hits.iter().enumerate() {
            if inside_body(rc) {
                return Some(HitTarget::Slider(i));
            }
        }
        for i in 0..3 {
            if inside_body(self.seg_rect(self.fit_seg, 3, i)) {
                return Some(HitTarget::FitMode(i));
            }
        }
        for i in 0..4 {
            if inside_body(self.seg_rect(self.rot_seg, 4, i)) {
                return Some(HitTarget::Rotation(i));
            }
        }
        if inside_body(self.toggle_hit) {
            return Some(HitTarget::AutoPause);
        }
        if inside_body(self.startup_hit) {
            return Some(HitTarget::StartWithWindows);
        }
        if inside_body(self.apply_btn) {
            return Some(HitTarget::Apply);
        }
        if inside_body(self.reset_btn) {
            return Some(HitTarget::Reset);
        }
        if inside_body(self.quit_btn) {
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
    media_error: Option<String>,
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
    focused: Option<HitTarget>,
    keyboard_nav: bool,
    active_slider: Option<usize>,
    scrolling_history: bool,
    scrolling_settings: bool,
    client_h: i32,
    settings_scroll: i32,
    settings_max_scroll: i32,
    confirm_clear_until: Option<Instant>,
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
        let ideal_client_h = layout.s(CLIENT_H);
        let mut win_rc = RECT {
            left: 0,
            top: 0,
            right: layout.s(CLIENT_W),
            bottom: ideal_client_h,
        };
        unsafe {
            let _ = AdjustWindowRectEx(&mut win_rc, style, false, WINDOW_EX_STYLE(0));
        }
        let win_w = win_rc.right - win_rc.left;
        let ideal_win_h = win_rc.bottom - win_rc.top;
        let mut work = RECT::default();
        let has_work = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut work as *mut RECT).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
        };
        let work = if has_work && work.right > work.left && work.bottom > work.top {
            work
        } else {
            RECT {
                left: 0,
                top: 0,
                right: unsafe { GetSystemMetrics(SM_CXSCREEN) },
                bottom: unsafe { GetSystemMetrics(SM_CYSCREEN) },
            }
        };
        let work_h = (work.bottom - work.top).max(layout.s(260));
        let win_h = ideal_win_h.min(work_h);
        let non_client_h = (ideal_win_h - ideal_client_h).max(0);
        let client_h = (win_h - non_client_h).max(layout.s(200));
        let settings_max_scroll = (ideal_client_h - client_h).max(0);
        let (pos_x, pos_y) = center_in_work_area(work, win_w, win_h);

        let font_title = make_ui_font(layout.s(17), FW_SEMIBOLD.0 as i32, "Segoe UI");
        let font_card = make_ui_font(layout.s(14), FW_SEMIBOLD.0 as i32, "Segoe UI");
        let font_normal = make_ui_font(layout.s(13), FW_NORMAL.0 as i32, "Segoe UI");
        let font_bold = make_ui_font(layout.s(13), FW_SEMIBOLD.0 as i32, "Segoe UI");
        let font_small = make_ui_font(layout.s(12), FW_NORMAL.0 as i32, "Segoe UI");
        let font_mono = make_ui_font(layout.s(13), FW_NORMAL.0 as i32, "Consolas");
        let edit_bg_brush = unsafe { CreateSolidBrush(C_RECESSED) };

        let status_text = if media_error.is_some() {
            "Media error".to_string()
        } else {
            "Active on Desktop".to_string()
        };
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
            media_error: media_error.map(str::to_string),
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
            focused: None,
            keyboard_nav: false,
            active_slider: None,
            scrolling_history: false,
            scrolling_settings: false,
            client_h,
            settings_scroll: 0,
            settings_max_scroll,
            confirm_clear_until: None,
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
            st.has_error = st.media_error.is_some()
                || text.to_ascii_lowercase().contains("error")
                || text.to_ascii_lowercase().contains("failed");
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_media_error(&self, err: Option<&str>) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.media_error = err.map(str::to_string);
            st.has_error = err.is_some();
            if err.is_some() {
                st.status_text = "Media error".to_string();
            } else if st.status_text == "Media error" {
                st.status_text = "Active on Desktop".to_string();
            }
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn set_history(&self, history: &WallpaperHistory) {
        unsafe {
            let st = &mut *self.state_ptr;
            st.history = history.clone();
            st.selected_history = vec![false; st.history.entries.len()];
            let (_, _, _, _, _, vis_rows) = st.layout.hist_adaptive(st.client_h);
            let max_scroll = st.history.entries.len().saturating_sub(vis_rows);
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
            if handle_keydown(hwnd, st, vk) {
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_GETOBJECT => {
            if lparam.0 as i32 == UiaRootObjectId {
                let provider: IRawElementProviderSimple = SettingsUiaProvider {
                    hwnd_raw: hwnd.0 as isize,
                }
                .into();
                return UiaReturnRawElementProvider(hwnd, wparam, lparam, &provider);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
            if wparam.0 == ID_CONFIRM_TIMER {
                st.confirm_clear_until = None;
                let _ = KillTimer(Some(hwnd), ID_CONFIRM_TIMER);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DESTROY => {
            let _ = KillTimer(Some(hwnd), ID_CONFIRM_TIMER);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) as u32 == HTCLIENT {
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() {
                    let hit = st.layout.hit_test(
                        pt.x,
                        pt.y,
                        st.tab,
                        st.history.entries.len(),
                        st.history_scroll,
                        st.client_h,
                        st.settings_scroll,
                        st.settings_max_scroll,
                    );
                    let missing_body = matches!(
                        hit,
                        Some(HitTarget::HistoryLoad(idx))
                            if st.history.entries.get(idx).is_some_and(|e| !e.path.is_file())
                    );
                    let cursor_id = if (hit.is_some() && !missing_body)
                        || st.active_slider.is_some()
                        || st.scrolling_history
                        || st.scrolling_settings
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
                        st.focused = Some(HitTarget::RampEdit);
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
            if st.scrolling_history {
                let (_, scroll_track, _, _, _, vis_rows) = st.layout.hist_adaptive(st.client_h);
                st.history_scroll = scroll_from_y(
                    scroll_track,
                    y,
                    st.history.entries.len(),
                    vis_rows,
                );
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if st.scrolling_settings {
                let (scr_track, _) = st.layout.settings_scroll_tracks(st.client_h);
                st.settings_scroll = settings_scroll_from_y(scr_track, y, st.settings_max_scroll);
                sync_ramp_edit_pos(st);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            let new_hover = st.layout.hit_test(
                x,
                y,
                st.tab,
                st.history.entries.len(),
                st.history_scroll,
                st.client_h,
                st.settings_scroll,
                st.settings_max_scroll,
            );
            if new_hover != st.hover {
                st.hover = new_hover;
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            if st.tab == UiTab::History {
                let (_, _, _, _, _, vis_rows) = st.layout.hist_adaptive(st.client_h);
                let max_scroll = st.history.entries.len().saturating_sub(vis_rows);
                if delta < 0 {
                    st.history_scroll = (st.history_scroll + 1).min(max_scroll);
                } else if delta > 0 {
                    st.history_scroll = st.history_scroll.saturating_sub(1);
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            if st.tab == UiTab::Settings && st.settings_max_scroll > 0 {
                let step = st.layout.s(36);
                st.settings_scroll = if delta < 0 {
                    (st.settings_scroll + step).min(st.settings_max_scroll)
                } else {
                    (st.settings_scroll - step).max(0)
                };
                sync_ramp_edit_pos(st);
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            st.keyboard_nav = false;
            let hit = st.layout.hit_test(
                x,
                y,
                st.tab,
                st.history.entries.len(),
                st.history_scroll,
                st.client_h,
                st.settings_scroll,
                st.settings_max_scroll,
            );
            if hit != Some(HitTarget::HistoryClearAll) {
                st.confirm_clear_until = None;
                let _ = KillTimer(Some(hwnd), ID_CONFIRM_TIMER);
            }
            st.pressed = hit;
            if let Some(HitTarget::Slider(idx)) = hit {
                st.active_slider = Some(idx);
                let _ = SetCapture(hwnd);
                update_slider_from_x(st, idx, x);
                let _ = SetFocus(Some(hwnd));
            } else if hit == Some(HitTarget::HistoryScroll) {
                st.scrolling_history = true;
                let _ = SetCapture(hwnd);
                let (_, scroll_track, _, _, _, vis_rows) = st.layout.hist_adaptive(st.client_h);
                st.history_scroll = scroll_from_y(
                    scroll_track,
                    y,
                    st.history.entries.len(),
                    vis_rows,
                );
                let _ = SetFocus(Some(hwnd));
            } else if hit == Some(HitTarget::SettingsScroll) {
                st.scrolling_settings = true;
                let _ = SetCapture(hwnd);
                let (scr_track, _) = st.layout.settings_scroll_tracks(st.client_h);
                st.settings_scroll = settings_scroll_from_y(scr_track, y, st.settings_max_scroll);
                sync_ramp_edit_pos(st);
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
            if st.scrolling_history {
                st.scrolling_history = false;
                let _ = ReleaseCapture();
            }
            if st.scrolling_settings {
                st.scrolling_settings = false;
                let _ = ReleaseCapture();
            }
            let pressed = st.pressed.take();
            let hit = st.layout.hit_test(
                x,
                y,
                st.tab,
                st.history.entries.len(),
                st.history_scroll,
                st.client_h,
                st.settings_scroll,
                st.settings_max_scroll,
            );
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

unsafe fn switch_tab(hwnd: HWND, st: &mut WindowState, tab: UiTab) {
    st.tab = tab;
    st.hover = None;
    st.pressed = None;
    st.confirm_clear_until = None;
    let _ = KillTimer(Some(hwnd), ID_CONFIRM_TIMER);
    st.scrolling_history = false;
    st.scrolling_settings = false;
    if !matches!(st.focused, Some(HitTarget::Tab(_))) {
        st.focused = None;
    }
    sync_ramp_edit_pos(st);
}

unsafe fn handle_click(hwnd: HWND, st: &mut WindowState, target: HitTarget) {
    match target {
        HitTarget::Tab(i) => {
            switch_tab(hwnd, st, if i == 0 { UiTab::Settings } else { UiTab::History });
        }
        HitTarget::HistoryBack => {
            switch_tab(hwnd, st, UiTab::Settings);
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
                // F5: picking a glyph color automatically activates Monochrome so changes apply immediately.
                st.draft.color_mode = ColorMode::Monochrome;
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
        HitTarget::RampEdit
        | HitTarget::Slider(_)
        | HitTarget::HistoryScroll
        | HitTarget::SettingsScroll => {}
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
                let confirmed = st
                    .confirm_clear_until
                    .is_some_and(|deadline| Instant::now() < deadline);
                if confirmed {
                    st.confirm_clear_until = None;
                    let _ = KillTimer(Some(hwnd), ID_CONFIRM_TIMER);
                    UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::ClearHistory));
                } else {
                    st.confirm_clear_until = Some(Instant::now() + Duration::from_secs(4));
                    let _ = SetTimer(Some(hwnd), ID_CONFIRM_TIMER, 4000, None);
                }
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
                if entry.path.is_file() {
                    st.draft = entry.config.clone().clamped();
                    st.custom_mode_pinned = classify_ramp(&st.draft.char_ramp) == RampPreset::Custom;
                    let ramp = st.draft.char_ramp.clone();
                    set_ramp_text(st, &ramp);
                    switch_tab(hwnd, st, UiTab::Settings);
                    let cfg = st.draft.clone();
                    st.last_preview_sent = cfg.clone();
                    UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::Apply(Box::new(cfg))));
                }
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
    draw_brand_badge(hdc, l.badge, l.s(1));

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
    draw_focus_ring(hdc, st, HitTarget::Tab(0), l.tab_seg, l.s(6));
    draw_hline(hdc, l.s(16), l.s(464), l.divider_y, C_DIVIDER);

    if st.tab == UiTab::History {
        paint_history_tab(hdc, st);
        return;
    }

    let saved_dc = SaveDC(hdc);
    let _ = IntersectClipRect(hdc, 0, l.divider_y + 1, client.right, client.bottom);
    let _ = SetViewportOrgEx(hdc, 0, -st.settings_scroll, None);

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
    draw_focus_ring(hdc, st, HitTarget::ChooseMedia, l.choose_media, l.s(7));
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
    draw_focus_ring(hdc, st, HitTarget::ClearMedia, l.clear_media, l.s(7));
    draw_text(
        hdc,
        l.clear_media,
        "Clear",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let pill_border = if st.media_error.is_some() {
        C_AMBER
    } else {
        C_RECESSED_BORDER
    };
    draw_round_rect(hdc, l.media_pill, l.s(6), C_RECESSED, pill_border);
    let mut pill_txt = l.media_pill;
    pill_txt.left += l.s(10);
    pill_txt.right -= l.s(10);
    let (pill_label, pill_col) = if let Some(err) = &st.media_error {
        (format!("Error: {err}"), C_AMBER)
    } else {
        (format_media_summary(st.draft.media_path.as_deref()), C_MUTED)
    };
    draw_text(
        hdc,
        pill_txt,
        &pill_label,
        st.font_small,
        pill_col,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    // 2. Color & Appearance
    draw_card_title(hdc, st, l.cards[1], "Color & Appearance");
    draw_row_label(
        hdc,
        st,
        l.s(28),
        l.color_seg.top,
        l.color_seg.bottom - l.color_seg.top,
        "Color Mode",
    );
    let color_idx = usize::from(st.draft.color_mode == ColorMode::Monochrome);
    draw_segmented(
        hdc,
        st,
        l.color_seg,
        &["True Color", "Monochrome"],
        color_idx,
        HitTarget::ColorMode,
    );
    draw_focus_ring(hdc, st, HitTarget::ColorMode(0), l.color_seg, l.s(6));

    let fg_dim = st.draft.color_mode == ColorMode::TrueColor;
    let fg_label_col = if fg_dim { C_DIM } else { C_MUTED };
    draw_row_label_color(
        hdc,
        st,
        l.s(28),
        l.fg_swatch.top,
        l.fg_swatch.bottom - l.fg_swatch.top,
        if fg_dim { "Glyph (Mono)" } else { "Glyph Color" },
        fg_label_col,
    );
    draw_round_rect(
        hdc,
        l.fg_swatch,
        l.s(6),
        rgb_to_colorref(st.draft.fg_color),
        if st.hover == Some(HitTarget::FgColor) {
            C_ACCENT
        } else if fg_dim {
            C_RECESSED_BORDER
        } else {
            C_BTN_BORDER
        },
    );
    if fg_dim {
        // Muted diagonal slash cues that Glyph Color applies once Monochrome is active.
        draw_stroke(
            hdc,
            &[
                (l.fg_swatch.left + l.s(4), l.fg_swatch.bottom - l.s(4)),
                (l.fg_swatch.right - l.s(4), l.fg_swatch.top + l.s(4)),
            ],
            2,
            C_CARD,
        );
    }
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
    draw_focus_ring(hdc, st, HitTarget::FgColor, l.fg_hit, l.s(6));
    draw_text(
        hdc,
        l.fg_hex,
        &rgb_hex(st.draft.fg_color),
        st.font_small,
        if fg_dim { C_DIM } else { C_TEXT },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    draw_row_label(
        hdc,
        st,
        l.s(250),
        l.bg_swatch.top,
        l.bg_swatch.bottom - l.bg_swatch.top,
        "Background",
    );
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
    draw_focus_ring(hdc, st, HitTarget::BgColor, l.bg_hit, l.s(6));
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
    let ramp_hint_rc = RECT {
        left: l.cards[2].left + l.s(190),
        top: l.cards[2].top + l.s(6),
        right: l.cards[2].right - l.s(12),
        bottom: l.cards[2].top + l.s(22),
    };
    draw_text(
        hdc,
        ramp_hint_rc,
        "dark \u{2192} bright",
        st.font_small,
        C_DIM,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_row_label(
        hdc,
        st,
        l.s(28),
        l.ramp_seg.top,
        l.ramp_seg.bottom - l.ramp_seg.top,
        "Ramp Type",
    );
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
    draw_focus_ring(hdc, st, HitTarget::RampPreset(0), l.ramp_seg, l.s(6));
    draw_row_label(
        hdc,
        st,
        l.s(28),
        l.ramp_frame.top,
        l.ramp_frame.bottom - l.ramp_frame.top,
        "Character Ramp",
    );
    let frame_border = if st.edit_focused {
        C_ACCENT
    } else {
        C_RECESSED_BORDER
    };
    draw_round_rect(hdc, l.ramp_frame, l.s(6), C_RECESSED, frame_border);

    // 4. Adjustments
    draw_card_title(hdc, st, l.cards[3], "Adjustments");
    let has_video = st
        .draft
        .media_path
        .as_deref()
        .is_some_and(crate::is_video_path);
    let cell_label = if st.draft.cell_size <= 2.5 {
        format!("{} px (fine)", st.draft.cell_size.round() as i32)
    } else {
        format!("{} px", st.draft.cell_size.round() as i32)
    };
    let sliders: [(&str, f32, String, bool, bool); 4] = [
        (
            "Cell Size",
            ((st.draft.cell_size - 2.0) / 46.0).clamp(0.0, 1.0),
            cell_label,
            false,
            st.draft.cell_size <= 2.5,
        ),
        (
            "Brightness",
            (st.draft.brightness + 0.5).clamp(0.0, 1.0),
            format!("{:+.2}", st.draft.brightness),
            false,
            false,
        ),
        (
            "Contrast",
            ((st.draft.contrast - 0.2) / 2.8).clamp(0.0, 1.0),
            format!("{:.2}x", st.draft.contrast),
            false,
            false,
        ),
        (
            "Video FPS",
            ((st.draft.fps_cap as f32 - 5.0) / 55.0).clamp(0.0, 1.0),
            if has_video {
                format!("{} fps", st.draft.fps_cap)
            } else {
                format!("{} (video)", st.draft.fps_cap)
            },
            !has_video,
            false,
        ),
    ];
    for (idx, (label, t, val_text, dimmed, fine_cell)) in sliders.iter().enumerate() {
        let row_y = l.slider_rows[idx];
        let lbl_col = if *dimmed { C_DIM } else { C_MUTED };
        draw_slider_icon(hdc, idx, l.s(34), row_y + l.s(10), l.s(1), lbl_col);
        draw_row_label_color(hdc, st, l.s(48), row_y, l.s(20), label, lbl_col);
        let tr = l.slider_tracks[idx];
        draw_round_rect(hdc, tr, l.s(4), C_TRACK, C_TRACK);
        let knob_x = tr.left + ((tr.right - tr.left) as f32 * *t).round() as i32;
        let fill_col = if *dimmed { C_DIM } else { C_ACCENT };
        if knob_x > tr.left {
            let filled = RECT {
                left: tr.left,
                top: tr.top,
                right: knob_x.min(tr.right),
                bottom: tr.bottom,
            };
            draw_round_rect(hdc, filled, l.s(4), fill_col, fill_col);
        }
        let active = st.hover == Some(HitTarget::Slider(idx))
            || st.active_slider == Some(idx)
            || (st.keyboard_nav && st.focused == Some(HitTarget::Slider(idx)));
        let kr = if active { l.s(6) } else { l.s(5) };
        let cy = (tr.top + tr.bottom) / 2;
        draw_circle(
            hdc,
            knob_x,
            cy,
            kr,
            if active {
                C_WHITE
            } else if *dimmed {
                C_MUTED
            } else {
                C_ACCENT_LIGHT
            },
            fill_col,
        );
        draw_focus_ring(hdc, st, HitTarget::Slider(idx), l.slider_hits[idx], l.s(5));
        let val_col = if *dimmed {
            C_DIM
        } else if *fine_cell {
            C_ACCENT_LIGHT
        } else {
            C_TEXT
        };
        draw_text(
            hdc,
            l.slider_vals[idx],
            val_text,
            st.font_small,
            val_col,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
        );
    }

    // 5. Display & Layout
    draw_card_title(hdc, st, l.cards[4], "Display & Layout");
    draw_fit_icon(hdc, l.s(34), l.fit_seg.top + l.s(12), l.s(1), C_MUTED);
    draw_row_label(
        hdc,
        st,
        l.s(48),
        l.fit_seg.top,
        l.fit_seg.bottom - l.fit_seg.top,
        "Fit Mode",
    );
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
    draw_focus_ring(hdc, st, HitTarget::FitMode(0), l.fit_seg, l.s(6));

    draw_rot_icon(hdc, l.s(34), l.rot_seg.top + l.s(12), l.s(1), C_MUTED);
    draw_row_label(
        hdc,
        st,
        l.s(48),
        l.rot_seg.top,
        l.rot_seg.bottom - l.rot_seg.top,
        "Rotation",
    );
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
    draw_focus_ring(hdc, st, HitTarget::Rotation(0), l.rot_seg, l.s(6));

    // 6. Preferences & Settings
    draw_card_title(hdc, st, l.cards[5], "Preferences & Settings");
    let hint_rc = RECT {
        left: l.cards[5].left + l.s(180),
        top: l.cards[5].top + l.s(6),
        right: l.cards[5].right - l.s(12),
        bottom: l.cards[5].top + l.s(22),
    };
    draw_text(
        hdc,
        hint_rc,
        "Enter: Apply \u{2022} Esc / X: Hide to tray",
        st.font_small,
        C_DIM,
        DT_RIGHT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_toggle_row(
        hdc,
        st,
        l.toggle_pill,
        st.draft.auto_pause,
        st.hover == Some(HitTarget::AutoPause),
        "Auto-pause on fullscreen app or lock",
    );
    draw_focus_ring(hdc, st, HitTarget::AutoPause, l.toggle_hit, l.s(6));
    draw_toggle_row(
        hdc,
        st,
        l.startup_pill,
        st.start_with_windows,
        st.hover == Some(HitTarget::StartWithWindows),
        "Start with Windows (minimized in tray)",
    );
    draw_focus_ring(hdc, st, HitTarget::StartWithWindows, l.startup_hit, l.s(6));

    // Bottom Action Bar
    let apply_bg = if st.pressed == Some(HitTarget::Apply) {
        C_APPLY_PRESS
    } else if st.hover == Some(HitTarget::Apply) {
        C_APPLY_HOVER
    } else {
        C_APPLY
    };
    draw_round_rect(hdc, l.apply_btn, l.s(8), apply_bg, apply_bg);
    draw_focus_ring(hdc, st, HitTarget::Apply, l.apply_btn, l.s(8));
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
    draw_focus_ring(hdc, st, HitTarget::Reset, l.reset_btn, l.s(8));
    draw_text(
        hdc,
        l.reset_btn,
        "Reset Style",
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
    draw_focus_ring(hdc, st, HitTarget::Quit, l.quit_btn, l.s(8));
    draw_text(
        hdc,
        l.quit_btn,
        "Quit Engine",
        st.font_normal,
        C_TEXT,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let _ = RestoreDC(hdc, saved_dc);

    if st.settings_max_scroll > 0 {
        let (scr_track, _) = l.settings_scroll_tracks(st.client_h);
        let total_span = (l.s(CLIENT_H)).max(1) as f32;
        let thumb_h = ((scr_track.bottom - scr_track.top) as f32
            * (st.client_h as f32 / total_span))
            .round() as i32;
        let track_h = (scr_track.bottom - scr_track.top).max(1);
        let thumb_h = thumb_h.clamp(24, track_h);
        let travel = (track_h - thumb_h).max(0);
        let top = scr_track.top
            + ((travel as f32 * st.settings_scroll as f32 / st.settings_max_scroll as f32)
                .round() as i32);
        let thumb = RECT {
            left: scr_track.left,
            top,
            right: scr_track.right,
            bottom: (top + thumb_h).min(scr_track.bottom),
        };
        draw_round_rect(hdc, scr_track, l.s(3), C_RECESSED, C_RECESSED);
        let thumb_col = if st.scrolling_settings || st.hover == Some(HitTarget::SettingsScroll) {
            C_ACCENT_LIGHT
        } else {
            C_DIM
        };
        draw_round_rect(hdc, thumb, l.s(3), thumb_col, thumb_col);
    }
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
    draw_focus_ring(hdc, st, HitTarget::HistorySelectAll, l.hist_select_all, l.s(6));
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
    draw_focus_ring(
        hdc,
        st,
        HitTarget::HistoryDeleteSelected,
        l.hist_delete_sel,
        l.s(6),
    );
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

    let confirm_clear = total > 0
        && st
            .confirm_clear_until
            .is_some_and(|deadline| Instant::now() < deadline);
    let clr_bg = if confirm_clear {
        if st.hover == Some(HitTarget::HistoryClearAll) {
            C_DANGER_HOVER
        } else {
            C_DANGER
        }
    } else if st.hover == Some(HitTarget::HistoryClearAll) && total > 0 {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    let clr_border = if confirm_clear { clr_bg } else { C_BTN_BORDER };
    draw_round_rect(hdc, l.hist_clear_all, l.s(6), clr_bg, clr_border);
    draw_focus_ring(hdc, st, HitTarget::HistoryClearAll, l.hist_clear_all, l.s(6));
    draw_text(
        hdc,
        l.hist_clear_all,
        if confirm_clear { "Confirm?" } else { "Clear" },
        st.font_small,
        if confirm_clear {
            C_WHITE
        } else if total > 0 {
            C_TEXT
        } else {
            C_DIM
        },
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    let (list_card, scroll_track, _, back_btn, quit_btn, vis_rows) =
        l.hist_adaptive(st.client_h);
    draw_round_rect(hdc, list_card, l.s(10), C_CARD, C_CARD_BORDER);
    if total == 0 {
        let empty_top = list_card.top + ((list_card.bottom - list_card.top) / 3).max(l.s(40));
        let empty_rc = RECT {
            left: list_card.left + l.s(20),
            top: empty_top,
            right: list_card.right - l.s(20),
            bottom: empty_top + l.s(30),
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
        let end = (st.history_scroll + vis_rows).min(total);
        for (vis, idx) in (st.history_scroll..end).enumerate() {
            let entry = &st.history.entries[idx];
            let (row, chk, del) = l.hist_row_rects(vis);
            let is_active = st.draft.media_path.as_ref() == Some(&entry.path);
            let hovered_row = matches!(
                st.hover,
                Some(HitTarget::HistoryLoad(i) | HitTarget::HistoryCheck(i) | HitTarget::HistoryDeleteOne(i)) if i == idx
            );
            let missing = !entry.path.is_file();
            let row_bg = if hovered_row && !missing {
                C_BTN
            } else {
                C_RECESSED
            };
            let row_border = if is_active { C_ACCENT } else { C_RECESSED_BORDER };
            draw_round_rect(hdc, row, l.s(8), row_bg, row_border);
            draw_focus_ring(hdc, st, HitTarget::HistoryLoad(idx), row, l.s(8));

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
                    C_ACCENT_TEXT,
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
            let meta_line = if missing {
                "File missing on disk \u{2014} click \u{00D7} to remove".to_string()
            } else {
                format!(
                    "{mode_s} \u{2022} {}px \u{2022} {rot_s} \u{2022} {}",
                    entry.config.cell_size.round() as i32,
                    format_bytes(entry.file_size)
                )
            };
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
                if missing { C_AMBER } else { C_MUTED },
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

        if total > vis_rows {
            let thumb = scrollbar_thumb_rect(scroll_track, st.history_scroll, total, vis_rows);
            draw_round_rect(hdc, scroll_track, l.s(4), C_RECESSED, C_RECESSED);
            let thumb_col = if st.scrolling_history || st.hover == Some(HitTarget::HistoryScroll) {
                C_ACCENT_LIGHT
            } else {
                C_DIM
            };
            draw_round_rect(hdc, thumb, l.s(4), thumb_col, thumb_col);

            let foot_rc = RECT {
                left: list_card.left + l.s(12),
                top: list_card.bottom - l.s(24),
                right: list_card.right - l.s(12),
                bottom: list_card.bottom - l.s(4),
            };
            draw_text(
                hdc,
                foot_rc,
                &format!(
                    "Showing {}-{} of {total} \u{2022} drag bar or scroll wheel",
                    st.history_scroll + 1,
                    end
                ),
                st.font_small,
                C_DIM,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    let back_bg = if st.hover == Some(HitTarget::HistoryBack) {
        C_BTN_HOVER
    } else {
        C_BTN
    };
    draw_round_rect(hdc, back_btn, l.s(8), back_bg, C_BTN_BORDER);
    draw_focus_ring(hdc, st, HitTarget::HistoryBack, back_btn, l.s(8));
    draw_text(
        hdc,
        back_btn,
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
    draw_round_rect(hdc, quit_btn, l.s(8), quit_bg, C_BTN_BORDER);
    draw_focus_ring(hdc, st, HitTarget::Quit, quit_btn, l.s(8));
    draw_text(
        hdc,
        quit_btn,
        "Quit Engine",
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
        top: card.top + st.layout.s(6),
        right: card.right - st.layout.s(12),
        bottom: card.top + st.layout.s(22),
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
    let right = if x < st.layout.s(134) {
        st.layout.s(134)
    } else {
        st.layout.bg_swatch.left - st.layout.s(6)
    };
    let rc = RECT {
        left: x,
        top: y,
        right,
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
            if i == selected { C_ACCENT_TEXT } else { C_MUTED },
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

unsafe fn draw_focus_ring(
    hdc: HDC,
    st: &WindowState,
    target: HitTarget,
    rc: RECT,
    radius: i32,
) {
    if !st.keyboard_nav || st.focused != Some(target) {
        return;
    }
    let pen = CreatePen(PS_SOLID, 1, C_ACCENT_LIGHT);
    let old_br = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
    let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_br);
    let _ = DeleteObject(HGDIOBJ(pen.0));
}

unsafe fn draw_brand_badge(hdc: HDC, badge: RECT, unit: i32) {
    let u = unit.max(1);
    draw_round_rect(hdc, badge, 8 * u, cr(14, 18, 25), C_BTN_BORDER);
    let frame = RECT {
        left: badge.left + 4 * u,
        top: badge.top + 5 * u,
        right: badge.right - 4 * u,
        bottom: badge.bottom - 5 * u,
    };
    draw_round_rect(hdc, frame, 5 * u, cr(14, 18, 25), C_ACCENT);
    draw_circle(
        hdc,
        frame.right - 7 * u,
        frame.top + 6 * u,
        2 * u,
        C_ACCENT_LIGHT,
        C_ACCENT_LIGHT,
    );
    draw_stroke(
        hdc,
        &[
            (frame.left + 2 * u, frame.bottom - 3 * u),
            (frame.left + 8 * u, frame.top + 7 * u),
            (frame.left + 13 * u, frame.bottom - 4 * u),
        ],
        (2 * u).min(2),
        C_APPLY,
    );
    draw_stroke(
        hdc,
        &[
            (frame.left + 11 * u, frame.bottom - 5 * u),
            (frame.left + 16 * u, frame.top + 9 * u),
            (frame.right - 2 * u, frame.bottom - 3 * u),
        ],
        (2 * u).min(2),
        C_ACCENT,
    );
}

fn scroll_from_y(track: RECT, y: i32, total: usize, vis_rows: usize) -> usize {
    let max_scroll = total.saturating_sub(vis_rows);
    if max_scroll == 0 {
        return 0;
    }
    let h = (track.bottom - track.top).max(1);
    let t = ((y - track.top) as f32 / h as f32).clamp(0.0, 1.0);
    (t * max_scroll as f32).round() as usize
}

fn scrollbar_thumb_rect(track: RECT, scroll: usize, total: usize, vis_rows: usize) -> RECT {
    let track_h = (track.bottom - track.top).max(1);
    let max_scroll = total.saturating_sub(vis_rows);
    if max_scroll == 0 {
        return track;
    }
    let thumb_h = ((track_h as f32 * vis_rows as f32 / total as f32).round() as i32)
        .clamp(24, track_h);
    let travel = (track_h - thumb_h).max(0);
    let top = track.top + ((travel as f32 * scroll as f32 / max_scroll as f32).round() as i32);
    RECT {
        left: track.left,
        top,
        right: track.right,
        bottom: (top + thumb_h).min(track.bottom),
    }
}

fn settings_scroll_from_y(track: RECT, y: i32, max_scroll: i32) -> i32 {
    if max_scroll <= 0 {
        return 0;
    }
    let h = (track.bottom - track.top).max(1);
    let t = ((y - track.top) as f32 / h as f32).clamp(0.0, 1.0);
    (t * max_scroll as f32).round() as i32
}

unsafe fn sync_ramp_edit_pos(st: &WindowState) {
    if st.ramp_edit.0.is_null() {
        return;
    }
    let rc = st.layout.ramp_edit;
    let top = rc.top - st.settings_scroll;
    let bottom = rc.bottom - st.settings_scroll;
    let visible = st.tab == UiTab::Settings
        && top > st.layout.divider_y + st.layout.s(2)
        && bottom <= st.client_h;
    if visible {
        let _ = MoveWindow(
            st.ramp_edit,
            rc.left,
            top,
            rc.right - rc.left,
            bottom - top,
            true,
        );
        let _ = ShowWindow(st.ramp_edit, SW_SHOW);
    } else {
        let _ = ShowWindow(st.ramp_edit, SW_HIDE);
    }
}

fn focus_y_span(l: &UiLayout, target: HitTarget) -> Option<(i32, i32)> {
    let rc = match target {
        HitTarget::ChooseMedia => l.choose_media,
        HitTarget::ClearMedia => l.clear_media,
        HitTarget::ColorMode(_) => l.color_seg,
        HitTarget::FgColor => l.fg_hit,
        HitTarget::BgColor => l.bg_hit,
        HitTarget::RampPreset(_) => l.ramp_seg,
        HitTarget::RampEdit => l.ramp_frame,
        HitTarget::Slider(i) => *l.slider_hits.get(i)?,
        HitTarget::FitMode(_) => l.fit_seg,
        HitTarget::Rotation(_) => l.rot_seg,
        HitTarget::AutoPause => l.toggle_hit,
        HitTarget::StartWithWindows => l.startup_hit,
        HitTarget::Apply => l.apply_btn,
        HitTarget::Reset => l.reset_btn,
        HitTarget::Quit => l.quit_btn,
        _ => return None,
    };
    Some((rc.top, rc.bottom))
}

fn ensure_focus_visible(st: &mut WindowState, target: HitTarget) {
    if st.tab != UiTab::Settings || st.settings_max_scroll <= 0 {
        return;
    }
    let Some((top, bottom)) = focus_y_span(&st.layout, target) else {
        return;
    };
    let pad = st.layout.s(8);
    let min_vis_top = st.layout.divider_y + st.settings_scroll + pad;
    let max_vis_bottom = st.client_h + st.settings_scroll - pad;
    if top < min_vis_top {
        st.settings_scroll = (top - st.layout.divider_y - pad).clamp(0, st.settings_max_scroll);
    } else if bottom > max_vis_bottom {
        st.settings_scroll = (bottom - st.client_h + pad).clamp(0, st.settings_max_scroll);
    }
}

fn describe_focus_target(st: &WindowState, target: Option<HitTarget>) -> (i32, String, String) {
    let Some(t) = target else {
        return (
            UIA_WindowControlTypeId.0,
            "Chiselith Settings".to_string(),
            st.status_text.clone(),
        );
    };
    match t {
        HitTarget::Tab(_) => (
            UIA_TabControlTypeId.0,
            "View Tab".to_string(),
            if st.tab == UiTab::Settings {
                "Settings"
            } else {
                "History"
            }
            .to_string(),
        ),
        HitTarget::ChooseMedia => (
            UIA_ButtonControlTypeId.0,
            "Choose Media".to_string(),
            st.media_error
                .clone()
                .unwrap_or_else(|| format_media_summary(st.draft.media_path.as_deref())),
        ),
        HitTarget::ClearMedia => (
            UIA_ButtonControlTypeId.0,
            "Clear Media".to_string(),
            String::new(),
        ),
        HitTarget::ColorMode(_) => (
            UIA_TabControlTypeId.0,
            "Color Mode".to_string(),
            if st.draft.color_mode == ColorMode::TrueColor {
                "True Color"
            } else {
                "Monochrome"
            }
            .to_string(),
        ),
        HitTarget::FgColor => (
            UIA_ButtonControlTypeId.0,
            if st.draft.color_mode == ColorMode::TrueColor {
                "Glyph Color (switches to Monochrome)".to_string()
            } else {
                "Glyph Color".to_string()
            },
            rgb_hex(st.draft.fg_color),
        ),
        HitTarget::BgColor => (
            UIA_ButtonControlTypeId.0,
            "Background Color".to_string(),
            rgb_hex(st.draft.bg_color),
        ),
        HitTarget::RampPreset(_) => (
            UIA_TabControlTypeId.0,
            "Ramp Type".to_string(),
            match classify_ramp(&st.draft.char_ramp) {
                RampPreset::Standard => "Standard",
                RampPreset::Dense => "Dense",
                RampPreset::Blocks => "Blocks",
                RampPreset::Custom => "Custom",
            }
            .to_string(),
        ),
        HitTarget::RampEdit => (
            UIA_EditControlTypeId.0,
            "Character Ramp (dark to bright)".to_string(),
            st.draft.char_ramp.clone(),
        ),
        HitTarget::Slider(0) => (
            UIA_SliderControlTypeId.0,
            "Cell Size".to_string(),
            format!("{} px", st.draft.cell_size.round() as i32),
        ),
        HitTarget::Slider(1) => (
            UIA_SliderControlTypeId.0,
            "Brightness".to_string(),
            format!("{:+.2}", st.draft.brightness),
        ),
        HitTarget::Slider(2) => (
            UIA_SliderControlTypeId.0,
            "Contrast".to_string(),
            format!("{:.2}x", st.draft.contrast),
        ),
        HitTarget::Slider(_) => (
            UIA_SliderControlTypeId.0,
            "Video FPS".to_string(),
            format!("{} fps", st.draft.fps_cap),
        ),
        HitTarget::FitMode(_) => (
            UIA_TabControlTypeId.0,
            "Fit Mode".to_string(),
            match st.draft.fit_mode {
                FitMode::Cover => "Cover",
                FitMode::Contain => "Contain",
                FitMode::Stretch => "Stretch",
            }
            .to_string(),
        ),
        HitTarget::Rotation(_) => (
            UIA_TabControlTypeId.0,
            "Rotation".to_string(),
            match st.draft.rotation {
                Rotation::Deg0 => "0 degrees",
                Rotation::Deg90 => "90 degrees",
                Rotation::Deg180 => "180 degrees",
                Rotation::Deg270 => "270 degrees",
            }
            .to_string(),
        ),
        HitTarget::AutoPause => (
            UIA_CheckBoxControlTypeId.0,
            "Auto-pause on fullscreen app or lock".to_string(),
            if st.draft.auto_pause { "On" } else { "Off" }.to_string(),
        ),
        HitTarget::StartWithWindows => (
            UIA_CheckBoxControlTypeId.0,
            "Start with Windows (minimized in tray)".to_string(),
            if st.start_with_windows { "On" } else { "Off" }.to_string(),
        ),
        HitTarget::Apply => (
            UIA_ButtonControlTypeId.0,
            "Apply Settings".to_string(),
            String::new(),
        ),
        HitTarget::Reset => (
            UIA_ButtonControlTypeId.0,
            "Reset Style".to_string(),
            String::new(),
        ),
        HitTarget::Quit => (
            UIA_ButtonControlTypeId.0,
            "Quit Engine".to_string(),
            String::new(),
        ),
        HitTarget::HistorySelectAll => (
            UIA_ButtonControlTypeId.0,
            "Select All History".to_string(),
            String::new(),
        ),
        HitTarget::HistoryDeleteSelected => (
            UIA_ButtonControlTypeId.0,
            "Delete Selected History".to_string(),
            String::new(),
        ),
        HitTarget::HistoryClearAll => (
            UIA_ButtonControlTypeId.0,
            if st.confirm_clear_until.is_some_and(|d| Instant::now() < d) {
                "Confirm Clear History".to_string()
            } else {
                "Clear History".to_string()
            },
            String::new(),
        ),
        HitTarget::HistoryLoad(idx) => {
            let name = st
                .history
                .entries
                .get(idx)
                .and_then(|e| e.path.file_name())
                .and_then(|n| n.to_str())
                .unwrap_or("Wallpaper");
            let checked = st.selected_history.get(idx).copied().unwrap_or(false);
            (
                UIA_ListItemControlTypeId.0,
                name.to_string(),
                if checked { "Selected" } else { "Unselected" }.to_string(),
            )
        }
        HitTarget::HistoryBack => (
            UIA_ButtonControlTypeId.0,
            "Back to Settings".to_string(),
            String::new(),
        ),
        HitTarget::HistoryCheck(idx) => (
            UIA_CheckBoxControlTypeId.0,
            format!("Select item {}", idx + 1),
            String::new(),
        ),
        HitTarget::HistoryDeleteOne(idx) => (
            UIA_ButtonControlTypeId.0,
            format!("Delete item {}", idx + 1),
            String::new(),
        ),
        HitTarget::HistoryScroll | HitTarget::SettingsScroll => (
            UIA_SliderControlTypeId.0,
            "Scrollbar".to_string(),
            String::new(),
        ),
    }
}

fn variant_bstr(s: &str) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_BSTR,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 {
                    bstrVal: ManuallyDrop::new(BSTR::from(s)),
                },
            }),
        },
    }
}

fn variant_i4(v: i32) -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: v },
            }),
        },
    }
}

#[implement(IRawElementProviderSimple)]
struct SettingsUiaProvider {
    hwnd_raw: isize,
}

impl IRawElementProviderSimple_Impl for SettingsUiaProvider_Impl {
    fn ProviderOptions(&self) -> WinResult<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _patternid: UIA_PATTERN_ID) -> WinResult<IUnknown> {
        Err(WinError::from_hresult(E_FAIL))
    }

    fn GetPropertyValue(&self, propertyid: UIA_PROPERTY_ID) -> WinResult<VARIANT> {
        unsafe {
            let hwnd = HWND(self.hwnd_raw as *mut _);
            if !IsWindow(Some(hwnd)).as_bool() {
                return Err(WinError::from_hresult(E_FAIL));
            }
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowState;
            if ptr.is_null() {
                return Err(WinError::from_hresult(E_FAIL));
            }
            let st = &*ptr;
            let (ctrl_type, name, value) = describe_focus_target(st, st.focused);
            if propertyid == UIA_ControlTypePropertyId {
                return Ok(variant_i4(ctrl_type));
            }
            if propertyid == UIA_NamePropertyId {
                let full = if value.is_empty() {
                    name
                } else {
                    format!("{name}: {value}")
                };
                return Ok(variant_bstr(&full));
            }
            if propertyid == UIA_ValueValuePropertyId {
                return Ok(variant_bstr(&value));
            }
            Ok(VARIANT::default())
        }
    }

    fn HostRawElementProvider(&self) -> WinResult<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(HWND(self.hwnd_raw as *mut _)) }
    }
}

unsafe fn notify_uia_focus(hwnd: HWND) {
    if UiaClientsAreListening().as_bool() {
        let provider: IRawElementProviderSimple = SettingsUiaProvider {
            hwnd_raw: hwnd.0 as isize,
        }
        .into();
        let _ = UiaRaiseAutomationEvent(&provider, UIA_AutomationFocusChangedEventId);
    }
}

fn build_focus_ring(st: &WindowState) -> Vec<HitTarget> {
    if st.tab == UiTab::History {
        let mut ring = vec![HitTarget::Tab(0), HitTarget::HistorySelectAll];
        if st.selected_history.iter().any(|&b| b) {
            ring.push(HitTarget::HistoryDeleteSelected);
        }
        if !st.history.entries.is_empty() {
            ring.push(HitTarget::HistoryClearAll);
            let idx = match st.focused {
                Some(HitTarget::HistoryLoad(i)) if i < st.history.entries.len() => i,
                _ => st.history_scroll.min(st.history.entries.len().saturating_sub(1)),
            };
            ring.push(HitTarget::HistoryLoad(idx));
        }
        ring.push(HitTarget::HistoryBack);
        ring.push(HitTarget::Quit);
        return ring;
    }

    vec![
        HitTarget::Tab(0),
        HitTarget::ChooseMedia,
        HitTarget::ClearMedia,
        HitTarget::ColorMode(0),
        HitTarget::FgColor,
        HitTarget::BgColor,
        HitTarget::RampPreset(0),
        HitTarget::RampEdit,
        HitTarget::Slider(0),
        HitTarget::Slider(1),
        HitTarget::Slider(2),
        HitTarget::Slider(3),
        HitTarget::FitMode(0),
        HitTarget::Rotation(0),
        HitTarget::AutoPause,
        HitTarget::StartWithWindows,
        HitTarget::Apply,
        HitTarget::Reset,
        HitTarget::Quit,
    ]
}

unsafe fn handle_keydown(hwnd: HWND, st: &mut WindowState, vk: u16) -> bool {
    if vk == VK_ESCAPE.0 {
        UI_EVENTS.with(|q| q.borrow_mut().push(UiEvent::CloseWindow));
        return true;
    }
    if vk == VK_TAB.0 {
        st.keyboard_nav = true;
        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
        let ring = build_focus_ring(st);
        if ring.is_empty() {
            return true;
        }
        let next = match st.focused.and_then(|f| ring.iter().position(|&r| r == f)) {
            Some(pos) if shift => ring[(pos + ring.len() - 1) % ring.len()],
            Some(pos) => ring[(pos + 1) % ring.len()],
            None if shift => *ring.last().unwrap(),
            None => ring[0],
        };
        st.focused = Some(next);
        ensure_focus_visible(st, next);
        sync_ramp_edit_pos(st);
        if next == HitTarget::RampEdit && !st.ramp_edit.0.is_null() {
            let _ = SetFocus(Some(st.ramp_edit));
        } else {
            let _ = SetFocus(Some(hwnd));
        }
        notify_uia_focus(hwnd);
        return true;
    }

    if vk == VK_RETURN.0 {
        let activate = match st.focused {
            Some(
                t @ (HitTarget::ChooseMedia
                | HitTarget::ClearMedia
                | HitTarget::FgColor
                | HitTarget::BgColor
                | HitTarget::Reset
                | HitTarget::Quit
                | HitTarget::HistorySelectAll
                | HitTarget::HistoryDeleteSelected
                | HitTarget::HistoryClearAll
                | HitTarget::HistoryLoad(_)
                | HitTarget::HistoryBack),
            ) => t,
            _ => HitTarget::Apply,
        };
        handle_click(hwnd, st, activate);
        return true;
    }

    if st.focused == Some(HitTarget::RampEdit) {
        return false;
    }

    if vk == VK_LEFT.0 || vk == VK_RIGHT.0 {
        let step: i32 = if vk == VK_RIGHT.0 { 1 } else { -1 };
        st.keyboard_nav = true;
        match st.focused {
            Some(HitTarget::Tab(_)) => {
                let next_tab = if st.tab == UiTab::Settings {
                    UiTab::History
                } else {
                    UiTab::Settings
                };
                switch_tab(hwnd, st, next_tab);
                st.focused = Some(HitTarget::Tab(0));
                notify_uia_focus(hwnd);
                return true;
            }
            Some(HitTarget::ColorMode(_)) => {
                let cur = i32::from(st.draft.color_mode == ColorMode::Monochrome);
                let next = (cur + step).rem_euclid(2) as usize;
                handle_click(hwnd, st, HitTarget::ColorMode(next));
                notify_uia_focus(hwnd);
                return true;
            }
            Some(HitTarget::RampPreset(_)) => {
                let cur = match classify_ramp(&st.draft.char_ramp) {
                    RampPreset::Standard => 0,
                    RampPreset::Dense => 1,
                    RampPreset::Blocks => 2,
                    RampPreset::Custom => 3,
                };
                let next = (cur + step).rem_euclid(4) as usize;
                handle_click(hwnd, st, HitTarget::RampPreset(next));
                notify_uia_focus(hwnd);
                return true;
            }
            Some(HitTarget::FitMode(_)) => {
                let cur = match st.draft.fit_mode {
                    FitMode::Cover => 0,
                    FitMode::Contain => 1,
                    FitMode::Stretch => 2,
                };
                let next = (cur + step).rem_euclid(3) as usize;
                handle_click(hwnd, st, HitTarget::FitMode(next));
                notify_uia_focus(hwnd);
                return true;
            }
            Some(HitTarget::Rotation(_)) => {
                let cur = match st.draft.rotation {
                    Rotation::Deg0 => 0,
                    Rotation::Deg90 => 1,
                    Rotation::Deg180 => 2,
                    Rotation::Deg270 => 3,
                };
                let next = (cur + step).rem_euclid(4) as usize;
                handle_click(hwnd, st, HitTarget::Rotation(next));
                notify_uia_focus(hwnd);
                return true;
            }
            Some(HitTarget::Slider(idx)) => {
                match idx {
                    0 => st.draft.cell_size = (st.draft.cell_size + step as f32).clamp(2.0, 48.0),
                    1 => {
                        st.draft.brightness =
                            ((st.draft.brightness + step as f32 * 0.05) * 100.0).round() / 100.0;
                        st.draft.brightness = st.draft.brightness.clamp(-0.5, 0.5);
                    }
                    2 => {
                        st.draft.contrast =
                            ((st.draft.contrast + step as f32 * 0.1) * 100.0).round() / 100.0;
                        st.draft.contrast = st.draft.contrast.clamp(0.2, 3.0);
                    }
                    _ => {
                        let next_fps = st.draft.fps_cap as i32 + step * 5;
                        st.draft.fps_cap = next_fps.clamp(5, 60) as u32;
                    }
                }
                emit_preview(st);
                notify_uia_focus(hwnd);
                return true;
            }
            _ => return false,
        }
    }

    if st.tab == UiTab::History && !st.history.entries.is_empty() && (vk == VK_UP.0 || vk == VK_DOWN.0) {
        st.keyboard_nav = true;
        let (_, _, _, _, _, vis_rows) = st.layout.hist_adaptive(st.client_h);
        let len = st.history.entries.len();
        let next_idx = match st.focused {
            Some(HitTarget::HistoryLoad(i)) => {
                if vk == VK_DOWN.0 {
                    (i + 1).min(len - 1)
                } else {
                    i.saturating_sub(1)
                }
            }
            _ => st.history_scroll.min(len - 1),
        };
        st.focused = Some(HitTarget::HistoryLoad(next_idx));
        if next_idx < st.history_scroll {
            st.history_scroll = next_idx;
        } else if next_idx >= st.history_scroll + vis_rows {
            st.history_scroll = next_idx + 1 - vis_rows;
        }
        notify_uia_focus(hwnd);
        return true;
    }

    if vk == VK_SPACE.0 {
        st.keyboard_nav = true;
        if let Some(target) = st.focused {
            match target {
                HitTarget::Tab(_) => {
                    let next = usize::from(st.tab == UiTab::Settings);
                    handle_click(hwnd, st, HitTarget::Tab(next));
                }
                HitTarget::ColorMode(_) => {
                    let next = usize::from(st.draft.color_mode == ColorMode::TrueColor);
                    handle_click(hwnd, st, HitTarget::ColorMode(next));
                }
                HitTarget::HistoryLoad(idx) => {
                    handle_click(hwnd, st, HitTarget::HistoryCheck(idx));
                }
                other => handle_click(hwnd, st, other),
            }
            notify_uia_focus(hwnd);
            return true;
        }
    }

    if vk == VK_DELETE.0 && st.tab == UiTab::History {
        if let Some(HitTarget::HistoryLoad(idx)) = st.focused {
            st.keyboard_nav = true;
            handle_click(hwnd, st, HitTarget::HistoryDeleteOne(idx));
            return true;
        }
    }

    false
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
    if msg == WM_KEYDOWN
        && wparam.0 == 0x41
        && (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
        && GetKeyState(0x12) >= 0
    {
        let _ = SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        return LRESULT(0);
    }
    if msg == WM_KEYDOWN && (vk == VK_RETURN.0 || vk == VK_ESCAPE.0 || vk == VK_TAB.0) {
        let parent = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
        if !parent.0.is_null() {
            let _ = PostMessageW(Some(parent), WM_KEYDOWN, wparam, lparam);
        }
        return LRESULT(0);
    }
    if msg == WM_CHAR && (wparam.0 == 1 || wparam.0 == 9 || wparam.0 == 13 || wparam.0 == 27) {
        return LRESULT(0);
    }
    let orig = EDIT_ORIG_PROC.load(Ordering::Relaxed);
    let proc: WNDPROC = std::mem::transmute(orig);
    CallWindowProcW(proc, hwnd, msg, wparam, lparam)
}

fn center_in_work_area(work: RECT, win_w: i32, win_h: i32) -> (i32, i32) {
    let x = (work.left + (work.right - work.left - win_w) / 2)
        .clamp(work.left, (work.right - win_w).max(work.left));
    let y = (work.top + (work.bottom - work.top - win_h) / 2)
        .clamp(work.top, (work.bottom - win_h).max(work.top));
    (x, y)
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
                0,
                CLIENT_H,
                0,
                0
            ),
            Some(HitTarget::Tab(1))
        );

        let (row, chk, del) = l.hist_row_rects(0);
        assert_eq!(
            l.hit_test(
                (chk.left + chk.right) / 2,
                (chk.top + chk.bottom) / 2,
                UiTab::History,
                3,
                0,
                CLIENT_H,
                0,
                0
            ),
            Some(HitTarget::HistoryCheck(0))
        );
        assert_eq!(
            l.hit_test(
                (del.left + del.right) / 2,
                (del.top + del.bottom) / 2,
                UiTab::History,
                3,
                0,
                CLIENT_H,
                0,
                0
            ),
            Some(HitTarget::HistoryDeleteOne(0))
        );
        assert_eq!(
            l.hit_test(
                (row.left + row.right) / 2,
                (row.top + row.bottom) / 2,
                UiTab::History,
                3,
                0,
                CLIENT_H,
                0,
                0
            ),
            Some(HitTarget::HistoryLoad(0))
        );
    }

    #[test]
    fn compact_layout_fits_within_client_bounds_and_clamps_to_work_area() {
        let l = UiLayout::new(96);
        assert!(l.cards[5].bottom < l.apply_btn.top);
        assert!(l.apply_btn.bottom < CLIENT_H);

        let (_, last_chk, last_del) = l.hist_row_rects(HIST_PAGE_ROWS - 1);
        assert!(last_chk.bottom < l.hist_list_card.bottom - 24);
        assert!(last_del.bottom < l.hist_list_card.bottom - 24);

        // Centered inside a normal 1920x1080@150% work area (1280x672 DIP).
        let (x, y) = center_in_work_area(
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 672,
            },
            496,
            671,
        );
        assert_eq!(x, 392);
        assert_eq!(y, 0);

        // If work area is shorter than the window, clamp to top instead of going off-screen.
        let (_, clipped_y) = center_in_work_area(
            RECT {
                left: 0,
                top: 40,
                right: 1024,
                bottom: 600,
            },
            496,
            671,
        );
        assert_eq!(clipped_y, 40);

        let track = l.hist_scroll_track;
        assert_eq!(scroll_from_y(track, track.top, 20, HIST_PAGE_ROWS), 0);
        assert_eq!(
            scroll_from_y(track, track.bottom, 20, HIST_PAGE_ROWS),
            20 - HIST_PAGE_ROWS
        );
        let top_thumb = scrollbar_thumb_rect(track, 0, 20, HIST_PAGE_ROWS);
        let bot_thumb = scrollbar_thumb_rect(track, 20 - HIST_PAGE_ROWS, 20, HIST_PAGE_ROWS);
        assert_eq!(top_thumb.top, track.top);
        assert_eq!(bot_thumb.bottom, track.bottom);

        // Adaptive History and Settings hit-testing on a short 540 DIP viewport.
        let (_, _, _, back_btn, _, vis_short) = l.hist_adaptive(540);
        assert!(back_btn.bottom < 540);
        assert!((4..HIST_PAGE_ROWS).contains(&vis_short));

        let (ct, name, val) = describe_focus_target(
            &WindowState {
                tab: UiTab::Settings,
                draft: AppConfig::default(),
                active_snapshot: AppConfig::default(),
                last_preview_sent: AppConfig::default(),
                history: WallpaperHistory::default(),
                selected_history: Vec::new(),
                history_scroll: 0,
                start_with_windows: false,
                active_start_with_windows: false,
                monitor_count: 1,
                status_text: "Active on Desktop".to_string(),
                media_error: None,
                has_error: false,
                layout: UiLayout::new(96),
                font_title: HFONT(null_mut()),
                font_card: HFONT(null_mut()),
                font_normal: HFONT(null_mut()),
                font_small: HFONT(null_mut()),
                font_mono: HFONT(null_mut()),
                font_bold: HFONT(null_mut()),
                ramp_edit: HWND(null_mut()),
                edit_bg_brush: HBRUSH(null_mut()),
                edit_focused: false,
                suppress_edit_change: false,
                custom_mode_pinned: false,
                hover: None,
                pressed: None,
                focused: None,
                keyboard_nav: false,
                active_slider: None,
                scrolling_history: false,
                scrolling_settings: false,
                client_h: CLIENT_H,
                settings_scroll: 0,
                settings_max_scroll: 0,
                confirm_clear_until: None,
            },
            Some(HitTarget::Slider(0)),
        );
        assert_eq!(ct, UIA_SliderControlTypeId.0);
        assert_eq!(name, "Cell Size");
        assert!(val.ends_with(" px"));

        let apply_hit_y = l.apply_btn.top + 10 - 100;
        assert_eq!(
            l.hit_test(
                (l.apply_btn.left + l.apply_btn.right) / 2,
                apply_hit_y,
                UiTab::Settings,
                0,
                0,
                532,
                100,
                100
            ),
            Some(HitTarget::Apply)
        );
    }
}

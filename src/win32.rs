use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::core::{Interface, BOOL, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
    HANDLE, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Console::{
    AttachConsole, SetConsoleCtrlHandler, ATTACH_PARENT_PROCESS, CTRL_BREAK_EVENT,
    CTRL_CLOSE_EVENT, CTRL_C_EVENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_ACCEPTS_NOTIFICATIONS, QUNS_APP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumChildWindows, EnumWindows, FindWindowExW,
    FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsWindow,
    IsWindowVisible, MessageBoxW, RegisterClassW, RegisterWindowMessageW, SendMessageTimeoutW,
    SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_BOTTOM,
    MB_ICONERROR, MB_OK, SMTO_NORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WNDCLASSW, WM_DISPLAYCHANGE, WM_ERASEBKGND, WM_NCHITTEST,
    WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy)]
struct WallpaperHostParent {
    parent: HWND,
    insert_after: Option<HWND>,
    push_behind: Option<HWND>,
    origin_x: i32,
    origin_y: i32,
    mode: &'static str,
}

pub struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    let name = to_wide("Local\\ChiselithSingleInstance");
    let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }.ok()?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(handle);
        }
        return None;
    }
    Some(SingleInstanceGuard(handle))
}

struct GpuTexture2D {
    width: u32,
    height: u32,
    _tex: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
}

pub struct DcompHostSet {
    d3d_device: ID3D11Device,
    d3d_ctx: ID3D11DeviceContext,
    _dcomp_dev: IDCompositionDevice,
    parent_hwnd: HWND,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cbuf: ID3D11Buffer,
    media_tex: Option<GpuTexture2D>,
    glyph_tex: Option<(String, u32, u32, u32, GpuTexture2D)>,
    pub hosts: Vec<MonitorSurfaceHost>,
}

pub struct MonitorSurfaceHost {
    pub monitor: MonitorRect,
    hwnd: HWND,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    swap_chain: IDXGISwapChain1,
    rtv: ID3D11RenderTargetView,
    logged_present: bool,
}

fn create_srv_texture(
    device: &ID3D11Device,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    initial_data: &[u8],
    pitch: u32,
) -> windows::core::Result<GpuTexture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width.max(1),
        Height: height.max(1),
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let sub = D3D11_SUBRESOURCE_DATA {
        pSysMem: initial_data.as_ptr().cast(),
        SysMemPitch: pitch,
        SysMemSlicePitch: 0,
    };
    let mut tex: Option<ID3D11Texture2D> = None;
    let mut srv: Option<ID3D11ShaderResourceView> = None;
    unsafe {
        device.CreateTexture2D(&desc, Some(&sub), Some(&mut tex))?;
        let tex = tex.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        device.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
        let srv = srv.ok_or_else(|| windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?;
        Ok(GpuTexture2D {
            width,
            height,
            _tex: tex,
            srv,
        })
    }
}

impl DcompHostSet {
    pub fn ensure_media_texture(&mut self, width: u32, height: u32, rgba: &[u8]) {
        let pitch = width.max(1) * 4;
        if let Some(existing) = &self.media_tex {
            if existing.width == width && existing.height == height {
                unsafe {
                    self.d3d_ctx.UpdateSubresource(
                        &existing._tex,
                        0,
                        None,
                        rgba.as_ptr().cast(),
                        pitch,
                        0,
                    );
                }
                return;
            }
        }
        match create_srv_texture(
            &self.d3d_device,
            width,
            height,
            DXGI_FORMAT_R8G8B8A8_UNORM,
            rgba,
            pitch,
        ) {
            Ok(tex) => self.media_tex = Some(tex),
            Err(e) => crate::log_runtime(&format!("media texture create failed: {e}")),
        }
    }

    pub fn ensure_glyph_atlas(
        &mut self,
        ramp: &str,
        cell_w: u32,
        cell_h: u32,
        build_strip: impl FnOnce() -> (u32, Vec<u8>),
    ) -> u32 {
        if let Some((r, cw, ch, count, _)) = &self.glyph_tex {
            if r == ramp && *cw == cell_w && *ch == cell_h {
                return *count;
            }
        }
        let (count, strip) = build_strip();
        let tex_w = count.max(1) * cell_w.max(1);
        match create_srv_texture(
            &self.d3d_device,
            tex_w,
            cell_h.max(1),
            DXGI_FORMAT_R8_UNORM,
            &strip,
            tex_w,
        ) {
            Ok(tex) => {
                self.glyph_tex = Some((ramp.to_string(), cell_w, cell_h, count, tex));
            }
            Err(e) => crate::log_runtime(&format!("glyph atlas create failed: {e}")),
        }
        count
    }

    pub fn present_ascii(&mut self, index: usize, params: &[f32; 20]) {
        let Some(host) = self.hosts.get_mut(index) else {
            return;
        };
        let (Some(media), Some((_, _, _, _, glyph))) = (&self.media_tex, &self.glyph_tex) else {
            return;
        };
        let res: windows::core::Result<()> = unsafe {
            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: host.monitor.width.max(1) as f32,
                Height: host.monitor.height.max(1) as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            self.d3d_ctx.UpdateSubresource(
                &self.cbuf,
                0,
                None,
                params.as_ptr().cast(),
                0,
                0,
            );
            let rtvs = [Some(host.rtv.clone())];
            let srvs = [Some(media.srv.clone()), Some(glyph.srv.clone())];
            let cbs = [Some(self.cbuf.clone())];
            self.d3d_ctx.OMSetRenderTargets(Some(&rtvs), None);
            self.d3d_ctx.RSSetViewports(Some(&[vp]));
            self.d3d_ctx
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.d3d_ctx.VSSetShader(&self.vs, None);
            self.d3d_ctx.PSSetShader(&self.ps, None);
            self.d3d_ctx.PSSetConstantBuffers(0, Some(&cbs));
            self.d3d_ctx.PSSetShaderResources(0, Some(&srvs));
            self.d3d_ctx.Draw(3, 0);
            let empty_srvs: [Option<ID3D11ShaderResourceView>; 2] = [None, None];
            self.d3d_ctx.PSSetShaderResources(0, Some(&empty_srvs));
            host.swap_chain.Present(0, DXGI_PRESENT(0)).ok()
        };
        if let Err(e) = res {
            crate::log_runtime(&format!("swap_chain.Present failed: {e}"));
        } else if !host.logged_present {
            host.logged_present = true;
            crate::log_runtime("DirectComposition D3D11 shader Present succeeded");
        }
    }

    pub fn is_parent_alive(&self) -> bool {
        !self.parent_hwnd.0.is_null() && unsafe { IsWindow(Some(self.parent_hwnd)).as_bool() }
    }

    pub fn monitors_match(&self, current: &[MonitorRect]) -> bool {
        self.hosts.len() == current.len()
            && self
                .hosts
                .iter()
                .zip(current.iter())
                .all(|(h, m)| h.monitor == *m)
    }
}

impl Drop for MonitorSurfaceHost {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

pub fn enumerate_monitors() -> Vec<MonitorRect> {
    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let out = &mut *(lparam.0 as *mut Vec<MonitorRect>);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcMonitor;
            out.push(MonitorRect {
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(1) as u32,
                height: (r.bottom - r.top).max(1) as u32,
            });
        }
        BOOL(1)
    }

    let mut monitors = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_proc),
            LPARAM(&mut monitors as *mut Vec<MonitorRect> as isize),
        );
    }
    monitors
}

pub fn create_monitor_hosts() -> Result<(DcompHostSet, String), String> {
    let monitors = enumerate_monitors();
    if monitors.is_empty() {
        return Err("No monitors detected via EnumDisplayMonitors".to_string());
    }

    let host_parent = find_wallpaper_parent()
        .ok_or_else(|| "Could not locate Windows Progman/WorkerW desktop host".to_string())?;

    let mut d3d_device: Option<ID3D11Device> = None;
    let mut d3d_ctx: Option<ID3D11DeviceContext> = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            None,
            Some(&mut d3d_ctx),
        )
    }
    .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;

    let d3d_device = d3d_device.ok_or("D3D11CreateDevice returned no device")?;
    let d3d_ctx = d3d_ctx.ok_or("D3D11CreateDevice returned no context")?;
    let dxgi_dev: IDXGIDevice = d3d_device
        .cast()
        .map_err(|e| format!("IDXGIDevice cast failed: {e}"))?;
    let dcomp_dev: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_dev) }
        .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;
    let factory: IDXGIFactory2 = unsafe { dxgi_dev.GetAdapter() }
        .and_then(|a| unsafe { a.GetParent() })
        .map_err(|e| format!("IDXGIFactory2 lookup failed: {e}"))?;

    let mut vs: Option<ID3D11VertexShader> = None;
    let mut ps: Option<ID3D11PixelShader> = None;
    let mut cbuf: Option<ID3D11Buffer> = None;
    let cbuf_desc = D3D11_BUFFER_DESC {
        ByteWidth: 80,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
        StructureByteStride: 0,
    };
    unsafe {
        d3d_device
            .CreateVertexShader(include_bytes!("../assets/ascii_vs.dxbc"), None, Some(&mut vs))
            .map_err(|e| format!("CreateVertexShader failed: {e}"))?;
        d3d_device
            .CreatePixelShader(include_bytes!("../assets/ascii_ps.dxbc"), None, Some(&mut ps))
            .map_err(|e| format!("CreatePixelShader failed: {e}"))?;
        d3d_device
            .CreateBuffer(&cbuf_desc, None, Some(&mut cbuf))
            .map_err(|e| format!("CreateBuffer failed: {e}"))?;
    }
    let vs = vs.ok_or("CreateVertexShader returned none")?;
    let ps = ps.ok_or("CreatePixelShader returned none")?;
    let cbuf = cbuf.ok_or("CreateBuffer returned none")?;

    let class_name = register_host_class()?;
    let hinst = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
    let mut hosts = Vec::with_capacity(monitors.len());

    for mon in monitors {
        let rel_x = mon.x - host_parent.origin_x;
        let rel_y = mon.y - host_parent.origin_y;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(to_wide("ChiselithSurface").as_ptr()),
                WS_POPUP | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                mon.x,
                mon.y,
                mon.width as i32,
                mon.height as i32,
                None,
                None,
                Some(hinst.into()),
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

        unsafe {
            let old_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let new_style = (old_style & !(WS_POPUP.0 as isize)) | (WS_CHILD.0 as isize);
            let _ = SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);
            if let Err(e) = SetParent(hwnd, Some(host_parent.parent)) {
                crate::log_runtime(&format!("SetParent failed: {e}"));
            }
            let z = host_parent.insert_after.unwrap_or(HWND_BOTTOM);
            if let Err(e) = SetWindowPos(
                hwnd,
                Some(z),
                rel_x,
                rel_y,
                mon.width as i32,
                mon.height as i32,
                SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            ) {
                crate::log_runtime(&format!("SetWindowPos failed: {e}"));
            }
            if let Some(workerw) = host_parent.push_behind {
                let _ = SetWindowPos(
                    workerw,
                    Some(hwnd),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }

        let target = unsafe { dcomp_dev.CreateTargetForHwnd(hwnd, true) }
            .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
        let visual = unsafe { dcomp_dev.CreateVisual() }
            .map_err(|e| format!("CreateVisual failed: {e}"))?;
        let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: mon.width.max(1),
            Height: mon.height.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };
        let swap_chain = unsafe { factory.CreateSwapChainForComposition(&d3d_device, &sc_desc, None) }
            .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?;
        let rtv = unsafe {
            let backbuf: ID3D11Texture2D = swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("swap_chain.GetBuffer failed: {e}"))?;
            let mut view: Option<ID3D11RenderTargetView> = None;
            d3d_device
                .CreateRenderTargetView(&backbuf, None, Some(&mut view))
                .map_err(|e| format!("CreateRenderTargetView failed: {e}"))?;
            view.ok_or("CreateRenderTargetView returned none")?
        };
        unsafe {
            visual
                .SetContent(&swap_chain)
                .and_then(|()| target.SetRoot(&visual))
        }
        .map_err(|e| format!("DirectComposition tree bind failed: {e}"))?;

        hosts.push(MonitorSurfaceHost {
            monitor: mon,
            hwnd,
            _target: target,
            _visual: visual,
            swap_chain,
            rtv,
            logged_present: false,
        });
    }

    unsafe { dcomp_dev.Commit() }.map_err(|e| format!("dcomp.Commit failed: {e}"))?;
    log_child_zorder(host_parent.parent);

    let summary = format!(
        "mode={} parent=0x{:X} insert_after={:?} origin=({}, {}) monitors={} (D3D11+DComp)",
        host_parent.mode,
        host_parent.parent.0 as usize,
        host_parent.insert_after.map(|h| h.0 as usize),
        host_parent.origin_x,
        host_parent.origin_y,
        hosts.len()
    );
    Ok((
        DcompHostSet {
            d3d_device,
            d3d_ctx,
            _dcomp_dev: dcomp_dev,
            parent_hwnd: host_parent.parent,
            vs,
            ps,
            cbuf,
            media_tex: None,
            glyph_tex: None,
            hosts,
        },
        summary,
    ))
}

pub fn trim_process_working_set(raw_handle: isize) {
    if raw_handle != 0 {
        unsafe {
            let _ = EmptyWorkingSet(HANDLE(raw_handle as *mut std::ffi::c_void));
        }
    }
}

pub fn trim_working_set() {
    unsafe {
        trim_process_working_set(GetCurrentProcess().0 as isize);
    }
}

pub fn should_auto_pause(settings_hwnd: Option<isize>) -> bool {
    if let Ok(state) = unsafe { SHQueryUserNotificationState() } {
        if state != QUNS_ACCEPTS_NOTIFICATIONS && state != QUNS_APP {
            return true;
        }
    }

    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    if settings_hwnd.is_some_and(|s| s == fg.0 as isize) {
        return false;
    }

    let class = window_class_name(fg);
    if matches!(
        class.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    ) {
        return false;
    }

    let mut win_rect = RECT::default();
    if unsafe { GetWindowRect(fg, &mut win_rect) }.is_err() {
        return false;
    }

    let hmon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
        return false;
    }

    let m = info.rcMonitor;
    win_rect.left <= m.left
        && win_rect.top <= m.top
        && win_rect.right >= m.right
        && win_rect.bottom >= m.bottom
}

fn find_wallpaper_parent() -> Option<WallpaperHostParent> {
    let progman = unsafe { FindWindowW(PCWSTR(to_wide("Progman").as_ptr()), None) }.ok()?;
    if progman.0.is_null() {
        return None;
    }

    let mut result = 0usize;
    unsafe {
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0x0D),
            LPARAM(1),
            SMTO_NORMAL,
            1000,
            Some(&mut result),
        );
    }

    #[derive(Default)]
    struct Search {
        sibling_workerw: Option<HWND>,
        defview: Option<HWND>,
    }

    unsafe extern "system" fn find_defview_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut Search);
        let defview = FindWindowExW(
            Some(hwnd),
            None,
            PCWSTR(to_wide("SHELLDLL_DefView").as_ptr()),
            None,
        );
        if let Ok(dv) = defview {
            if !dv.0.is_null() {
                state.defview = Some(dv);
                if let Ok(workerw) = FindWindowExW(
                    None,
                    Some(hwnd),
                    PCWSTR(to_wide("WorkerW").as_ptr()),
                    None,
                ) {
                    if !workerw.0.is_null() {
                        state.sibling_workerw = Some(workerw);
                    }
                }
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut search = Search::default();
    unsafe {
        let _ = EnumWindows(
            Some(find_defview_proc),
            LPARAM(&mut search as *mut Search as isize),
        );
    }

    if let Some(workerw) = search.sibling_workerw {
        let rect = window_rect(workerw);
        return Some(WallpaperHostParent {
            parent: workerw,
            insert_after: None,
            push_behind: None,
            origin_x: rect.left,
            origin_y: rect.top,
            mode: "win10_sibling_workerw",
        });
    }

    unsafe {
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            WPARAM(0),
            LPARAM(0),
            SMTO_NORMAL,
            1000,
            Some(&mut result),
        );
    }
    let mut search2 = Search::default();
    unsafe {
        let _ = EnumWindows(
            Some(find_defview_proc),
            LPARAM(&mut search2 as *mut Search as isize),
        );
    }
    if let Some(workerw) = search2.sibling_workerw {
        let rect = window_rect(workerw);
        return Some(WallpaperHostParent {
            parent: workerw,
            insert_after: None,
            push_behind: None,
            origin_x: rect.left,
            origin_y: rect.top,
            mode: "win10_sibling_workerw_fallback",
        });
    }

    let direct_defview = unsafe {
        FindWindowExW(
            Some(progman),
            None,
            PCWSTR(to_wide("SHELLDLL_DefView").as_ptr()),
            None,
        )
    }
    .ok()
    .filter(|h| !h.0.is_null())
    .or(search2.defview)
    .or(search.defview);

    let child_workerw = unsafe {
        FindWindowExW(
            Some(progman),
            None,
            PCWSTR(to_wide("WorkerW").as_ptr()),
            None,
        )
    }
    .ok()
    .filter(|h| !h.0.is_null());

    let prog_rect = window_rect(progman);
    Some(WallpaperHostParent {
        parent: progman,
        insert_after: direct_defview,
        push_behind: child_workerw,
        origin_x: prog_rect.left,
        origin_y: prog_rect.top,
        mode: "win11_progman_behind_defview",
    })
}

fn log_child_zorder(parent: HWND) {
    unsafe extern "system" fn dump_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let cls = window_class_name(hwnd);
        let vis = IsWindowVisible(hwnd).as_bool();
        let r = window_rect(hwnd);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        crate::log_runtime(&format!(
            "  child 0x{:X} class='{}' vis={} rect=({},{},{},{}) style=0x{:X} ex=0x{:X}",
            hwnd.0 as usize, cls, vis, r.left, r.top, r.right, r.bottom, style, ex
        ));
        BOOL(1)
    }
    crate::log_runtime(&format!("children of 0x{:X}:", parent.0 as usize));
    unsafe {
        let _ = EnumChildWindows(Some(parent), Some(dump_proc), LPARAM(0));
    }
}

fn window_rect(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut rect);
    }
    rect
}

fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len])
}

fn register_host_class() -> Result<Vec<u16>, String> {
    let class_name = to_wide("ChiselithHostClass");
    let hinst = unsafe { GetModuleHandleW(None) }.map_err(|e| e.to_string())?;
    let wc = WNDCLASSW {
        lpfnWndProc: Some(host_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&wc);
    }
    Ok(class_name)
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(-1),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

static CTRL_C_QUIT: AtomicBool = AtomicBool::new(false);

pub fn install_ctrl_c_handler() {
    unsafe extern "system" fn handler(ctrl_type: u32) -> BOOL {
        if matches!(ctrl_type, CTRL_C_EVENT | CTRL_BREAK_EVENT | CTRL_CLOSE_EVENT) {
            CTRL_C_QUIT.store(true, Ordering::Relaxed);
            return BOOL(1);
        }
        BOOL(0)
    }

    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        let _ = SetConsoleCtrlHandler(Some(handler), true);
    }
}

pub fn ctrl_c_requested() -> bool {
    CTRL_C_QUIT.load(Ordering::Relaxed)
}

pub fn show_error_box(title: &str, message: &str) {
    let title_w = to_wide(title);
    let msg_w = to_wide(message);
    unsafe {
        let _ = MessageBoxW(
            None,
            PCWSTR(msg_w.as_ptr()),
            PCWSTR(title_w.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "Chiselith";

pub fn format_startup_command(exe_path: &std::path::Path) -> String {
    format!("\"{}\" --minimized", exe_path.display())
}

pub fn is_startup_enabled() -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_QUERY_VALUE,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let status = RegQueryValueExW(
            hkey,
            PCWSTR(val_name.as_ptr()),
            None,
            None,
            None,
            None,
        );
        let _ = RegCloseKey(hkey);
        status == ERROR_SUCCESS
    }
}

pub fn set_startup_enabled(enabled: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_SUBKEY);
    let val_name = to_wide(RUN_VALUE_NAME);
    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_err != ERROR_SUCCESS {
        return Err(format!("RegOpenKeyExW failed ({})", open_err.0));
    }

    let res = unsafe {
        if enabled {
            match std::env::current_exe() {
                Ok(exe) => {
                    let cmd = format_startup_command(&exe);
                    let wide = to_wide(&cmd);
                    let bytes: Vec<u8> = wide.iter().flat_map(|w| w.to_le_bytes()).collect();
                    let err = RegSetValueExW(
                        hkey,
                        PCWSTR(val_name.as_ptr()),
                        None,
                        REG_SZ,
                        Some(&bytes),
                    );
                    if err == ERROR_SUCCESS {
                        Ok(())
                    } else {
                        Err(format!("RegSetValueExW failed ({})", err.0))
                    }
                }
                Err(e) => Err(format!("current_exe failed: {e}")),
            }
        } else {
            let err = RegDeleteValueW(hkey, PCWSTR(val_name.as_ptr()));
            if err == ERROR_SUCCESS || err == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(format!("RegDeleteValueW failed ({})", err.0))
            }
        }
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    res
}

static DISPLAY_CHANGED: AtomicBool = AtomicBool::new(false);
static EXPLORER_RESTARTED: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy, Default)]
pub struct ResilienceEvents {
    pub display_changed: bool,
    pub explorer_restarted: bool,
}

// Hidden top-level listener so Windows broadcasts (WM_DISPLAYCHANGE / TaskbarCreated) reach us.
pub struct ResilienceWatcher {
    hwnd: HWND,
}

impl ResilienceWatcher {
    pub fn new() -> Self {
        let tb_msg = unsafe { RegisterWindowMessageW(PCWSTR(to_wide("TaskbarCreated").as_ptr())) };
        TASKBAR_CREATED_MSG.store(tb_msg, Ordering::Relaxed);

        let class_name = to_wide("ChiselithResilienceWnd");
        let hinst = unsafe { GetModuleHandleW(None) }
            .map(|h| h.into())
            .unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(resilience_wnd_proc),
            hInstance: hinst,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        unsafe {
            RegisterClassW(&wc);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(to_wide("ChiselithWatcher").as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst),
                None,
            )
        }
        .unwrap_or(HWND(std::ptr::null_mut()));

        Self { hwnd }
    }

    pub fn poll_events(&self) -> ResilienceEvents {
        ResilienceEvents {
            display_changed: DISPLAY_CHANGED.swap(false, Ordering::AcqRel),
            explorer_restarted: EXPLORER_RESTARTED.swap(false, Ordering::AcqRel),
        }
    }
}

impl Drop for ResilienceWatcher {
    fn drop(&mut self) {
        if !self.hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

unsafe extern "system" fn resilience_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
    if msg == WM_DISPLAYCHANGE {
        DISPLAY_CHANGED.store(true, Ordering::Relaxed);
        return LRESULT(0);
    }
    if tb_msg != 0 && msg == tb_msg {
        EXPLORER_RESTARTED.store(true, Ordering::Relaxed);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::{format_startup_command, MonitorRect};
    use std::path::Path;

    #[test]
    fn startup_command_quotes_exe_and_passes_minimized() {
        let cmd = format_startup_command(Path::new(r"C:\My Folder\chiselith.exe"));
        assert_eq!(cmd, "\"C:\\My Folder\\chiselith.exe\" --minimized");
    }

    #[test]
    fn monitor_rect_equality_detects_topology_or_scaling_change() {
        let a = MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let b = MonitorRect {
            x: 0,
            y: 0,
            width: 2560,
            height: 1440,
        };
        assert_eq!(a, a);
        assert_ne!(a, b);
    }
}

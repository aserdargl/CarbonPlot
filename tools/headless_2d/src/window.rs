use carbonplot_core::navigation::{pan_bounds, wheel_zoom_bounds};
use carbonplot_headless_2d::{Chart, ChartOptions};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    env, fs,
    io::{self, Write},
    mem::size_of,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::Dialogs::{
                GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OPENFILENAMEW,
            },
            HiDpi::*,
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus},
            WindowsAndMessaging::*,
        },
    },
};

const CLASS: windows_sys::core::PCWSTR = w!("CarbonPlot.NativeXY");
const CAPTION: i32 = 25;
const PIN: usize = 100;
const MINIMIZE: usize = 101;
const MAXIMIZE: usize = 102;
const CLOSE: usize = 103;
const EXPORT_SVG: usize = 0x1f10;
const EXPORT_PDF: usize = 0x1f20;

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Placement {
    normal: [i32; 4],
    maximized: bool,
    #[serde(default = "default_dpi")]
    dpi: u32,
}

fn default_dpi() -> u32 {
    96
}
struct Frame {
    viewport: [i32; 2],
    scale: f32,
    bitmap: Vec<u8>,
    size: [i32; 2],
}

struct State<'a> {
    chart: Chart<'a>,
    view: Option<[f64; 4]>,
    frame: Option<Frame>,
    drag: Option<([f64; 2], [f64; 4], [f64; 2])>,
    path: Option<PathBuf>,
    title: Vec<u16>,
    buttons: [HWND; 4],
    font: HFONT,
    last_error: Option<&'static str>,
}

impl Drop for State<'_> {
    fn drop(&mut self) {
        if !self.font.is_null() {
            unsafe { DeleteObject(self.font) };
        }
    }
}

pub(super) fn run(chart: Chart<'_>, options: &ChartOptions) -> io::Result<()> {
    let path = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("CarbonPlot").join("native-xy-window.json"));
    let placement = path
        .as_ref()
        .and_then(|path| fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<Placement>(&data).ok());
    let caption = if options.title.is_empty() {
        "CarbonPlot"
    } else {
        &options.title
    };
    let title = caption
        .encode_utf16()
        .filter(|c| *c != 0)
        .chain([0])
        .collect();
    let state = RefCell::new(State {
        chart,
        view: None,
        frame: None,
        drag: None,
        path,
        title,
        buttons: [null_mut(); 4],
        font: null_mut(),
        last_error: None,
    });
    // The window lives on this thread. The borrowed chart remains alive for
    // the entire message loop and is detached from HWND at WM_NCDESTROY.
    unsafe { run_loop(&state, options, placement) }
}

unsafe fn run_loop(
    state: &RefCell<State<'_>>,
    options: &ChartOptions,
    placement: Option<Placement>,
) -> io::Result<()> {
    let old_context = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let result = launch(state, options, placement);
    if !old_context.is_null() {
        SetThreadDpiAwarenessContext(old_context);
    }
    result
}

unsafe fn launch(
    state: &RefCell<State<'_>>,
    options: &ChartOptions,
    placement: Option<Placement>,
) -> io::Result<()> {
    let instance = GetModuleHandleW(null());
    let icon = LoadIconW(null_mut(), IDI_APPLICATION);
    let wc = WNDCLASSW {
        style: CS_DBLCLKS,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: icon,
        lpszClassName: CLASS,
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
        return Err(io::Error::last_os_error());
    }
    let (rect, show) = restored(placement, options);
    let title = state.borrow().title.clone();
    let window = CreateWindowExW(
        0,
        CLASS,
        title.as_ptr(),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        rect[0],
        rect[1],
        rect[2],
        rect[3],
        null_mut(),
        null_mut(),
        instance,
        (state as *const RefCell<State<'_>>).cast(),
    );
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    for (index, (name, id)) in [
        (w!("Pin"), PIN),
        (w!("−"), MINIMIZE),
        (w!("□"), MAXIMIZE),
        (w!("×"), CLOSE),
    ]
    .into_iter()
    .enumerate()
    {
        let control = CreateWindowExW(
            0,
            w!("BUTTON"),
            name,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_FLAT as u32,
            0,
            0,
            0,
            0,
            window,
            id as HMENU,
            instance,
            null(),
        );
        if control.is_null() {
            let error = io::Error::last_os_error();
            DestroyWindow(window);
            return Err(error);
        }
        state.borrow_mut().buttons[index] = control;
    }
    arrange_caption(window, state);
    let menu = GetSystemMenu(window, 0);
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, EXPORT_SVG, w!("Export SVG…"));
    AppendMenuW(menu, MF_STRING, EXPORT_PDF, w!("Export PDF…"));
    ShowWindow(window, show);
    UpdateWindow(window);
    let mut message = MSG::default();
    loop {
        let more = GetMessageW(&mut message, null_mut(), 0, 0);
        if more < 0 {
            let error = io::Error::last_os_error();
            DestroyWindow(window);
            return Err(error);
        }
        if more == 0 {
            break;
        }
        if IsDialogMessageW(window, &message) == 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    if let Some(error) = state.borrow().last_error {
        return Err(io::Error::other(error));
    }
    Ok(())
}

unsafe fn export(window: HWND, state: &RefCell<State<'_>>, pdf: bool) -> io::Result<()> {
    use std::os::windows::ffi::OsStringExt;
    let mut filename = vec![0; 32_768];
    let (filter, extension, title) = if pdf {
        (w!("PDF (*.pdf)\0*.pdf\0"), w!("pdf"), w!("Export PDF"))
    } else {
        (w!("SVG (*.svg)\0*.svg\0"), w!("svg"), w!("Export SVG"))
    };
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: filter,
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        lpstrDefExt: extension,
        lpstrTitle: title,
        Flags: OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT,
        ..Default::default()
    };
    if GetSaveFileNameW(&mut dialog) == 0 {
        return Ok(());
    }
    let end = filename
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(filename.len());
    let output = PathBuf::from(std::ffi::OsString::from_wide(&filename[..end]));
    let state = state.borrow();
    let mut bytes = Vec::new();
    if pdf {
        state.chart.write_pdf(&mut bytes, state.view, None)?;
    } else {
        state.chart.write_svg(&mut bytes, state.view, None)?;
    }
    fs::File::create(output)?.write_all(&bytes)
}

unsafe fn restored(saved: Option<Placement>, options: &ChartOptions) -> ([i32; 4], i32) {
    let Some(saved) = saved else {
        return (
            [
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                options.width.min(32768) as i32,
                (options.height.min(32768) as i32) + CAPTION,
            ],
            SW_SHOWMAXIMIZED,
        );
    };
    let [l, t, r, b] = saved.normal;
    let rect = RECT {
        left: l,
        top: t,
        right: r,
        bottom: b,
    };
    let handle = MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST);
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(handle, &mut monitor) == 0 {
        return restored(None, options);
    }
    let work = monitor.rcWork;
    let mut dpi = 96;
    let mut vertical = 96;
    GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    let resize = |length: i32| {
        (f64::from(length) * f64::from(dpi) / f64::from(saved.dpi.max(1))).round() as i32
    };
    let width = resize(r.saturating_sub(l)).clamp(160, (work.right - work.left).max(160));
    let height = resize(b.saturating_sub(t)).clamp(145, (work.bottom - work.top).max(145));
    let left = l.clamp(work.left, (work.right - width).max(work.left));
    let top = t.clamp(work.top, (work.bottom - height).max(work.top));
    (
        [left, top, width, height],
        if saved.maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        },
    )
}

unsafe fn remember(window: HWND, state: &RefCell<State<'_>>) {
    let Some(path) = state.borrow().path.clone() else {
        return;
    };
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    if GetWindowPlacement(window, &mut placement) == 0 {
        return;
    }
    let rect = placement.rcNormalPosition;
    // WINDOWPLACEMENT uses work-area coordinates for ordinary top-level windows.
    let handle = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(handle, &mut monitor);
    let dx = monitor.rcWork.left - monitor.rcMonitor.left;
    let dy = monitor.rcWork.top - monitor.rcMonitor.top;
    let data = Placement {
        normal: [
            rect.left + dx,
            rect.top + dy,
            rect.right + dx,
            rect.bottom + dy,
        ],
        maximized: placement.showCmd == SW_SHOWMAXIMIZED as u32
            || placement.flags & WPF_RESTORETOMAXIMIZED != 0,
        dpi: GetDpiForWindow(window).max(96),
    };
    if let (Some(parent), Ok(bytes)) = (path.parent(), serde_json::to_vec(&data)) {
        if fs::create_dir_all(parent).is_ok() {
            let _ = fs::write(path, bytes);
        }
    }
}

unsafe fn scale(window: HWND) -> f32 {
    GetDpiForWindow(window).max(96) as f32 / 96.0
}

unsafe fn arrange_caption(window: HWND, state: &RefCell<State<'_>>) {
    let mut rect = RECT::default();
    GetClientRect(window, &mut rect);
    let scale = scale(window);
    let item = (CAPTION as f32 * scale).round() as i32;
    let (buttons, old_font) = {
        let mut state = state.borrow_mut();
        let mut font = LOGFONTW {
            lfHeight: -(12.0 * scale).round() as i32,
            ..Default::default()
        };
        let face: Vec<_> = "Segoe UI".encode_utf16().collect();
        font.lfFaceName[..face.len()].copy_from_slice(&face);
        let current = CreateFontIndirectW(&font);
        let old = std::mem::replace(&mut state.font, current);
        (state.buttons, old)
    };
    for (i, control) in buttons.into_iter().enumerate() {
        if !control.is_null() {
            let font = state.borrow().font;
            SendMessageW(control, WM_SETFONT, font as WPARAM, 1);
            MoveWindow(
                control,
                rect.right - item * (4 - i as i32),
                0,
                item,
                item,
                1,
            );
        }
    }
    if !old_font.is_null() {
        DeleteObject(old_font);
    }
}

fn signed_words(input: LPARAM) -> [i32; 2] {
    [input as i16 as i32, (input >> 16) as i16 as i32]
}

fn inside([x, y]: [f64; 2], [l, t, w, h]: [f64; 4]) -> bool {
    x >= l && x <= l + w && y >= t && y <= t + h
}

unsafe fn paint(window: HWND, state: &RefCell<State<'_>>) {
    let mut paint = PAINTSTRUCT::default();
    let dc = BeginPaint(window, &mut paint);
    if dc.is_null() {
        return;
    }
    if let Ok(mut state) = state.try_borrow_mut() {
        let mut rect = RECT::default();
        GetClientRect(window, &mut rect);
        let scale = scale(window);
        let cap = (CAPTION as f32 * scale).round() as i32;
        FillRect(dc, &rect, GetStockObject(WHITE_BRUSH));
        let mut caption = RECT {
            left: (28.0 * scale).round() as _,
            top: 0,
            right: (rect.right - 4 * cap).max(0),
            bottom: cap,
        };
        if !state.font.is_null() {
            SelectObject(dc, state.font);
        }
        let icon = LoadIconW(null_mut(), IDI_APPLICATION);
        let icon_size = (16.0 * scale).round() as i32;
        DrawIconEx(
            dc,
            (6.0 * scale).round() as i32,
            (cap - icon_size) / 2,
            icon,
            icon_size,
            icon_size,
            0,
            null_mut(),
            DI_NORMAL,
        );
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(
            dc,
            state.title.as_ptr(),
            -1,
            &mut caption,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        let viewport = [rect.right, rect.bottom - cap];
        if viewport.iter().all(|v| *v > 0)
            && !state
                .frame
                .as_ref()
                .is_some_and(|f| f.viewport == viewport && f.scale == scale)
        {
            let [width, height] = viewport.map(|v| (v as f32 / scale).floor() as u32);
            let view = state.view;
            if state.chart.resize(width, height).is_ok() {
                match state.chart.render_scaled(view, scale) {
                    Ok(image) => {
                        let size = [image.width() as i32, image.height() as i32];
                        let mut bitmap = image.take();
                        for p in bitmap.chunks_exact_mut(4) {
                            let uncovered = 255 - p[3];
                            for channel in &mut p[..3] {
                                *channel = channel.saturating_add(uncovered);
                            }
                            p.swap(0, 2);
                        }
                        state.frame = Some(Frame {
                            viewport,
                            scale,
                            size,
                            bitmap,
                        });
                        state.last_error = None;
                    }
                    Err(error) => state.last_error = Some(error),
                }
            }
        }
        if let Some(frame) = &state.frame {
            let [w, h] = frame.size;
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            StretchDIBits(
                dc,
                0,
                cap,
                viewport[0],
                viewport[1],
                0,
                0,
                w,
                h,
                frame.bitmap.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
    EndPaint(window, &paint);
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(l as *const CREATESTRUCTW);
        SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        return 1;
    }
    let pointer = GetWindowLongPtrW(window, GWLP_USERDATA) as *const RefCell<State<'_>>;
    let Some(state) = pointer.as_ref() else {
        return DefWindowProcW(window, message, w, l);
    };
    match message {
        WM_NCCALCSIZE => {
            if w != 0 && IsZoomed(window) != 0 {
                let data = &mut *(l as *mut NCCALCSIZE_PARAMS);
                let monitor = MonitorFromRect(&data.rgrc[0], MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(monitor, &mut info) != 0 {
                    data.rgrc[0] = info.rcWork;
                }
            }
        }
        WM_NCHITTEST => {
            let [x, y] = signed_words(l);
            let mut rect = RECT::default();
            GetWindowRect(window, &mut rect);
            let scale = scale(window);
            let edge = (6.0 * scale).round() as i32;
            let cap = (CAPTION as f32 * scale).round() as i32;
            if IsZoomed(window) == 0 {
                let sides = [
                    x < rect.left + edge,
                    x >= rect.right - edge,
                    y < rect.top + edge,
                    y >= rect.bottom - edge,
                ];
                match sides {
                    [true, _, true, _] => return HTTOPLEFT as _,
                    [_, true, true, _] => return HTTOPRIGHT as _,
                    [true, _, _, true] => return HTBOTTOMLEFT as _,
                    [_, true, _, true] => return HTBOTTOMRIGHT as _,
                    [true, _, _, _] => return HTLEFT as _,
                    [_, true, _, _] => return HTRIGHT as _,
                    [_, _, true, _] => return HTTOP as _,
                    [_, _, _, true] => return HTBOTTOM as _,
                    _ => (),
                }
            }
            let mut client = POINT { x, y };
            ScreenToClient(window, &mut client);
            let mut extent = RECT::default();
            GetClientRect(window, &mut extent);
            if client.y < cap && client.x < extent.right - 4 * cap {
                return HTCAPTION as _;
            }
            return HTCLIENT as _;
        }
        WM_GETMINMAXINFO => {
            let size = &mut *(l as *mut MINMAXINFO);
            let dpi = scale(window);
            size.ptMinTrackSize.x = (180.0 * dpi).round() as i32;
            size.ptMinTrackSize.y = (160.0 * dpi).round() as i32;
        }
        WM_PAINT => paint(window, state),
        WM_ERASEBKGND => return 1,
        WM_SIZE => {
            arrange_caption(window, state);
            InvalidateRect(window, null(), 0);
        }
        WM_DPICHANGED => {
            let rect = &*(l as *const RECT);
            SetWindowPos(
                window,
                null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            arrange_caption(window, state);
            InvalidateRect(window, null(), 0);
        }
        WM_SYSCOMMAND if w & 0xfff0 == EXPORT_SVG || w & 0xfff0 == EXPORT_PDF => {
            if let Err(error) = export(window, state, w & 0xfff0 == EXPORT_PDF) {
                let message: Vec<_> = error.to_string().encode_utf16().chain([0]).collect();
                MessageBoxW(
                    window,
                    message.as_ptr(),
                    w!("CarbonPlot export"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        WM_COMMAND => match w & 0xffff {
            PIN => {
                let pinned = GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_TOPMOST as isize != 0;
                SetWindowPos(
                    window,
                    if pinned { HWND_NOTOPMOST } else { HWND_TOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
                let button = state.borrow().buttons[0];
                SetWindowTextW(button, if pinned { w!("Pin") } else { w!("Unpin") });
            }
            MINIMIZE => {
                ShowWindow(window, SW_MINIMIZE);
            }
            MAXIMIZE => {
                ShowWindow(
                    window,
                    if IsZoomed(window) != 0 {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            }
            CLOSE => {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
            _ => return DefWindowProcW(window, message, w, l),
        },
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_MOUSEWHEEL => {
            let [x, y] = signed_words(l);
            let mut point = POINT { x, y };
            if message == WM_MOUSEWHEEL {
                ScreenToClient(window, &mut point);
            }
            let scale = f64::from(scale(window));
            let cursor = [
                f64::from(point.x) / scale,
                (f64::from(point.y) - (f64::from(CAPTION) * scale).round()) / scale,
            ];
            let mut state = state.borrow_mut();
            if message == WM_MOUSEMOVE {
                if let Some((start, bounds, size)) = state.drag {
                    state.view = Some(pan_bounds(
                        bounds,
                        [cursor[0] - start[0], cursor[1] - start[1]],
                        size,
                        [false, false],
                    ));
                    state.frame = None;
                    InvalidateRect(window, null(), 0);
                }
                return 0;
            }
            let domain = state.chart.domain(state.view);
            if let Ok(plot) = state.chart.plot_bounds(state.view) {
                let next = match message {
                    WM_LBUTTONDOWN if inside(cursor, plot) => {
                        state.drag = Some((cursor, domain, [plot[2], plot[3]]));
                        drop(state);
                        SetFocus(window);
                        SetCapture(window);
                        return 0;
                    }
                    WM_LBUTTONDBLCLK if inside(cursor, plot) => Some(None),
                    WM_MOUSEWHEEL if inside(cursor, plot) => wheel_zoom_bounds(
                        domain,
                        plot,
                        cursor,
                        [false, false],
                        (w >> 16) as i16 as i32,
                        0,
                    )
                    .map(Some),
                    _ => None,
                };
                if let Some(view) = next {
                    state.view = view;
                    state.frame = None;
                    InvalidateRect(window, null(), 0);
                }
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => {
            let drag = state.borrow_mut().drag.take();
            if message == WM_LBUTTONUP && drag.is_some() {
                ReleaseCapture();
            }
        }
        WM_KEYDOWN if w == 0x1b || w == 0x24 => {
            let mut state = state.borrow_mut();
            state.view = None;
            state.frame = None;
            InvalidateRect(window, null(), 0);
        }
        WM_CLOSE => {
            remember(window, state);
            DestroyWindow(window);
        }
        WM_DESTROY => PostQuitMessage(0),
        WM_NCDESTROY => {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            return DefWindowProcW(window, message, w, l);
        }
        _ => return DefWindowProcW(window, message, w, l),
    }
    0
}

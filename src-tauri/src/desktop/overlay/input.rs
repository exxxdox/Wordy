use super::paint::*;
use super::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};

pub(super) unsafe extern "system" fn overlay_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    // Never borrow app state inside a window procedure. Turn actions into queued messages.
    unsafe {
        let action = match msg {
            WM_COMMAND => match wp as u16 as i32 {
                READ => Some(OVERLAY_READ),
                SETTINGS => Some(OVERLAY_SETTINGS),
                ENTRY if wp >> 16 == EN_CHANGE as usize => {
                    sync_hint(hwnd, lp as HWND);
                    enable_read(hwnd, !window_text(lp as HWND).trim().is_empty());
                    None
                }
                ENTRY if wp >> 16 == EN_UPDATE as usize => {
                    sync_hint(hwnd, lp as HWND);
                    None
                }
                _ => None,
            },
            WM_ACTIVATE if wp as u16 == WA_INACTIVE as u16 => Some(OVERLAY_DEACTIVATED),
            WM_WINDOWPOSCHANGED => {
                move_overlay_shadow(hwnd);
                None
            }
            WM_EXITSIZEMOVE => Some(OVERLAY_POSITION),
            WM_CLOSE => Some(OVERLAY_DISMISS),
            WM_LBUTTONDOWN if !GetPropW(hwnd, w!("WordyDrag")).is_null() => {
                SetFocus(GetDlgItem(hwnd, ENTRY));
                ReleaseCapture();
                SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                return 0;
            }
            WM_TIMER if (1..=3).contains(&wp) => {
                KillTimer(hwnd, wp);
                if GetForegroundWindow() == hwnd
                    && IsWindowVisible(hwnd) != 0
                    && GetFocus() != GetDlgItem(hwnd, SETTINGS)
                {
                    SetFocus(GetDlgItem(hwnd, ENTRY));
                }
                return 0;
            }
            WM_TIMER if wp == GLASS_TIMER => {
                // A late WM_TIMER can arrive after the overlay has already closed.
                if IsWindowVisible(hwnd) == 0 || !advance_motion(hwnd, true) {
                    KillTimer(hwnd, GLASS_TIMER);
                }
                return 0;
            }
            WM_SETTINGCHANGE if wp == SPI_SETCLIENTAREAANIMATION as usize => {
                start_motion(hwnd);
                None
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut bounds = RECT::default();
                GetClientRect(hwnd, &mut bounds);
                FillRect(dc, &bounds, overlay_key_brush(hwnd));
                EndPaint(hwnd, &paint);
                return 0;
            }
            WM_DRAWITEM if matches!(wp as i32, PROMPT | READ | SETTINGS) => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                let button = item.hwndItem;
                let width = item.rcItem.right - item.rcItem.left;
                let height = item.rcItem.bottom - item.rcItem.top;
                if width > 0 && height > 0 {
                    // Sample in the child's own bounds so fractional DPI scaling can't shift the icon.
                    let pixels = if wp == PROMPT as usize {
                        waveform_pixels(width, height, capsule_glow(hwnd))
                    } else {
                        let level =
                            |key| GetPropW(button, key) as usize as f32 / BUTTON_STEPS as f32;
                        let enabled = IsWindowEnabled(button) != 0;
                        button_pixels(
                            width,
                            height,
                            wp == SETTINGS as usize,
                            if enabled { level(READY) } else { 0.0 },
                            if enabled { level(HOVER) } else { 0.0 },
                            enabled && GetCapture() == button,
                        )
                    };
                    blit_pixels(item.hDC, item.rcItem, &pixels);
                }
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let dc = wp as HDC;
                let text = if GetDlgCtrlID(lp as HWND) == HINT {
                    [167, 168, 177]
                } else {
                    [255, 247, 234]
                };
                SetTextColor(dc, colorref(text));
                SetBkMode(dc, TRANSPARENT as i32);
                // Child HWNDs must use the same key instead of a system-colored background.
                SetBkColor(dc, OVERLAY_KEY);
                return overlay_key_brush(hwnd) as isize;
            }
            WM_NCDESTROY => {
                for prop in [w!("WordyGlassBrush"), w!("WordyKeyBrush")] {
                    let brush = RemovePropW(hwnd, prop);
                    if !brush.is_null() {
                        DeleteObject(brush);
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(action) = action {
            post_overlay(hwnd, action);
            0
        } else {
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

pub(super) unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    parent: usize,
) -> LRESULT {
    unsafe {
        let parent = parent as HWND;
        if msg == WM_NCDESTROY {
            RemovePropW(hwnd, w!("WordyImeComposing"));
            RemoveWindowSubclass(hwnd, Some(edit_proc), id);
        }
        if msg == WM_IME_STARTCOMPOSITION {
            // Inline IME preedit can be visible before EDIT contains any committed text.
            SetPropW(
                hwnd,
                w!("WordyImeComposing"),
                ptr::without_provenance_mut(1),
            );
            sync_hint(parent, hwnd);
        }
        if msg == WM_CHAR {
            match wp as u16 {
                VK_RETURN => {
                    post_overlay(parent, OVERLAY_SUBMIT);
                    return 0;
                }
                VK_ESCAPE => {
                    post_overlay(parent, OVERLAY_DISMISS);
                    return 0;
                }
                VK_TAB => {
                    SetFocus(GetDlgItem(parent, SETTINGS));
                    return 0;
                }
                _ => (),
            }
        }
        let result = DefSubclassProc(hwnd, msg, wp, lp);
        if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS) {
            start_motion(parent);
        }
        if msg == WM_IME_ENDCOMPOSITION {
            RemovePropW(hwnd, w!("WordyImeComposing"));
            sync_hint(parent, hwnd);
        }
        result
    }
}

pub(super) fn sync_hint(parent: HWND, entry: HWND) {
    unsafe {
        let hint = GetDlgItem(parent, HINT);
        let show = GetWindowTextLengthW(entry) == 0
            && GetWindowTextLengthW(hint) != 0
            && GetPropW(entry, w!("WordyImeComposing")).is_null();
        let visible = GetWindowLongW(hint, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        if show != visible {
            ShowWindow(hint, if show { SW_SHOWNA } else { SW_HIDE });
        }
    }
}

pub(super) unsafe extern "system" fn overlay_button_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    parent: usize,
) -> LRESULT {
    unsafe {
        let parent = parent as HWND;
        let command = if GetDlgCtrlID(hwnd) == SETTINGS {
            OVERLAY_SETTINGS
        } else {
            OVERLAY_READ
        };
        match msg {
            // Owner-draw replaces the entire button surface in one blit.
            WM_ERASEBKGND => return 1,
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(overlay_button_proc), id);
            }
            WM_MOUSEMOVE
                if GetPropW(hwnd, HOVERED).is_null()
                    && IsWindowEnabled(hwnd) != 0
                    && inside_button(hwnd, lp) =>
            {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // Starting the transition once on entry avoids polling the cursor while typing.
                if TrackMouseEvent(&mut track) != 0 {
                    SetPropW(hwnd, HOVERED, ptr::without_provenance_mut(1));
                    start_motion(parent);
                }
            }
            WM_ENABLE if wp == 0 => {
                // A disabled action cannot be pressed. Avoid scheduling frames
                // for a fade that would be invisible in its disabled state.
                for key in [HOVER, HOVERED, READY] {
                    RemovePropW(hwnd, key);
                }
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            WM_MOUSELEAVE | WM_ENABLE => {
                RemovePropW(hwnd, HOVERED);
                start_motion(parent);
            }
            WM_SETFOCUS | WM_KILLFOCUS => start_motion(parent),
            WM_CAPTURECHANGED => {
                // Capture can also be lost to another window without a button-up.
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            WM_LBUTTONDOWN if IsWindowEnabled(hwnd) != 0 => {
                // Clicking an icon leaves the native text editor and its caret focused.
                SetCapture(hwnd);
                InvalidateRect(hwnd, ptr::null(), 0);
                return 0;
            }
            WM_LBUTTONUP if GetCapture() == hwnd => {
                ReleaseCapture();
                if inside_button(hwnd, lp) && IsWindowEnabled(hwnd) != 0 {
                    post_overlay(parent, command);
                }
                return 0;
            }
            WM_SETCURSOR => {
                let icon = if IsWindowEnabled(hwnd) != 0 {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                SetCursor(LoadCursorW(ptr::null_mut(), icon));
                return 1;
            }
            WM_CHAR if wp == VK_RETURN as usize || wp == usize::from(b' ') => {
                if IsWindowEnabled(hwnd) != 0 {
                    post_overlay(parent, command);
                }
                return 0;
            }
            WM_CHAR if wp == VK_TAB as usize => {
                SetFocus(GetDlgItem(parent, ENTRY));
                return 0;
            }
            WM_CHAR if wp == VK_ESCAPE as usize => {
                post_overlay(parent, OVERLAY_DISMISS);
                return 0;
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}

fn inside_button(hwnd: HWND, lp: LPARAM) -> bool {
    // Mouse capture continues to send negative client coordinates while dragging out.
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) };
    (rect.left..rect.right).contains(&i32::from(lp as i16))
        && (rect.top..rect.bottom).contains(&i32::from((lp >> 16) as i16))
}

fn move_overlay_shadow(hwnd: HWND) {
    unsafe {
        let shadow = GetPropW(hwnd, w!("WordyShadow"));
        let mut pos = RECT::default();
        if !shadow.is_null() && IsWindowVisible(hwnd) != 0 && GetWindowRect(hwnd, &mut pos) != 0 {
            SetWindowPos(
                shadow,
                hwnd,
                pos.left,
                pos.top,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

pub(super) fn motion_enabled() -> bool {
    // Windows' Animation Effects preference also applies to owner-drawn controls.
    let mut enabled = 0_i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            ptr::from_mut(&mut enabled).cast(),
            0,
        );
    }
    enabled != 0
}

pub(super) fn start_motion(hwnd: HWND) {
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            return;
        }
        if !motion_enabled() || SetTimer(hwnd, GLASS_TIMER, 16, None) == 0 {
            KillTimer(hwnd, GLASS_TIMER);
            advance_motion(hwnd, false);
        }
    }
}

// Keep independent progress on each HWND. Reversing a transition picks up where
// it left off, and no more timer messages are needed once all axes have settled.
pub(super) fn advance_motion(hwnd: HWND, animate: bool) -> bool {
    unsafe {
        let mut moving = false;
        let mut advance = |window, key, active, steps: usize| {
            let current = GetPropW(window, key) as usize;
            let target = if active { steps } else { 0 };
            if current == target {
                return false;
            }
            let next = if !animate {
                target
            } else if current < target {
                current + 1
            } else {
                current - 1
            };
            moving |= next != target;
            if next == 0 {
                RemovePropW(window, key);
            } else {
                SetPropW(window, key, ptr::without_provenance_mut(next));
            }
            true
        };
        let focus = GetFocus();
        let active = focus == hwnd || IsChild(hwnd, focus) != 0;
        for id in [READ, SETTINGS] {
            let button = GetDlgItem(hwnd, id);
            let enabled = IsWindowEnabled(button) != 0;
            let hot = enabled && (!GetPropW(button, HOVERED).is_null() || focus == button);
            let changed = advance(button, HOVER, hot, BUTTON_STEPS);
            if (id == READ && advance(button, READY, enabled, BUTTON_STEPS)) || changed {
                InvalidateRect(button, ptr::null(), 0);
            }
        }
        if advance(hwnd, FOCUS_GLOW, active, GLOW_STEPS) {
            InvalidateRect(GetDlgItem(hwnd, PROMPT), ptr::null(), 0);
            let backdrop = GetPropW(hwnd, w!("WordyShadow")) as HWND;
            let opacity = GetPropW(hwnd, OVERLAY_OPACITY) as usize as f64 / 1000.0;
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect) != 0 {
                let _ = draw_backdrop(
                    backdrop,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    opacity,
                    capsule_glow(hwnd),
                );
            }
        }
        moving
    }
}

fn overlay_key_brush(hwnd: HWND) -> HBRUSH {
    unsafe {
        let cached = GetPropW(hwnd, w!("WordyKeyBrush"));
        if !cached.is_null() {
            return cached;
        }
        let brush = CreateSolidBrush(OVERLAY_KEY);
        if !brush.is_null() && SetPropW(hwnd, w!("WordyKeyBrush"), brush) != 0 {
            return brush;
        }
        GetStockObject(NULL_BRUSH)
    }
}

fn post_overlay(overlay: HWND, action: usize) {
    unsafe {
        let host = GetWindowLongPtrW(overlay, GWLP_USERDATA) as HWND;
        if !host.is_null() {
            PostMessageW(host, OVERLAY_MESSAGE, action, 0);
        }
    }
}

pub(super) fn enable_read(hwnd: HWND, enabled: bool) {
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
            GetDlgItem(hwnd, READ),
            i32::from(enabled),
        )
    };
}

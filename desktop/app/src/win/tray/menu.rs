// SPDX-License-Identifier: GPL-3.0-or-later
//! Compact Windows menus painted with NectarLink's active theme.

use std::{
    cell::{Cell, RefCell},
    mem::size_of_val,
};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Dwm::{
            DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL, DwmSetWindowAttribute,
        },
        Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateFontIndirectW, CreateSolidBrush, DIB_RGB_COLORS,
            DeleteObject, ETO_CLIPPED, ETO_OPAQUE, ExtTextOutW, GetDC, GetStockObject, HDC, HFONT,
            MONITOR_DEFAULTTONEAREST, MonitorFromPoint, NULL_PEN, ReleaseDC, RestoreDC, RoundRect, SaveDC,
            SelectObject, SetBkColor, SetBkMode, SetDIBitsToDevice, SetTextColor, TRANSPARENT,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, MSAA_MENU_SIG, MSAAMENUINFO},
            Controls::{
                CloseThemeData, DRAWITEMSTRUCT, GetThemeColor, MEASUREITEMSTRUCT, MENU_POPUPBORDERS,
                ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, OpenThemeData, TMT_FILLCOLORHINT,
            },
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, SystemParametersInfoForDpi},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, MENUINFO, MF_GRAYED, MF_OWNERDRAW, MF_SEPARATOR,
                MF_STRING, MIM_BACKGROUND, MSGF_MENU, NONCLIENTMETRICSW, PostMessageW, SPI_GETHIGHCONTRAST,
                SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow,
                SetMenuInfo, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenuEx, WM_DRAWITEM, WM_ENTERIDLE, WM_MEASUREITEM, WM_NULL,
            },
        },
    },
    core::{PCWSTR, PWSTR, w},
};

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub surface: COLORREF,
    pub text: COLORREF,
    pub secondary: COLORREF,
    pub disabled: COLORREF,
    pub hover: COLORREF,
    pub hover_text: COLORREF,
    pub outline: COLORREF,
    pub radius: i32,
    pub dark: bool,
}

struct Paint {
    palette: Palette,
    dpi: u32,
    font: HFONT,
    icon_size: i32,
    icons: Vec<Vec<u8>>,
    items: Vec<MSAAMENUINFO>,
    framed: Cell<HWND>,
}

thread_local! {
    static PALETTE: Cell<Option<Palette>> = const { Cell::new(None) };
    static PAINT: RefCell<Option<Paint>> = const { RefCell::new(None) };
}

pub(crate) fn set_palette(palette: Palette) {
    PALETTE.set(Some(palette));
}

pub(super) fn show(
    hwnd: HWND,
    point: POINT,
    rows: &[Option<(u32, &str, bool)>],
    icon_paths: &[String],
    bottom: bool,
) -> u32 {
    if PAINT.with(|active| active.borrow().is_some()) {
        return 0;
    }
    super::menus_follow_dark_mode();
    let labels: Vec<Vec<u16>> = rows
        .iter()
        .map(|row| row.map_or("", |(_, label, _)| label).encode_utf16().chain(Some(0)).collect())
        .collect();

    // SAFETY: the window belongs to this thread. The strings, accessibility
    // metadata and GDI objects outlive tracking and are released after the menu.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        let palette = PALETTE.get().filter(|_| !high_contrast());
        let brush = palette.map_or_else(Default::default, |colors| CreateSolidBrush(colors.surface));
        let font = if let Some(palette) = palette
            && !brush.is_invalid()
            && SetWindowSubclass(hwnd, Some(paint_messages), 0, 0).as_bool()
        {
            let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let mut metrics =
                NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let font = if SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&mut metrics as *mut NONCLIENTMETRICSW).cast()),
                0,
                dpi,
            )
            .is_ok()
            {
                CreateFontIndirectW(&metrics.lfMenuFont)
            } else {
                HFONT::default()
            };
            if !font.is_invalid()
                && SetMenuInfo(
                    menu,
                    &MENUINFO {
                        cbSize: size_of::<MENUINFO>() as u32,
                        fMask: MIM_BACKGROUND,
                        hbrBack: brush,
                        ..Default::default()
                    },
                )
                .is_ok()
            {
                let items = labels
                    .iter()
                    .map(|label| MSAAMENUINFO {
                        dwMSAASignature: MSAA_MENU_SIG as u32,
                        cchWText: (label.len() - 1) as u32,
                        pszWText: PWSTR(label.as_ptr().cast_mut()),
                    })
                    .collect();
                let icon_size = (17 * dpi as i32 + 48) / 96;
                let icons = icon_paths.iter().map(|path| icon_mask(path, icon_size)).collect();
                PAINT.replace(Some(Paint {
                    palette,
                    dpi,
                    font,
                    icon_size,
                    icons,
                    items,
                    framed: Cell::default(),
                }));
            }
            font
        } else {
            HFONT::default()
        };
        let complete = rows.iter().enumerate().all(|(index, row)| {
            let (command, flags) = match row {
                Some((command, _, enabled)) => (*command, if *enabled { MF_STRING } else { MF_GRAYED }),
                None => (0, MF_SEPARATOR),
            };
            PAINT.with(|active| {
                let active = active.borrow();
                let result = if let Some(paint) = active.as_ref() {
                    let data = PCWSTR(std::ptr::from_ref(&paint.items[index]).cast());
                    AppendMenuW(menu, flags | MF_OWNERDRAW, command as usize, data)
                } else {
                    AppendMenuW(menu, flags, command as usize, PCWSTR(labels[index].as_ptr()))
                };
                result.is_ok()
            })
        });
        let mut flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        if bottom {
            flags |= TPM_BOTTOMALIGN;
        }
        let command = if complete {
            let _ = SetForegroundWindow(hwnd);
            let result = TrackPopupMenuEx(menu, flags.0, point.x, point.y, hwnd, None);
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            result.0 as u32
        } else {
            0
        };
        let _ = DestroyMenu(menu);
        let _ = RemoveWindowSubclass(hwnd, Some(paint_messages), 0);
        PAINT.replace(None);
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
        if !brush.is_invalid() {
            let _ = DeleteObject(brush.into());
        }
        command
    }
}

fn high_contrast() -> bool {
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: contrast is writable and initialized to the size Win32 requires.
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && (contrast.dwFlags & HCF_HIGHCONTRASTON).0 != 0
    }
}

fn icon_mask(path: &str, size: i32) -> Vec<u8> {
    if path.is_empty() || path.contains(['"', '<', '>', '&']) {
        return Vec::new();
    }
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{size}" height="{size}" viewBox="0 0 24 24"><path d="{path}" fill="none" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    let image = crate::bridge::native::ffi::decode_image(svg.as_bytes());
    match image.get(8..) {
        Some(pixels) if pixels.len() == (size * size * 4) as usize => {
            pixels.as_chunks::<4>().0.iter().map(|pixel| pixel[3]).collect()
        }
        _ => Vec::new(),
    }
}

fn draw_icon(dc: HDC, x: i32, y: i32, size: i32, mask: &[u8], foreground: COLORREF, background: COLORREF) {
    let foreground = foreground.0.to_le_bytes();
    let background = background.0.to_le_bytes();
    let pixels: Vec<_> = mask
        .iter()
        .map(|&alpha| {
            let alpha = u16::from(alpha);
            let channel = |index: usize| {
                ((u16::from(foreground[index]) * alpha + u16::from(background[index]) * (255 - alpha) + 127)
                    / 255) as u8
            };
            [channel(2), channel(1), channel(0), 0]
        })
        .collect();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: The bitmap info describes the size×size BGRA buffer returned by icon_mask.
    unsafe {
        let side = size as u32;
        let _ = SetDIBitsToDevice(
            dc,
            x,
            y,
            side,
            side,
            0,
            0,
            0,
            side,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
        );
    }
}

impl Paint {
    fn px(&self, logical: i32) -> i32 {
        (logical * self.dpi as i32 + 48) / 96
    }

    fn item(&self, data: usize) -> Option<(usize, &[u16], &[u16])> {
        let (index, item) =
            self.items.iter().enumerate().find(|(_, item)| std::ptr::from_ref(*item) as usize == data)?;
        // SAFETY: these strings belong to the native menu still being tracked.
        let text = unsafe { std::slice::from_raw_parts(item.pszWText.0, item.cchWText as usize) };
        // Win32 menu captions use a tab before the right-aligned shortcut.
        let mut columns = text.splitn(2, |&unit| unit == u16::from(b'\t'));
        Some((index, columns.next().unwrap_or_default(), columns.next().unwrap_or_default()))
    }
}

unsafe fn text_size(dc: HDC, label: &[u16]) -> SIZE {
    let mut size = SIZE::default();
    let _ = unsafe { windows::Win32::Graphics::Gdi::GetTextExtentPoint32W(dc, label, &mut size) };
    size
}

unsafe fn fill(dc: HDC, rect: &RECT, color: COLORREF) {
    unsafe {
        let _ = SetBkColor(dc, color);
        let _ = ExtTextOutW(dc, 0, 0, ETO_OPAQUE, Some(rect), PCWSTR::null(), 0, None);
    }
}

unsafe extern "system" fn paint_messages(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // For MSGF_MENU, lParam is the popup itself, not its owner. Owner-drawn
    // rows otherwise get the classic square frame even on Windows 11.
    if msg == WM_ENTERIDLE && wparam.0 == MSGF_MENU as usize && lparam.0 != 0 {
        let popup = HWND(lparam.0 as _);
        let palette = PAINT.with_borrow(|paint| {
            let paint = paint.as_ref()?;
            (paint.framed.replace(popup) != popup).then_some(paint.palette)
        });
        if let Some(palette) = palette {
            style_popup_frame(popup, palette);
        }
    }
    if wparam.0 == 0 && lparam.0 != 0 && matches!(msg, WM_MEASUREITEM | WM_DRAWITEM) {
        let handled = PAINT.with(|active| {
            let active = active.borrow();
            let Some(paint) = active.as_ref() else { return false };
            let with_icons = !paint.icons.is_empty();
            // SAFETY: Windows supplies the corresponding struct for each menu message.
            unsafe {
                if msg == WM_MEASUREITEM {
                    let row = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
                    let Some((_, label, shortcut)) = paint.item(row.itemData) else { return false };
                    if label.is_empty() {
                        row.itemWidth = 0;
                        row.itemHeight = paint.px(if with_icons { 9 } else { 7 }) as u32;
                    } else {
                        let dc = GetDC(Some(hwnd));
                        let old = SelectObject(dc, paint.font.into());
                        let size = text_size(dc, label);
                        let shortcut_width =
                            if shortcut.is_empty() { 0 } else { paint.px(12) + text_size(dc, shortcut).cx };
                        let _ = SelectObject(dc, old);
                        let _ = ReleaseDC(Some(hwnd), dc);
                        let (padding, minimum) = if with_icons { (74, 168) } else { (37, 112) };
                        row.itemWidth =
                            (size.cx + shortcut_width + paint.px(padding)).max(paint.px(minimum)) as u32;
                        let (vertical_padding, min_height) = if with_icons { (12, 29) } else { (6, 23) };
                        row.itemHeight =
                            (size.cy + paint.px(vertical_padding)).max(paint.px(min_height)) as u32;
                    }
                } else {
                    let row = &*(lparam.0 as *const DRAWITEMSTRUCT);
                    let Some((index, label, shortcut)) = paint.item(row.itemData) else { return false };
                    let dc = row.hDC;
                    let state = SaveDC(dc);
                    let rect = row.rcItem;
                    let mid = (rect.top + rect.bottom) / 2;
                    let p = paint.palette;
                    fill(dc, &rect, p.surface);
                    if label.is_empty() {
                        let inset = paint.px(if with_icons { 12 } else { 7 });
                        let rule = RECT {
                            left: rect.left + inset,
                            right: rect.right - inset,
                            top: mid,
                            bottom: mid + 1,
                        };
                        fill(dc, &rule, p.outline);
                    } else {
                        let disabled = row.itemState.0 & (ODS_DISABLED.0 | ODS_GRAYED.0) != 0;
                        let selected = !disabled && row.itemState.0 & ODS_SELECTED.0 != 0;
                        let mut background = p.surface;
                        if selected {
                            let brush = CreateSolidBrush(p.hover);
                            if !brush.is_invalid() {
                                let old_brush = SelectObject(dc, brush.into());
                                let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
                                let inset = paint.px(4);
                                let diameter = paint.px(2 * p.radius);
                                if RoundRect(
                                    dc,
                                    rect.left + inset,
                                    rect.top + 1,
                                    rect.right - inset,
                                    rect.bottom - 1,
                                    diameter,
                                    diameter,
                                )
                                .as_bool()
                                {
                                    background = p.hover;
                                }
                                let _ = SelectObject(dc, old_pen);
                                let _ = SelectObject(dc, old_brush);
                                let _ = DeleteObject(brush.into());
                            }
                        }
                        let _ = SetBkMode(dc, TRANSPARENT);
                        let foreground = if disabled {
                            p.disabled
                        } else if selected {
                            p.hover_text
                        } else {
                            p.text
                        };
                        let _ = SetTextColor(dc, foreground);
                        if let Some(mask) = paint.icons.get(index).filter(|mask| !mask.is_empty()) {
                            draw_icon(
                                dc,
                                rect.left + paint.px(16),
                                mid - paint.icon_size / 2,
                                paint.icon_size,
                                mask,
                                foreground,
                                background,
                            );
                        }
                        let _ = SelectObject(dc, paint.font.into());
                        let y = mid - text_size(dc, label).cy / 2;
                        let text_inset = if with_icons { 45 } else { 15 };
                        let _ = ExtTextOutW(
                            dc,
                            rect.left + paint.px(text_inset),
                            y,
                            ETO_CLIPPED,
                            Some(&rect),
                            PCWSTR(label.as_ptr()),
                            label.len() as u32,
                            None,
                        );
                        if !shortcut.is_empty() {
                            if !disabled && !selected {
                                let _ = SetTextColor(dc, p.secondary);
                            }
                            let x = rect.right - paint.px(15) - text_size(dc, shortcut).cx;
                            let _ = ExtTextOutW(
                                dc,
                                x,
                                y,
                                ETO_CLIPPED,
                                Some(&rect),
                                PCWSTR(shortcut.as_ptr()),
                                shortcut.len() as u32,
                                None,
                            );
                        }
                    }
                    let _ = RestoreDC(dc, state);
                }
            }
            true
        });
        if handled {
            return LRESULT(1);
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn style_popup_frame(popup: HWND, palette: Palette) {
    // SAFETY: Windows supplied this popup on the menu owner's thread. Older
    // compositors keep their default frame when the attribute is unsupported.
    unsafe {
        let corner = DWMWCP_ROUNDSMALL;
        if DwmSetWindowAttribute(
            popup,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corner).cast(),
            size_of_val(&corner) as u32,
        )
        .is_err()
        {
            return;
        }
        // An unqualified Menu follows Windows even when NectarLink explicitly uses light mode.
        let class = if palette.dark { w!("DarkMode::Menu") } else { w!("Explorer::Menu") };
        let theme = OpenThemeData(None, class);
        let mut border = palette.outline;
        if !theme.is_invalid() {
            border = GetThemeColor(theme, MENU_POPUPBORDERS.0, 0, TMT_FILLCOLORHINT).unwrap_or(border);
            let _ = CloseThemeData(theme);
        }
        let _ = DwmSetWindowAttribute(
            popup,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&border).cast(),
            size_of_val(&border) as u32,
        );
    }
}

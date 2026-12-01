// SPDX-License-Identifier: GPL-3.0-or-later
//! Native Windows tray popup. Light and dark colors, with native high contrast.

use std::cell::{Cell, RefCell};

use windows::{
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
        Graphics::Gdi::{
            CreateFontIndirectW, CreateSolidBrush, DeleteObject, ETO_CLIPPED, ETO_OPAQUE, ExtTextOutW, GetDC,
            GetStockObject, GetTextExtentPoint32W, HDC, HFONT, LOGFONTW, MONITOR_DEFAULTTONEAREST,
            MonitorFromPoint, NULL_PEN, ReleaseDC, RestoreDC, RoundRect, SaveDC, SelectObject, SetBkColor,
            SetBkMode, SetTextColor, TRANSPARENT,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, MSAA_MENU_SIG, MSAAMENUINFO},
            Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED},
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI, SystemParametersInfoForDpi},
            WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, DestroyMenu, MENUINFO, MF_GRAYED, MF_OWNERDRAW, MF_SEPARATOR,
                MF_STRING, MIM_BACKGROUND, NONCLIENTMETRICSW, PostMessageW, SPI_GETHIGHCONTRAST,
                SPI_GETNONCLIENTMETRICS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetForegroundWindow,
                SetMenuInfo, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
                TrackPopupMenuEx, WM_MEASUREITEM, WM_NULL,
            },
        },
    },
    core::{PCWSTR, PWSTR},
};

use crate::settings::ColorMode;

use super::{
    CMD_COMMAND_PALETTE, CMD_FIND_PHONE, CMD_OPEN, CMD_OPEN_LINK, CMD_PAUSE_NOTIFICATIONS, CMD_QUIT,
    CMD_SCAN_DOCUMENT, CMD_SHELF, CMD_TAKE_PHOTO,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuColors {
    Light,
    Dark,
}

impl MenuColors {
    fn background(self) -> COLORREF {
        COLORREF(match self {
            Self::Light => 0xfa_f9_f8,
            Self::Dark => 0x1e_1b_1a,
        })
    }

    fn selected(self) -> COLORREF {
        COLORREF(match self {
            Self::Light => 0xef_ea_e7,
            Self::Dark => 0x37_32_2f,
        })
    }

    fn text(self, disabled: bool) -> COLORREF {
        COLORREF(match (self, disabled) {
            (Self::Light, false) => 0x101010,
            (Self::Light, true) => 0x696969,
            (Self::Dark, false) => 0xf5f5f5,
            (Self::Dark, true) => 0x9c9c9c,
        })
    }

    fn separator(self) -> COLORREF {
        COLORREF(match self {
            Self::Light => 0xd0d0d0,
            Self::Dark => 0x555555,
        })
    }

    fn primary(self, selected: bool) -> COLORREF {
        COLORREF(match (self, selected) {
            (Self::Light, false) => 0xfb_eb_e3,
            (Self::Light, true) => 0xf9_e2_d6,
            (Self::Dark, false) => 0x53_39_2c,
            (Self::Dark, true) => 0x64_46_35,
        })
    }

    fn quit(self) -> COLORREF {
        COLORREF(match self {
            Self::Light => 0x33_2a_a2,
            Self::Dark => 0xa4_9b_ff,
        })
    }
}

struct MenuPaint {
    colors: MenuColors,
    dpi: u32,
    font: HFONT,
    primary_font: HFONT,
    icon_font: HFONT,
    items: Vec<MSAAMENUINFO>,
}

thread_local! {
    static COLOR_MODE: Cell<ColorMode> = const { Cell::new(ColorMode::System) };
    static MENU_PAINT: RefCell<Option<MenuPaint>> = const { RefCell::new(None) };
}

pub fn set_color_mode(mode: ColorMode) {
    COLOR_MODE.set(mode);
}

fn menu_colors(mode: ColorMode, system_dark: bool, high_contrast: bool) -> Option<MenuColors> {
    if high_contrast {
        return None;
    }
    Some(match mode {
        ColorMode::Light => MenuColors::Light,
        ColorMode::Dark => MenuColors::Dark,
        ColorMode::System if system_dark => MenuColors::Dark,
        ColorMode::System => MenuColors::Light,
    })
}

pub(super) fn show(hwnd: HWND, x: i32, y: i32, rows: &[(u32, bool, &str)]) -> u32 {
    // A native popup runs a nested message loop.
    if MENU_PAINT.with(|active| active.borrow().is_some()) {
        return 0;
    }
    let labels: Vec<Vec<u16>> =
        rows.iter().map(|(_, _, label)| label.encode_utf16().chain(Some(0)).collect()).collect();
    // SAFETY: all row strings, MSAA metadata and GDI handles remain live until the menu is destroyed.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return 0 };
        let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
        let high_contrast = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && (contrast.dwFlags & HCF_HIGHCONTRASTON).0 != 0;
        let colors = menu_colors(COLOR_MODE.get(), super::super::system_dark(), high_contrast);
        let brush = colors.map_or_else(Default::default, |colors| CreateSolidBrush(colors.background()));
        let font = if let Some(colors) = colors
            && !brush.is_invalid()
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
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let mut metrics =
                NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let _ = SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some((&mut metrics as *mut NONCLIENTMETRICSW).cast()),
                0,
                dpi,
            );
            let font = CreateFontIndirectW(&metrics.lfMenuFont);
            metrics.lfMenuFont.lfWeight = 600;
            let primary_font = CreateFontIndirectW(&metrics.lfMenuFont);
            // Segoe MDL2 Assets is available on both supported Windows generations.
            let mut icon = LOGFONTW { lfHeight: -(16 * dpi as i32 / 96), ..Default::default() };
            for (slot, unit) in icon.lfFaceName.iter_mut().zip("Segoe MDL2 Assets".encode_utf16()) {
                *slot = unit;
            }
            let icon_font = CreateFontIndirectW(&icon);
            let items = labels
                .iter()
                .map(|label| MSAAMENUINFO {
                    dwMSAASignature: MSAA_MENU_SIG as u32,
                    cchWText: (label.len() - 1) as u32,
                    pszWText: PWSTR(label.as_ptr().cast_mut()),
                })
                .collect();
            MENU_PAINT.replace(Some(MenuPaint { colors, dpi, font, primary_font, icon_font, items }));
            font
        } else {
            HFONT::default()
        };
        for (index, (id, enabled, _)) in rows.iter().enumerate() {
            let flags = if *id == 0 {
                MF_SEPARATOR
            } else if *enabled {
                MF_STRING
            } else {
                MF_GRAYED
            };
            let _ = MENU_PAINT.with(|active| {
                if let Some(paint) = active.borrow().as_ref() {
                    let data = PCWSTR((&paint.items[index] as *const MSAAMENUINFO).cast());
                    AppendMenuW(menu, flags | MF_OWNERDRAW, *id as usize, data)
                } else {
                    AppendMenuW(menu, flags, *id as usize, PCWSTR(labels[index].as_ptr()))
                }
            });
        }
        // These two messages let the native menu dismiss when focus moves away.
        let _ = SetForegroundWindow(hwnd);
        let command =
            TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0, x, y, hwnd, None);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if let Some(paint) = MENU_PAINT.replace(None) {
            for extra in [paint.primary_font, paint.icon_font] {
                if !extra.is_invalid() {
                    let _ = DeleteObject(extra.into());
                }
            }
        }
        if !font.is_invalid() {
            let _ = DeleteObject(font.into());
        }
        if !brush.is_invalid() {
            let _ = DeleteObject(brush.into());
        }
        command.0 as u32
    }
}

impl MenuPaint {
    fn scale(&self, px: i32) -> i32 {
        px * self.dpi as i32 / 96
    }

    fn label(&self, data: usize) -> Option<&[u16]> {
        let item = self.items.iter().find(|item| std::ptr::from_ref(*item) as usize == data)?;
        // SAFETY: these strings belong to the popup loop in show(), which outlives the painter.
        Some(unsafe { std::slice::from_raw_parts(item.pszWText.0, item.cchWText as usize) })
    }

    unsafe fn text_size(&self, dc: HDC, label: &[u16]) -> SIZE {
        let mut size = SIZE::default();
        let _ = unsafe { GetTextExtentPoint32W(dc, label, &mut size) };
        size
    }

    fn row_font(&self, id: u32) -> HFONT {
        if id == CMD_OPEN && !self.primary_font.is_invalid() { self.primary_font } else { self.font }
    }
}

fn row_icon(id: u32) -> Option<u16> {
    Some(match id {
        CMD_OPEN => 0xe8a7,                // Open in new window
        CMD_COMMAND_PALETTE => 0xe721,     // Search
        CMD_SHELF => 0xe81e,               // Layers
        CMD_FIND_PHONE => 0xe717,          // Phone
        CMD_TAKE_PHOTO => 0xe722,          // Camera
        CMD_SCAN_DOCUMENT => 0xe8a5,       // Document
        CMD_OPEN_LINK => 0xe71b,           // Link
        CMD_PAUSE_NOTIFICATIONS => 0xea8f, // Ringer
        CMD_QUIT => 0xe7e8,                // Power
        _ => return None,
    })
}

/// Handles only the owner-drawn items of our active tray popup.
pub(super) unsafe fn paint_item(msg: u32, lparam: LPARAM) -> LRESULT {
    if lparam.0 == 0 {
        return LRESULT(0);
    }
    MENU_PAINT.with(|active| {
        let active = active.borrow();
        let Some(menu) = active.as_ref() else { return LRESULT(0) };
        // SAFETY: Windows sends the matching structure during the popup loop.
        unsafe {
            if msg == WM_MEASUREITEM {
                let item = &mut *(lparam.0 as *mut MEASUREITEMSTRUCT);
                let Some(label) = menu.label(item.itemData) else { return LRESULT(0) };
                let dc = GetDC(None);
                let old = SelectObject(dc, menu.row_font(item.itemID).into());
                let size = menu.text_size(dc, label);
                let _ = SelectObject(dc, old);
                let _ = ReleaseDC(None, dc);
                item.itemWidth = (size.cx + menu.scale(70)).max(menu.scale(264)) as u32;
                item.itemHeight = if label.is_empty() {
                    menu.scale(13)
                } else {
                    (size.cy + menu.scale(14)).max(menu.scale(34))
                } as u32;
            } else {
                let item = &*(lparam.0 as *const DRAWITEMSTRUCT);
                let Some(label) = menu.label(item.itemData) else { return LRESULT(0) };
                let dc = item.hDC;
                let state = SaveDC(dc);
                let rect = item.rcItem;
                let highlight = item.itemState.0 & ODS_SELECTED.0 != 0;
                let disabled = item.itemState.0 & (ODS_DISABLED.0 | ODS_GRAYED.0) != 0;
                let _ = SetBkColor(dc, menu.colors.background());
                let _ = ExtTextOutW(dc, 0, 0, ETO_OPAQUE, Some(&rect), PCWSTR::null(), 0, None);
                let mid = (rect.top + rect.bottom) / 2;
                if label.is_empty() {
                    let line = RECT {
                        left: rect.left + menu.scale(12),
                        right: rect.right - menu.scale(12),
                        top: mid,
                        bottom: mid + 1,
                    };
                    let _ = SetBkColor(dc, menu.colors.separator());
                    let _ = ExtTextOutW(dc, 0, 0, ETO_OPAQUE, Some(&line), PCWSTR::null(), 0, None);
                } else {
                    let primary = item.itemID == CMD_OPEN;
                    if primary || highlight {
                        let fill =
                            if primary { menu.colors.primary(highlight) } else { menu.colors.selected() };
                        let brush = CreateSolidBrush(fill);
                        if !brush.is_invalid() {
                            let old_brush = SelectObject(dc, brush.into());
                            let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
                            let inset = menu.scale(6);
                            let corner = menu.scale(12);
                            let _ = RoundRect(
                                dc,
                                rect.left + inset,
                                rect.top + 2,
                                rect.right - inset,
                                rect.bottom - 2,
                                corner,
                                corner,
                            );
                            let _ = SelectObject(dc, old_pen);
                            let _ = SelectObject(dc, old_brush);
                            let _ = DeleteObject(brush.into());
                        }
                    }
                    let _ = SetBkMode(dc, TRANSPARENT);
                    let color =
                        if item.itemID == CMD_QUIT { menu.colors.quit() } else { menu.colors.text(disabled) };
                    let _ = SetTextColor(dc, color);
                    if let Some(icon) = row_icon(item.itemID).filter(|_| !menu.icon_font.is_invalid()) {
                        let _ = SelectObject(dc, menu.icon_font.into());
                        let y = mid - menu.text_size(dc, &[icon]).cy / 2;
                        let _ = ExtTextOutW(
                            dc,
                            rect.left + menu.scale(16),
                            y,
                            ETO_CLIPPED,
                            Some(&rect),
                            PCWSTR(&icon),
                            1,
                            None,
                        );
                    }
                    let _ = SelectObject(dc, menu.row_font(item.itemID).into());
                    let y = mid - menu.text_size(dc, label).cy / 2;
                    let _ = ExtTextOutW(
                        dc,
                        rect.left + menu.scale(44),
                        y,
                        ETO_CLIPPED,
                        Some(&rect),
                        PCWSTR(label.as_ptr()),
                        label.len() as u32,
                        None,
                    );
                }
                let _ = RestoreDC(dc, state);
            }
        }
        LRESULT(1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_modes_override_windows_but_respect_high_contrast() {
        assert_eq!(menu_colors(ColorMode::Dark, false, false), Some(MenuColors::Dark));
        assert_eq!(menu_colors(ColorMode::Light, true, false), Some(MenuColors::Light));
        assert_eq!(menu_colors(ColorMode::System, true, false), Some(MenuColors::Dark));
        assert_eq!(menu_colors(ColorMode::System, false, false), Some(MenuColors::Light));
        assert_eq!(menu_colors(ColorMode::Dark, true, true), None);
    }
}

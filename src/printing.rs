//! Печать изображения через GDI: стандартный диалог печати Windows
//! (`PrintDlgW`), затем вывод растянутого по площади листа холста через
//! `StretchDIBits` с сохранением пропорций и центрированием.

use crate::canvas::Canvas;

/// Напечатать холст. `Ok(true)` — задание отправлено на принтер,
/// `Ok(false)` — пользователь закрыл диалог печати, `Err` — ошибка.
#[cfg(windows)]
pub fn print_canvas(canvas: &Canvas) -> Result<bool, String> {
    win::print(canvas)
}

#[cfg(not(windows))]
pub fn print_canvas(_canvas: &Canvas) -> Result<bool, String> {
    Err("Печать поддерживается только в Windows.".to_owned())
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;

    use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HALFTONE,
        HORZRES, LOGPIXELSX, LOGPIXELSY, SRCCOPY, SetBrushOrgEx, SetStretchBltMode, StretchDIBits,
        VERTRES,
    };
    use windows_sys::Win32::Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, PD_RETURNDC, PRINTDLGW, PrintDlgW,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn print(canvas: &Canvas) -> Result<bool, String> {
        unsafe {
            let mut pd = PRINTDLGW {
                lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
                hwndOwner: GetActiveWindow(),
                Flags: PD_RETURNDC,
                ..Default::default()
            };
            if PrintDlgW(&mut pd) == 0 {
                let err = CommDlgExtendedError();
                if err == 0 {
                    return Ok(false); // пользователь отменил
                }
                return Err(format!(
                    "Не удалось открыть диалог печати (код ошибки 0x{err:08X})."
                ));
            }
            // Копии DEVMODE/DEVNAMES, выделенные диалогом, нужно освободить.
            let release = |h: HGLOBAL| {
                if !h.is_null() {
                    GlobalFree(h);
                }
            };
            let result = print_to_dc(pd.hDC, canvas);
            DeleteDC(pd.hDC);
            release(pd.hDevMode);
            release(pd.hDevNames);
            result.map(|()| true)
        }
    }

    unsafe fn print_to_dc(hdc: *mut c_void, canvas: &Canvas) -> Result<(), String> {
        unsafe {
            if hdc.is_null() {
                return Err("Принтер не вернул контекст устройства.".to_owned());
            }
            let doc_name = wide("Paint RS");
            let doc = DOCINFOW {
                cbSize: std::mem::size_of::<DOCINFOW>() as i32,
                lpszDocName: doc_name.as_ptr(),
                lpszOutput: std::ptr::null(),
                lpszDatatype: std::ptr::null(),
                fwType: 0,
            };
            if StartDocW(hdc, &doc) <= 0 {
                return Err("Не удалось начать задание печати.".to_owned());
            }
            let page_result = (|| -> Result<(), String> {
                if StartPage(hdc) <= 0 {
                    return Err("Не удалось начать страницу печати.".to_owned());
                }
                let page_w = GetDeviceCaps(hdc, HORZRES as i32);
                let page_h = GetDeviceCaps(hdc, VERTRES as i32);
                let dpi_x = GetDeviceCaps(hdc, LOGPIXELSX as i32).max(1);
                let dpi_y = GetDeviceCaps(hdc, LOGPIXELSY as i32).max(1);
                if page_w <= 0 || page_h <= 0 {
                    return Err("Принтер сообщил нулевой размер страницы.".to_owned());
                }
                // Поля 6 мм с каждой стороны (не меньше 12 точек).
                let margin_x = ((dpi_x as f32) * 0.24).round().max(12.0) as i32;
                let margin_y = ((dpi_y as f32) * 0.24).round().max(12.0) as i32;
                let avail_w = (page_w - margin_x * 2).max(1);
                let avail_h = (page_h - margin_y * 2).max(1);
                let cw = canvas.width as f32;
                let ch = canvas.height as f32;
                let scale = (avail_w as f32 / cw).min(avail_h as f32 / ch);
                let dw = ((cw * scale).round() as i32).clamp(1, avail_w);
                let dh = ((ch * scale).round() as i32).clamp(1, avail_h);
                let dx = margin_x + (avail_w - dw) / 2;
                let dy = margin_y + (avail_h - dh) / 2;

                // StretchDIBits ждёт BGRA для 32 бит BI_RGB.
                let mut bgra = Vec::with_capacity(canvas.pixels.len());
                for p in canvas.pixels.chunks_exact(4) {
                    bgra.push(p[2]);
                    bgra.push(p[1]);
                    bgra.push(p[0]);
                    bgra.push(255);
                }
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: canvas.width as i32,
                        biHeight: -(canvas.height as i32), // сверху вниз
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        biSizeImage: 0,
                        biXPelsPerMeter: 0,
                        biYPelsPerMeter: 0,
                        biClrUsed: 0,
                        biClrImportant: 0,
                    },
                    bmiColors: [Default::default()],
                };
                SetStretchBltMode(hdc, HALFTONE);
                SetBrushOrgEx(hdc, 0, 0, std::ptr::null_mut());
                let lines = StretchDIBits(
                    hdc,
                    dx,
                    dy,
                    dw,
                    dh,
                    0,
                    0,
                    canvas.width as i32,
                    canvas.height as i32,
                    bgra.as_ptr() as *const c_void,
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                if lines <= 0 || lines == -1 {
                    return Err("Принтер не принял изображение.".to_owned());
                }
                Ok(())
            })();
            // Страницу и задание завершаем в любом случае.
            if page_result.is_ok() {
                if EndPage(hdc) <= 0 {
                    let _ = EndDoc(hdc);
                    return Err("Не удалось завершить страницу печати.".to_owned());
                }
            } else {
                let _ = EndPage(hdc);
            }
            let end = EndDoc(hdc);
            page_result?;
            if end <= 0 {
                return Err("Не удалось завершить задание печати.".to_owned());
            }
            Ok(())
        }
    }
}

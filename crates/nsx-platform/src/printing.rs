//! Native system print dialog. Never use a default printer without confirmation.
use windows::{
    Win32::{
        Foundation::GlobalFree,
        Graphics::Gdi::*,
        Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
        UI::Controls::Dialogs::*,
    },
    core::w,
};

struct Dialog(PRINTDLGW);
impl Drop for Dialog {
    fn drop(&mut self) {
        // SAFETY: PrintDlgW transfers these handles to the caller. The DC
        // and both global allocations are released once, including on cancel.
        unsafe {
            if !self.0.hDC.is_invalid() {
                let _ = DeleteDC(self.0.hDC);
            }
            for handle in [self.0.hDevMode, self.0.hDevNames] {
                if !handle.is_invalid() {
                    let _ = GlobalFree(Some(handle));
                }
            }
        }
    }
}

fn range(d: &PRINTDLGW, count: u16) -> Result<std::ops::Range<usize>, String> {
    if !d.Flags.contains(PD_PAGENUMS) {
        return Ok(0..count as usize);
    }
    if d.nFromPage == 0 || d.nFromPage > d.nToPage || d.nToPage > count {
        return Err("Invalid page range.".into());
    }
    Ok((d.nFromPage - 1) as usize..d.nToPage as usize)
}

pub fn print(pages: &[String]) -> Result<bool, String> {
    with_printer(0, pages.len(), |dc, selection| {
        // SAFETY: with_printer lends the initialized DC until this callback returns.
        unsafe { spool(dc, &pages[selection], windows::core::PCWSTR::null()) }
    })
}

pub fn print_styled(
    pages: usize,
    size: (u32, u32),
    render: &dyn Fn(usize) -> Vec<u8>,
) -> Result<bool, String> {
    print_rasters(0, pages, &|index| Some((size, render(index))))
}

type Raster = ((u32, u32), Vec<u8>);
pub(crate) fn print_rasters(
    owner: isize,
    pages: usize,
    render: &dyn Fn(usize) -> Option<Raster>,
) -> Result<bool, String> {
    with_printer(owner, pages, |dc, selection| {
        // SAFETY: the DC is exclusively owned by this print dialog.
        unsafe { spool_styled(dc, selection, render, windows::core::PCWSTR::null()) }
    })
}

fn with_printer(
    owner: isize,
    pages: usize,
    run: impl FnOnce(HDC, std::ops::Range<usize>) -> Result<bool, String>,
) -> Result<bool, String> {
    let count = u16::try_from(pages).map_err(|_| "Too many pages.")?;
    if count == 0 {
        return Err("No pages to print.".into());
    }
    let mut d = Dialog(PRINTDLGW {
        lStructSize: size_of::<PRINTDLGW>() as u32,
        // The reader defers closing until this dialog and its job complete.
        // Zero preserves the unowned dialog used for editor print previews.
        hwndOwner: windows::Win32::Foundation::HWND(owner as *mut _),
        Flags: PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE | PD_HIDEPRINTTOFILE,
        nMinPage: 1,
        nMaxPage: count,
        nFromPage: 1,
        nToPage: count,
        nCopies: 1,
        ..Default::default()
    });
    // SAFETY: the initialized dialog and all GDI resources stay on this
    // worker thread. Document name is static. Each UTF-16 row lives through
    // TextOutW. Restore the original object before deleting the selected font.
    unsafe {
        if !PrintDlgW(&mut d.0).as_bool() {
            return match CommDlgExtendedError().0 {
                0 => Ok(false),
                code => Err(format!(
                    "The Windows print dialog failed ({code}). Check installed printers."
                )),
            };
        }
        let selection = range(&d.0, count)?;
        let dc = d.0.hDC;
        if dc.is_invalid() {
            return Err("No printer selected.".into());
        }
        run(dc, selection)
    }
}

// SAFETY: dc must be a live printer context owned by this thread. Keep
// output valid during the job. Each bitmap is checked before handing GDI
// its raw pointer and kept alive through the synchronous StretchDIBits call.
unsafe fn spool_styled(
    dc: HDC,
    mut selection: std::ops::Range<usize>,
    render: &dyn Fn(usize) -> Option<Raster>,
    output: windows::core::PCWSTR,
) -> Result<bool, String> {
    unsafe {
        let (width, height) = (
            GetDeviceCaps(Some(dc), HORZRES),
            GetDeviceCaps(Some(dc), VERTRES),
        );
        let (dpi_x, dpi_y) = (
            GetDeviceCaps(Some(dc), LOGPIXELSX),
            GetDeviceCaps(Some(dc), LOGPIXELSY),
        );
        if width <= 0 || height <= 0 || dpi_x <= 0 || dpi_y <= 0 {
            return Err("Invalid printer resolution.".into());
        }
        let doc = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: w!("NoteStackX"),
            lpszOutput: output,
            ..Default::default()
        };
        if StartDocW(dc, &doc) <= 0 {
            return Err("Could not start the print job.".into());
        }
        let done = selection.all(|index| {
            let Some(((w, h), mut page)) = render(index) else {
                return false;
            };
            let Some(bytes) = w
                .checked_mul(h)
                .and_then(|n| n.checked_mul(4))
                .filter(|&n| n > 0 && n <= 64 * 1024 * 1024)
            else {
                return false;
            };
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    biSizeImage: bytes,
                    ..Default::default()
                },
                ..Default::default()
            };

            let scale = (width as f64 / dpi_x as f64 / w as f64)
                .min(height as f64 / dpi_y as f64 / h as f64);
            let dw = (scale * w as f64 * dpi_x as f64).round() as i32;
            let dh = (scale * h as f64 * dpi_y as f64).round() as i32;

            if page.len() != bytes as usize || StartPage(dc) <= 0 {
                return false;
            }
            for pixel in page.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            let rows = StretchDIBits(
                dc,
                (width - dw) / 2,
                (height - dh) / 2,
                dw,
                dh,
                0,
                0,
                w as i32,
                h as i32,
                Some(page.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            rows != 0 && rows != GDI_ERROR && EndPage(dc) > 0
        });
        if done && EndDoc(dc) > 0 {
            Ok(true)
        } else {
            AbortDoc(dc);
            Err("The printer could not print the formatted pages.".into())
        }
    }
}

// SAFETY: dc must be a live printer context owned by the calling thread.
// Output is null for interactive printing and a live UTF-16 path in tests.
unsafe fn spool(dc: HDC, pages: &[String], output: windows::core::PCWSTR) -> Result<bool, String> {
    unsafe {
        let width = GetDeviceCaps(Some(dc), HORZRES);
        let height = GetDeviceCaps(Some(dc), VERTRES);
        let (x, y) = (width / 18, height / 18);
        let step = (height - 2 * y) / 60;
        let cell = ((width - 2 * x) / 80).min(step / 2);
        if cell < 1 {
            return Err("The printable area is too small.".into());
        }
        let font = CreateFontW(
            -(cell * 17 / 10),
            cell,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            DEFAULT_QUALITY,
            (FIXED_PITCH.0 | FF_MODERN.0).into(),
            w!("Consolas"),
        );
        if font.is_invalid() {
            return Err("Cannot create the printer font.".into());
        }
        let old = SelectObject(dc, font.into());
        if old.is_invalid() {
            let _ = DeleteObject(font.into());
            return Err("Cannot select the printer font.".into());
        }
        let doc = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: w!("NoteStackX"),
            lpszOutput: output,
            ..Default::default()
        };
        let started = StartDocW(dc, &doc) > 0;
        let ok = started
            && pages.iter().all(|page| {
                StartPage(dc) > 0
                    && page.split('\n').enumerate().all(|(row, s)| {
                        s.is_empty()
                            || TextOutW(
                                dc,
                                x,
                                y + step * row as i32,
                                &s.encode_utf16().collect::<Vec<_>>(),
                            )
                            .as_bool()
                    })
                    && EndPage(dc) > 0
            })
            && EndDoc(dc) > 0;
        if started && !ok {
            AbortDoc(dc);
        }
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        if ok {
            Ok(true)
        } else {
            Err("Printing was canceled or the printer could not complete the job.".into())
        }
    }
}

#[test]
fn ranges_are_one_based_and_inclusive() {
    let mut dialog = PRINTDLGW {
        Flags: PD_PAGENUMS,
        nFromPage: 2,
        nToPage: 4,
        ..Default::default()
    };
    assert_eq!(range(&dialog, 4).unwrap(), 1..4);
    assert!(range(&dialog, 3).is_err());
    dialog.nFromPage = 0;
    assert!(range(&dialog, 4).is_err());
    dialog.Flags = PD_RETURNDC;
    assert_eq!(range(&dialog, 4).unwrap(), 0..4);
}

#[test]
#[ignore = "requires explicitly enabling the Microsoft Print to PDF integration test"]
fn print_two_pages_to_temporary_pdf() {
    if std::env::var("NSX_TEST_PDF").as_deref() != Ok("1") {
        return;
    }
    temporary_pdf(false);
    temporary_pdf(true);
}

#[cfg(test)]
fn temporary_pdf(styled: bool) {
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("generated.pdf");
    let output = windows::core::HSTRING::from(pdf.as_os_str());
    // SAFETY: explicitly target the Windows PDF device. Never select a
    // default printer. Keep the output path and printer DC live for the job.
    let mut dialog = Dialog(PRINTDLGW::default());
    unsafe {
        dialog.0.hDC = CreateDCW(w!("WINSPOOL"), w!("Microsoft Print to PDF"), None, None);
        assert!(!dialog.0.hDC.is_invalid());
        if styled {
            let calls = std::cell::RefCell::new(Vec::new());
            assert!(
                spool_styled(
                    dialog.0.hDC,
                    1..3,
                    &|page| {
                        calls.borrow_mut().push(page);
                        let size = if page == 1 { (256, 360) } else { (360, 256) };
                        Some((size, [page as u8 * 80, 30, 190, 255].repeat(256 * 360)))
                    },
                    windows::core::PCWSTR(output.as_ptr())
                )
                .unwrap()
            );
            assert_eq!(*calls.borrow(), [1, 2]);
        } else {
            assert!(
                spool(
                    dialog.0.hDC,
                    &["test line one\\nUnicode λ".into(), "second page".into()],
                    windows::core::PCWSTR(output.as_ptr())
                )
                .unwrap()
            );
        }
    }
    drop(dialog);
    let mut data = vec![];
    for _ in 0..100 {
        data = std::fs::read(&pdf).unwrap_or_default();
        if data.windows(5).any(|w| w == b"%%EOF") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(data.starts_with(b"%PDF-"));
    let document = crate::Pdf::open(&data).unwrap();
    assert_eq!(document.count(), 2);
    for page in [0, 1, 0] {
        let png =
            std::thread::scope(|s| s.spawn(|| document.render(page)).join().unwrap()).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }
    assert!(document.render(2).is_err());
    assert!(data.windows(5).any(|w| w == b"%%EOF"));
    let pdf = String::from_utf8_lossy(&data);
    assert!(pdf.contains("/Count 2") || pdf.contains("/Count\\n2"));
}

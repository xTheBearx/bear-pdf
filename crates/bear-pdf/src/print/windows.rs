//! Prints on Windows: asks for the printer, then sends each page as a picture.

use bear_pdf_core::history::Bytes;
use bear_pdf_core::render::{Image, Source};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HDC, HORZRES,
    LOGPIXELSX, SRCCOPY, StretchDIBits, VERTRES,
};
use windows_sys::Win32::Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Controls::Dialogs::{
    PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PRINTDLGW, PrintDlgW,
};

/// The finest picture sent, in dots per inch.
const MAX_DPI: f32 = 300.0;

/// The printer the person picks, or `None` if they cancel.
fn choose_printer() -> Option<HDC> {
    // SAFETY: the structure is plain data; its size is set as the call requires.
    let mut asked: PRINTDLGW = unsafe { std::mem::zeroed() };
    asked.lStructSize = size_of::<PRINTDLGW>() as u32;
    asked.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION;
    // SAFETY: `asked` lives for the whole call.
    let accepted = unsafe { PrintDlgW(&mut asked) } != 0;
    (accepted && !asked.hDC.is_null()).then_some(asked.hDC)
}

/// Draws `image` as large as fits on the printer's page, centred.
fn send(printer: HDC, image: &Image) -> bool {
    // SAFETY: `printer` is a live device context.
    let (width, height) = unsafe {
        (
            GetDeviceCaps(printer, HORZRES as i32),
            GetDeviceCaps(printer, VERTRES as i32),
        )
    };
    let scale = (width as f32 / image.width as f32).min(height as f32 / image.height as f32);
    let (w, h) = (
        (image.width as f32 * scale) as i32,
        (image.height as f32 * scale) as i32,
    );
    let bgra: Vec<u8> = image
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0], 255])
        .collect();
    // SAFETY: plain data, filled in below.
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = image.width as i32;
    // A negative height says that the rows run from the top.
    info.bmiHeader.biHeight = -(image.height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    // SAFETY: `bgra` holds width × height pixels of 32 bits, as `info` says.
    let rows = unsafe {
        StretchDIBits(
            printer,
            (width - w) / 2,
            (height - h) / 2,
            w,
            h,
            0,
            0,
            image.width as i32,
            image.height as i32,
            bgra.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    rows != 0
}

fn pages(printer: HDC, source: &Source) -> Result<(), String> {
    // SAFETY: `printer` is a live device context.
    let dots = unsafe { GetDeviceCaps(printer, LOGPIXELSX as i32) };
    let scale = (dots as f32).min(MAX_DPI) / 72.0;
    for page in 0..source.page_count() {
        let image = source.render(page, scale).map_err(|e| e.to_string())?;
        // SAFETY: a document is open on `printer`.
        let sent =
            unsafe { StartPage(printer) > 0 && send(printer, &image) && EndPage(printer) > 0 };
        if !sent {
            return Err(format!("The printer did not take page {}.", page + 1));
        }
    }
    Ok(())
}

pub fn print(bytes: Bytes) -> Result<(), String> {
    let source = Source::new(bytes).map_err(|e| e.to_string())?;
    let Some(printer) = choose_printer() else {
        return Ok(());
    };
    let name: Vec<u16> = "Bear PDF".encode_utf16().chain([0]).collect();
    // SAFETY: plain data, filled in below.
    let mut job: DOCINFOW = unsafe { std::mem::zeroed() };
    job.cbSize = size_of::<DOCINFOW>() as i32;
    job.lpszDocName = name.as_ptr();
    // SAFETY: `name` outlives the call.
    let result = if unsafe { StartDocW(printer, &job) } > 0 {
        let result = pages(printer, &source);
        // SAFETY: the document was started above.
        unsafe { EndDoc(printer) };
        result
    } else {
        Err("The print job could not be started.".to_string())
    };
    // SAFETY: the context came from `PrintDlgW` and is not used again.
    unsafe { DeleteDC(printer) };
    result
}

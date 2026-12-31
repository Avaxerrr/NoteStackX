//! Windows renders a single bounded page. No viewer process or temporary files.
use windows::{Data::Pdf::*, Storage::Streams::*};
const ERROR: &str = "Cannot read this PDF page. Check for password protection or damage.";
#[derive(Debug)]
pub struct Pdf {
    doc: PdfDocument,
    count: u32,
    _stream: InMemoryRandomAccessStream,
}
impl Pdf {
    pub fn open(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 32 * 1024 * 1024 || !bytes.starts_with(b"%PDF-") {
            return Err("Invalid or oversized PDF.".into());
        }
        Self::load(bytes)
            .ok()
            .filter(|p| p.count > 0)
            .ok_or_else(|| ERROR.into())
    }
    fn load(bytes: &[u8]) -> windows::core::Result<Self> {
        let src = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::new()?;
        writer.WriteBytes(bytes)?;
        src.WriteAsync(&writer.DetachBuffer()?)?.join()?;
        src.Seek(0)?;
        let doc = PdfDocument::LoadFromStreamAsync(&src)?.join()?;
        Ok(Self {
            count: doc.PageCount()?,
            doc,
            _stream: src,
        })
    }
    pub fn count(&self) -> u32 {
        self.count
    }
    /// The print dialog selects the range first. Decode only one selected
    /// page at a time, using its own aspect ratio even in mixed-size PDFs.
    pub fn print(&self, owner: isize) -> Result<bool, String> {
        crate::printing::print_rasters(owner, self.count as usize, &|index| {
            let bytes = self.render(index as u32).ok()?;
            let page = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .ok()?
                .into_rgba8();
            Some((page.dimensions(), page.into_raw()))
        })
    }
    pub fn render(&self, index: u32) -> Result<Vec<u8>, String> {
        if index >= self.count {
            return Err("Page out of range.".into());
        }
        self.png(index).map_err(|_| ERROR.into())
    }
    fn png(&self, index: u32) -> windows::core::Result<Vec<u8>> {
        let page = self.doc.GetPage(index)?;
        let size = page.Size()?;
        let scale = 1800.0 / size.Width.max(size.Height);
        let opts = PdfPageRenderOptions::new()?;
        opts.SetDestinationWidth(((size.Width * scale) as u32).clamp(1, 1800))?;
        opts.SetDestinationHeight(((size.Height * scale) as u32).clamp(1, 1800))?;
        let output = InMemoryRandomAccessStream::new()?;
        page.RenderWithOptionsToStreamAsync(&output, &opts)?
            .join()?;
        page.Close()?;
        output.Seek(0)?;
        let len = output.Size()? as u32;
        let buffer = output
            .ReadAsync(&Buffer::Create(len)?, len, InputStreamOptions::None)?
            .join()?;
        let mut png = vec![0; len as usize];
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut png)?;
        Ok(png)
    }
}
#[test]
fn rejects_invalid_pdf() {
    assert!(Pdf::open(b"%PDF-invalid").is_err())
}

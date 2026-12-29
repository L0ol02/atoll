//! Direct2D drawing in logical units (96 DPI).
use super::theme::wash;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::{w, Interface, Result},
    Foundation::Numerics::Matrix3x2,
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(self) -> f32 {
        self.y + self.h
    }
    pub fn center(self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn inset(self, n: f32) -> Self {
        rect(self.x + n, self.y + n, self.w - 2.0 * n, self.h - 2.0 * n)
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.right(),
            bottom: self.bottom(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
}
/// A colour that changes along a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub colors: (u32, u32),
}
fn color(argb: u32, opacity: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| (argb >> shift & 255) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: part(24) * opacity,
    }
}
fn point(p: (f32, f32)) -> D2D_POINT_2F {
    D2D_POINT_2F { x: p.0, y: p.1 }
}
/// Size, bold, alignment, line height (0 for a single line).
type Style = (u32, bool, Align, u32);

pub struct Painter {
    factory: ID2D1Factory,
    letters: IDWriteFactory,
    imaging: IWICImagingFactory,
    round: ID2D1StrokeStyle,
    target: Option<ID2D1RenderTarget>,
    window: Option<ID2D1HwndRenderTarget>,
    brush: Option<ID2D1SolidColorBrush>,
    /// The last shade used, kept because the mascot asks for the same one at every frame.
    shade: RefCell<Option<(Shade, ID2D1LinearGradientBrush)>>,
    formats: RefCell<HashMap<Style, IDWriteTextFormat>>,
    widths: RefCell<HashMap<(String, u32, bool), f32>>,
    pictures: HashMap<String, Vec<u8>>,
    bitmaps: RefCell<HashMap<(String, u32), ID2D1Bitmap>>,
    pub scale: f32,
    /// Multiplies everything drawn from now on.
    pub opacity: f32,
    shift: (f32, f32),
}
impl Painter {
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let round = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    miterLimit: 1.0,
                    dashStyle: D2D1_DASH_STYLE_SOLID,
                    dashOffset: 0.0,
                },
                None,
            )?;
            Ok(Self {
                factory,
                letters: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                imaging: CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?,
                round,
                target: None,
                window: None,
                brush: None,
                shade: RefCell::default(),
                formats: RefCell::default(),
                widths: RefCell::default(),
                pictures: HashMap::new(),
                bitmaps: RefCell::default(),
                scale: 1.0,
                opacity: 1.0,
                shift: (0.0, 0.0),
            })
        }
    }
    fn properties(kind: D2D1_RENDER_TARGET_TYPE) -> D2D1_RENDER_TARGET_PROPERTIES {
        D2D1_RENDER_TARGET_PROPERTIES {
            r#type: kind,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            // One unit is one pixel: `scale` does the rest.
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        }
    }
    /// Draws on this window, creating the surface when it is missing or was lost.
    pub fn attach(&mut self, hwnd: HWND, width: u32, height: u32) -> Result<()> {
        let size = D2D_SIZE_U {
            width: width.max(1),
            height: height.max(1),
        };
        if let Some(window) = &self.window {
            unsafe {
                let now = window.GetPixelSize();
                if (now.width, now.height) != (size.width, size.height) {
                    window.Resize(&size)?;
                }
            }
            return Ok(());
        }
        let window = unsafe {
            let place = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: size,
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let kind = Self::properties(D2D1_RENDER_TARGET_TYPE_DEFAULT);
            self.factory.CreateHwndRenderTarget(&kind, &place)?
        };
        self.adopt(window.cast()?)?;
        self.window = Some(window);
        Ok(())
    }
    fn adopt(&mut self, target: ID2D1RenderTarget) -> Result<()> {
        unsafe {
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.brush = Some(target.CreateSolidColorBrush(&color(0, 1.0), None)?);
        }
        self.bitmaps.borrow_mut().clear();
        self.shade.replace(None);
        self.target = Some(target);
        Ok(())
    }
    /// Draws on a picture in memory. Returns it, to be saved with `save`.
    pub fn attach_picture(&mut self, width: u32, height: u32) -> Result<IWICBitmap> {
        unsafe {
            let format = &GUID_WICPixelFormat32bppPBGRA;
            let bitmap = self
                .imaging
                .CreateBitmap(width, height, format, WICBitmapCacheOnLoad)?;
            let kind = Self::properties(D2D1_RENDER_TARGET_TYPE_SOFTWARE);
            let target = self.factory.CreateWicBitmapRenderTarget(&bitmap, &kind)?;
            self.window = None;
            self.adopt(target)?;
            Ok(bitmap)
        }
    }
    pub fn save(bitmap: &IWICBitmap, path: &std::path::Path) -> std::result::Result<(), String> {
        let (mut width, mut height) = (0, 0);
        let mut pixels;
        unsafe {
            bitmap
                .GetSize(&mut width, &mut height)
                .map_err(|e| e.message())?;
            pixels = vec![0u8; (width * height * 4) as usize];
            bitmap
                .CopyPixels(std::ptr::null(), width * 4, &mut pixels)
                .map_err(|e| e.message())?;
        }
        let mut out = b"BM".to_vec();
        out.extend((54 + pixels.len() as u32).to_le_bytes());
        for field in [
            0,
            54,
            40,
            width,
            (-(height as i32)) as u32,
            1 | 32 << 16,
            0,
            0,
            0,
            0,
            0,
            0,
        ] {
            out.extend(field.to_le_bytes());
        }
        out.extend(pixels);
        std::fs::write(path, out).map_err(|e| e.to_string())
    }
    fn target(&self) -> &ID2D1RenderTarget {
        self.target.as_ref().expect("attach comes first")
    }
    fn ink(&self, argb: u32) -> &ID2D1SolidColorBrush {
        let brush = self.brush.as_ref().expect("attach comes first");
        unsafe { brush.SetColor(&color(argb, self.opacity)) };
        brush
    }
    pub fn begin(&mut self) {
        self.opacity = 1.0;
        unsafe {
            self.target().BeginDraw();
            self.target().Clear(Some(&color(super::theme::BLACK, 1.0)));
        }
        self.origin(0.0, 0.0);
    }
    /// Returns whether the window is hidden from view. A lost surface comes back with `attach`.
    pub fn end(&mut self) -> bool {
        if unsafe { self.target().EndDraw(None, None) }.is_err() {
            self.window = None;
            self.target = None;
        }
        self.window
            .as_ref()
            .is_some_and(|w| unsafe { w.CheckWindowState() } == D2D1_WINDOW_STATE_OCCLUDED)
    }
    /// Moves everything drawn from now on.
    pub fn origin(&mut self, x: f32, y: f32) {
        self.shift = (x, y);
        let s = self.scale;
        let matrix = Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: x * s,
            M32: y * s,
        };
        unsafe { self.target().SetTransform(&matrix) };
    }
    /// Until `origin`, drawing is around `center`, enlarged and turned by `angle` degrees.
    pub fn place(&mut self, center: (f32, f32), size: f32, angle: f32) {
        let s = self.scale * size;
        let (sin, cos) = angle.to_radians().sin_cos();
        let matrix = Matrix3x2 {
            M11: s * cos,
            M12: s * sin,
            M21: -s * sin,
            M22: s * cos,
            M31: center.0 * self.scale,
            M32: center.1 * self.scale,
        };
        unsafe { self.target().SetTransform(&matrix) };
    }
    pub fn fill(&self, r: Rect, radius: f32, argb: u32) {
        let shape = rounded(r, radius);
        unsafe { self.target().FillRoundedRectangle(&shape, self.ink(argb)) };
    }
    /// The line stays inside the rectangle.
    pub fn outline(&self, r: Rect, radius: f32, argb: u32, width: f32) {
        let shape = rounded(r.inset(width / 2.0), radius - width / 2.0);
        unsafe {
            self.target()
                .DrawRoundedRectangle(&shape, self.ink(argb), width, None);
        }
    }
    pub fn ellipse(&self, center: (f32, f32), rx: f32, ry: f32, argb: u32) {
        let shape = D2D1_ELLIPSE {
            point: point(center),
            radiusX: rx,
            radiusY: ry,
        };
        unsafe { self.target().FillEllipse(&shape, self.ink(argb)) };
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, argb: u32) {
        self.ellipse((x, y), r, r, argb);
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, argb: u32, width: f32) {
        let shape = D2D1_ELLIPSE {
            point: point((x, y)),
            radiusX: r,
            radiusY: r,
        };
        unsafe {
            self.target()
                .DrawEllipse(&shape, self.ink(argb), width, None)
        };
    }
    /// A light that fades to nothing at its edge.
    pub fn glow(&self, center: (f32, f32), rx: f32, ry: f32, argb: u32) {
        let stops = [(0.0, 1.0), (0.35, 0.62), (0.7, 0.17), (1.0, 0.0)].map(|(at, share)| {
            let alpha = (argb >> 24) as f32 / 255.0 * share;
            D2D1_GRADIENT_STOP {
                position: at,
                color: color(wash(argb, 1.0), alpha * self.opacity),
            }
        });
        unsafe {
            let target = self.target();
            let Ok(stops) =
                target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            else {
                return;
            };
            let place = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: point(center),
                radiusX: rx,
                radiusY: ry,
                ..Default::default()
            };
            if let Ok(brush) = target.CreateRadialGradientBrush(&place, None, &stops) {
                let shape = D2D1_ELLIPSE {
                    point: point(center),
                    radiusX: rx,
                    radiusY: ry,
                };
                target.FillEllipse(&shape, &brush);
            }
        }
    }
    pub fn line(&self, points: &[(f32, f32)], argb: u32, width: f32) {
        for pair in points.windows(2) {
            let (from, to) = (point(pair[0]), point(pair[1]));
            unsafe {
                self.target()
                    .DrawLine(from, to, self.ink(argb), width, &self.round)
            };
        }
    }
    /// A smooth curve through the middle of each side of the given outline.
    pub fn curve(&self, points: &[(f32, f32)], closed: bool, argb: u32, width: f32) {
        let middle = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let n = points.len();
        if n < 3 {
            return;
        }
        let start = if closed {
            middle(points[n - 1], points[0])
        } else {
            points[0]
        };
        let count = if closed { n } else { n - 1 };
        self.trace(start, closed, self.ink(argb), width, |sink| {
            for i in 0..count {
                let (a, b) = (points[i], points[(i + 1) % n]);
                let end = if !closed && i == count - 1 {
                    b
                } else {
                    middle(a, b)
                };
                let part = D2D1_QUADRATIC_BEZIER_SEGMENT {
                    point1: point(a),
                    point2: point(end),
                };
                unsafe { sink.AddQuadraticBezier(&part) };
            }
        });
    }
    /// One bend from `a` to `c`, pulled towards `b`.
    pub fn bend(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), argb: u32, width: f32) {
        let bend = D2D1_QUADRATIC_BEZIER_SEGMENT {
            point1: point(b),
            point2: point(c),
        };
        self.trace(a, false, self.ink(argb), width, |sink| unsafe {
            sink.AddQuadraticBezier(&bend)
        });
    }
    /// Up to a quarter of an ellipse around the origin, clockwise between two angles, in a shade.
    pub fn arc(&self, radii: (f32, f32), from: f32, to: f32, shade: &Shade, width: f32) {
        let known = self.shade.borrow().as_ref().map(|k| k.0) == Some(*shade);
        if !known {
            let made = self.gradient(shade).ok().map(|brush| (*shade, brush));
            self.shade.replace(made);
        }
        let at = |a: f32| (radii.0 * a.cos(), radii.1 * a.sin());
        // One cubic curve follows a quarter of an ellipse within a few parts in ten thousand.
        let pull = 4.0 / 3.0 * ((to - from) / 4.0).tan();
        let lean = |a: f32, pull: f32| {
            let (x, y) = at(a);
            point((x - radii.0 * a.sin() * pull, y + radii.1 * a.cos() * pull))
        };
        let arc = D2D1_BEZIER_SEGMENT {
            point1: lean(from, pull),
            point2: lean(to, -pull),
            point3: point(at(to)),
        };
        if let Some((_, brush)) = &*self.shade.borrow() {
            unsafe { brush.SetOpacity(self.opacity) };
            self.trace(at(from), false, brush, width, |sink| unsafe {
                sink.AddBezier(&arc)
            });
        }
    }
    fn gradient(&self, shade: &Shade) -> Result<ID2D1LinearGradientBrush> {
        let stop = |position, argb| D2D1_GRADIENT_STOP {
            position,
            color: color(argb, 1.0),
        };
        let stops = [stop(0.0, shade.colors.0), stop(1.0, shade.colors.1)];
        let place = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: point(shade.from),
            endPoint: point(shade.to),
        };
        unsafe {
            let target = self.target();
            let stops = target.CreateGradientStopCollection(
                &stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            target.CreateLinearGradientBrush(&place, None, &stops)
        }
    }
    /// A star with four points and hollow sides, around the origin.
    pub fn star(&self, rx: f32, ry: f32, argb: u32) {
        let draw = || -> Result<()> {
            unsafe {
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(point((0.0, -ry)), D2D1_FIGURE_BEGIN_FILLED);
                for (x, y, side) in [
                    (rx, 0.0, (2.0, -2.0)),
                    (0.0, ry, (2.0, 2.0)),
                    (-rx, 0.0, (-2.0, 2.0)),
                    (0.0, -ry, (-2.0, -2.0)),
                ] {
                    sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                        point1: point(side),
                        point2: point((x, y)),
                    });
                }
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                self.target().FillGeometry(&path, self.ink(argb), None);
                Ok(())
            }
        };
        // As in `trace`.
        let _ = draw();
    }
    /// Draws the outline that `add` describes, with round ends.
    fn trace<B>(
        &self,
        start: (f32, f32),
        closed: bool,
        brush: &B,
        width: f32,
        add: impl Fn(&ID2D1GeometrySink),
    ) where
        B: Interface,
    {
        let draw = || -> Result<()> {
            unsafe {
                let brush = brush.cast::<ID2D1Brush>()?;
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(point(start), D2D1_FIGURE_BEGIN_HOLLOW);
                add(&sink);
                sink.EndFigure(if closed {
                    D2D1_FIGURE_END_CLOSED
                } else {
                    D2D1_FIGURE_END_OPEN
                });
                sink.Close()?;
                self.target()
                    .DrawGeometry(&path, &brush, width, &self.round);
                Ok(())
            }
        };
        // A curve that cannot be built is only decoration.
        let _ = draw();
    }
    pub fn clip(&self, r: Rect) {
        unsafe {
            self.target()
                .PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
    }
    pub fn unclip(&self) {
        unsafe { self.target().PopAxisAlignedClip() };
    }
    fn format(&self, style: Style) -> Result<IDWriteTextFormat> {
        if let Some(format) = self.formats.borrow().get(&style) {
            return Ok(format.clone());
        }
        let (size, bold, align, leading) = style;
        let format = unsafe {
            let format = self.letters.CreateTextFormat(
                w!("Segoe UI"),
                None,
                if bold {
                    DWRITE_FONT_WEIGHT_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size as f32,
                w!(""),
            )?;
            format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
            })?;
            let sign = self.letters.CreateEllipsisTrimmingSign(&format)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            format.SetTrimming(&trimming, &sign)?;
            if leading == 0 {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            } else {
                let leading = leading as f32;
                format.SetLineSpacing(
                    DWRITE_LINE_SPACING_METHOD_UNIFORM,
                    leading,
                    leading * 0.78,
                )?;
            }
            format
        };
        self.formats.borrow_mut().insert(style, format.clone());
        Ok(format)
    }
    fn write(&self, text: &str, r: Rect, style: Style, argb: u32) {
        if text.is_empty() || r.w <= 1.0 {
            return;
        }
        if let Ok(format) = self.format(style) {
            let text: Vec<u16> = text.encode_utf16().collect();
            unsafe {
                self.target().DrawText(
                    &text,
                    &format,
                    &r.d2d(),
                    self.ink(argb),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                )
            };
        }
    }
    /// One line, vertically centred, cut with an ellipsis.
    pub fn text(&self, text: &str, r: Rect, size: u32, bold: bool, argb: u32, align: Align) {
        self.write(text, r, (size, bold, align, 0), argb);
    }
    /// Text that wraps, with a fixed line height.
    pub fn paragraph(&self, text: &str, r: Rect, size: u32, bold: bool, argb: u32) {
        self.write(text, r, (size, bold, Align::Left, leading(size)), argb);
    }
    fn measure(&self, text: &str, style: Style, width: f32) -> DWRITE_TEXT_METRICS {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        let text: Vec<u16> = text.encode_utf16().collect();
        if let Ok(format) = self.format(style) {
            unsafe {
                if let Ok(layout) = self.letters.CreateTextLayout(&text, &format, width, 4000.0) {
                    let _ = layout.GetMetrics(&mut metrics);
                }
            }
        }
        metrics
    }
    pub fn width(&self, text: &str, size: u32, bold: bool) -> f32 {
        let key = (text.to_string(), size, bold);
        if let Some(width) = self.widths.borrow().get(&key) {
            return *width;
        }
        let style = (size, bold, Align::Left, 0);
        let width = self.measure(text, style, 4000.0).width.ceil() + 1.0;
        let mut widths = self.widths.borrow_mut();
        if widths.len() > 1000 {
            widths.clear();
        }
        widths.insert(key, width);
        width
    }
    pub fn height(&self, text: &str, size: u32, bold: bool, width: f32) -> f32 {
        let line = leading(size);
        let style = (size, bold, Align::Left, line);
        self.measure(text, style, width).lineCount as f32 * line as f32
    }
    /// Registers a PNG; it is decoded at the size it is shown.
    pub fn picture(&mut self, key: &str, png: &[u8]) {
        self.pictures.insert(key.into(), png.to_vec());
        self.bitmaps.borrow_mut().retain(|(name, _), _| name != key);
    }
    fn decode(&self, png: &[u8], side: Option<u32>) -> Result<ID2D1Bitmap> {
        unsafe {
            let stream = self.imaging.CreateStream()?;
            stream.InitializeFromMemory(png)?;
            let decoder = self.imaging.CreateDecoderFromStream(
                &stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnLoad,
            )?;
            // Converted before scaling, or transparent edges would turn dark.
            let ready = self.imaging.CreateFormatConverter()?;
            ready.Initialize(
                &decoder.GetFrame(0)?,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            let Some(side) = side else {
                return self.target().CreateBitmapFromWicBitmap(&ready, None);
            };
            let scaler = self.imaging.CreateBitmapScaler()?;
            scaler.Initialize(&ready, side, side, WICBitmapInterpolationModeFant)?;
            self.target().CreateBitmapFromWicBitmap(&scaler, None)
        }
    }
    /// Draws one square frame of a registered picture that holds many. Returns false if there is
    /// none. Only the pictures drawn between two calls of `rest` stay in memory.
    pub fn frame(&self, key: &str, columns: u32, frame: u32, r: Rect) -> bool {
        let slot = (key.to_string(), 0);
        if !self.bitmaps.borrow().contains_key(&slot) {
            let bitmap = self.pictures.get(key).map(|png| self.decode(png, None));
            let Some(Ok(bitmap)) = bitmap else {
                return false;
            };
            self.bitmaps.borrow_mut().insert(slot.clone(), bitmap);
        }
        let bitmaps = self.bitmaps.borrow();
        let bitmap = &bitmaps[&slot];
        let side = unsafe { bitmap.GetSize() }.width / columns as f32;
        let (x, y) = (
            (frame % columns) as f32 * side,
            (frame / columns) as f32 * side,
        );
        // Half a pixel inside, so that the next frame does not show at the edge.
        let from = rect(x, y, side, side).inset(0.5).d2d();
        let mode = D2D1_BITMAP_INTERPOLATION_MODE_LINEAR;
        unsafe {
            self.target()
                .DrawBitmap(bitmap, Some(&r.d2d()), self.opacity, mode, Some(&from));
        }
        true
    }
    /// Frees the pictures with many frames, except these.
    pub fn rest(&self, keep: &[&str]) {
        let mut bitmaps = self.bitmaps.borrow_mut();
        if bitmaps
            .keys()
            .any(|(key, side)| *side == 0 && !keep.contains(&key.as_str()))
        {
            bitmaps.retain(|(key, side), _| *side > 0 || keep.contains(&key.as_str()));
        }
    }
    /// Draws a registered square picture. Returns false if there is none.
    pub fn image(&self, key: &str, r: Rect) -> bool {
        let Some(png) = self.pictures.get(key) else {
            return false;
        };
        let side = (r.w * self.scale).round().max(1.0) as u32;
        let slot = (key.to_string(), side);
        if !self.bitmaps.borrow().contains_key(&slot) {
            let Ok(bitmap) = self.decode(png, Some(side)) else {
                return false;
            };
            self.bitmaps.borrow_mut().insert(slot.clone(), bitmap);
        }
        let bitmaps = self.bitmaps.borrow();
        let mode = D2D1_BITMAP_INTERPOLATION_MODE_LINEAR;
        unsafe {
            self.target()
                .DrawBitmap(&bitmaps[&slot], Some(&r.d2d()), self.opacity, mode, None);
        }
        true
    }
}
fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    let radius = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    D2D1_ROUNDED_RECT {
        rect: r.d2d(),
        radiusX: radius,
        radiusY: radius,
    }
}
/// Line height of a paragraph.
fn leading(size: u32) -> u32 {
    match size {
        0..=12 => 17,
        13..=14 => 20,
        _ => 23,
    }
}

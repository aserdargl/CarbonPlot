//! The PyQt host supplies Qt 6.10 Windows x64 pointers for its local stroke.
//! Only public QPainterPath operations are called, without reading Qt's path
//! element storage or serializing the outline.

use carbonplot_core::paint::{hairline::RasterImage, wide_stroke::raster_elements};
use numpy::PyReadwriteArray1;
use pyo3::prelude::*;
use std::ffi::c_void;
use std::mem::{self, MaybeUninit};

pub const QT_STROKE_ABI: &str = "6.10";

type CreateStroke = unsafe extern "system" fn(
    stroker: *const c_void,
    result: *mut usize,
    path: *const c_void,
) -> *mut usize;
type ElementCount = unsafe extern "system" fn(path: *const usize) -> i32;
type ElementAt =
    unsafe extern "system" fn(path: *const usize, result: *mut Element, index: i32) -> *mut Element;
type DestroyPath = unsafe extern "system" fn(path: *mut usize);

#[repr(C)]
struct Element {
    x: f64,
    y: f64,
    kind: i32,
}

struct Outline<'a> {
    storage: &'a mut usize,
    destroy: DestroyPath,
}

impl Drop for Outline<'_> {
    fn drop(&mut self) {
        // The same Qt library constructed this path in caller-owned storage.
        unsafe { (self.destroy)(self.storage) }
    }
}

fn is_aligned_pointer(address: usize) -> bool {
    address != 0 && address.is_multiple_of(mem::align_of::<usize>())
}

/// Rasterizes a stroked `QPainterPath` using host-supplied Qt 6.10 entry points.
///
/// # Safety contract
///
/// The caller must pass valid addresses of `QPainterPathStroker::createStroke`,
/// `QPainterPath::elementCount`, `QPainterPath::elementAt`, and
/// `QPainterPath::~QPainterPath` from a loaded Qt whose `major.minor` version
/// equals `QT_STROKE_ABI`, plus live `stroker` and `path` pointers kept alive
/// for the call. Any other input is undefined behaviour.
#[pyfunction]
pub fn _carbon_plot_raster_qt_stroke(
    py: Python<'_>,
    mut pixels: PyReadwriteArray1<'_, u8>,
    extent: [i32; 2],
    clip: [i32; 4],
    addresses: [usize; 4],
    stroker: usize,
    path: usize,
    scale: f64,
    offset: f64,
    argb: u32,
) -> PyResult<bool> {
    let color = argb.to_le_bytes();
    // Code addresses carry no alignment guarantee; only object pointers do.
    if addresses.contains(&0)
        || !is_aligned_pointer(stroker)
        || !is_aligned_pointer(path)
        || !scale.is_finite()
        || !offset.is_finite()
        || color[..3].iter().any(|&channel| channel > color[3])
    {
        return Ok(false);
    }
    let Some(mut image) = RasterImage::new(pixels.as_slice_mut()?, extent, clip) else {
        return Ok(false);
    };
    Ok(py.detach(|| {
        // MSVC x64 member functions that return these objects by value receive
        // caller storage after the 'this' pointer. QPainterPath is one pointer.
        // The host keeps its local stroker, source path and DLL alive during
        // this call. No Qt object is shared by two raster workers.
        let (create, count, read, destroy) = unsafe {
            (
                mem::transmute::<usize, CreateStroke>(addresses[0]),
                mem::transmute::<usize, ElementCount>(addresses[1]),
                mem::transmute::<usize, ElementAt>(addresses[2]),
                mem::transmute::<usize, DestroyPath>(addresses[3]),
            )
        };
        let mut storage = MaybeUninit::<usize>::uninit();
        let storage_ptr = storage.as_mut_ptr();
        unsafe { create(stroker as *const c_void, storage_ptr, path as *const c_void) };
        let outline = Outline {
            storage: unsafe { storage.assume_init_mut() },
            destroy,
        };
        let path = &*outline.storage as *const usize;
        let count = unsafe { count(path) };
        let elements = (0..count).map(|index| {
            let mut element = MaybeUninit::<Element>::uninit();
            // index is strictly below the count reported by this Qt path.
            unsafe {
                read(path, element.as_mut_ptr(), index);
                let element = element.assume_init();
                (element.kind as u8, [element.x, element.y])
            }
        });
        raster_elements(&mut image, elements, extent, clip, scale, offset, color).is_some()
    }))
}

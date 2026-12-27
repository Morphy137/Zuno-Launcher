//! A shape made of polygons as a path for Windows' compositor, which takes Direct2D geometry.

use std::cell::OnceCell;

use windows::{
    Graphics::{IGeometrySource2D, IGeometrySource2D_Impl},
    UI::Composition::CompositionPath,
    Win32::{
        Foundation::E_NOTIMPL,
        Graphics::Direct2D::{
            Common::{D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_FILL_MODE_WINDING},
            D2D1_COMBINE_MODE_UNION, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Factory, ID2D1Geometry,
            ID2D1PathGeometry,
        },
        System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl},
    },
    core::{Interface as _, Result, implement},
};
use windows_numerics::Vector2;

thread_local! {
    static FACTORY: OnceCell<ID2D1Factory> = const { OnceCell::new() };
}

/// How far a curve may be from the lines that stand for it, px.
const TOLERANCE: f32 = 0.1;

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);

impl IGeometrySource2D_Impl for Source_Impl {}

impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }

    fn TryGetGeometryUsingFactory(&self, _: windows::core::Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

fn factory() -> Result<ID2D1Factory> {
    FACTORY.with(|cell| match cell.get() {
        Some(factory) => Ok(factory.clone()),
        None => {
            let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }?;
            Ok(cell.get_or_init(|| factory).clone())
        }
    })
}

/// The union of `outlines`, each point placed by `at`: one contour, so a stroke along it never
/// crosses the shape.
pub fn path(outlines: &[Vec<(f32, f32)>], at: impl Fn((f32, f32)) -> (f32, f32)) -> Result<CompositionPath> {
    let factory = factory()?;
    let mut whole: Option<ID2D1PathGeometry> = None;
    for outline in outlines {
        let points: Vec<Vector2> = outline.iter().map(|&p| at(p)).map(|(x, y)| Vector2 { X: x, Y: y }).collect();
        let Some((first, rest)) = points.split_first() else { continue };
        let part = unsafe { factory.CreatePathGeometry() }?;
        unsafe {
            let sink = part.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            sink.BeginFigure(*first, D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(rest);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
        whole = Some(match whole {
            None => part,
            Some(whole) => unsafe {
                let union = factory.CreatePathGeometry()?;
                let sink = union.Open()?;
                whole.CombineWithGeometry(&part, D2D1_COMBINE_MODE_UNION, None, TOLERANCE, &sink)?;
                sink.Close()?;
                union
            },
        });
    }
    let whole = match whole {
        Some(whole) => whole,
        None => unsafe { factory.CreatePathGeometry() }?,
    };
    let source: IGeometrySource2D = Source(whole.cast()?).into();
    CompositionPath::Create(&source)
}

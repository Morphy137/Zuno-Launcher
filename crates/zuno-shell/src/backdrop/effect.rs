//! The one Direct2D effect graph Zuno hands to Windows' compositor: blur, then saturation.
//! Windows.UI.Composition takes an effect as an object that describes itself (its id, properties
//! and sources), which Win2D normally provides; this is the little of it that is needed.

use windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::{IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl},
    UI::Composition::{CompositionEffectFactory, CompositionEffectSourceParameter, Compositor},
    Win32::{
        Foundation::E_INVALIDARG,
        Graphics::Direct2D::{CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation},
        System::WinRT::Graphics::Direct2D::{
            GRAPHICS_EFFECT_PROPERTY_MAPPING, GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT, IGraphicsEffectD2D1Interop,
            IGraphicsEffectD2D1Interop_Impl,
        },
    },
    core::{GUID, HSTRING, Interface as _, PCWSTR, Result, implement},
};
use windows_collections::IIterable;

/// The effect's input: a backdrop brush.
pub const SOURCE: &str = "Source";
/// Animatable properties of the brush.
pub const BLUR: &str = "Blur.Amount";
pub const SATURATION: &str = "Color.Amount";

enum Value {
    Float(f32),
    Uint(u32),
}

/// A Direct2D effect with one source, whose first property is called `Amount`.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    name: HSTRING,
    values: Vec<Value>,
    source: IGraphicsEffectSource,
}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.clone())
    }

    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }

    fn GetNamedPropertyMapping(
        &self,
        name: &PCWSTR,
        index: *mut u32,
        mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        let known = unsafe { name.to_string() }.is_ok_and(|name| name == "Amount");
        if index.is_null() || mapping.is_null() || !known {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            *index = 0;
            *mapping = GRAPHICS_EFFECT_PROPERTY_MAPPING_DIRECT;
        }
        Ok(())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match self.values.get(index as usize).ok_or(E_INVALIDARG)? {
            Value::Float(v) => PropertyValue::CreateSingle(*v)?,
            Value::Uint(v) => PropertyValue::CreateUInt32(*v)?,
        }
        .cast()
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index == 0 { Ok(self.source.clone()) } else { Err(E_INVALIDARG.into()) }
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}

/// The compiled graph; every brush made from it takes a backdrop as [`SOURCE`].
pub fn blur_and_saturation(compositor: &Compositor) -> Result<CompositionEffectFactory> {
    let source = CompositionEffectSourceParameter::Create(&SOURCE.into())?.cast()?;
    let blur: IGraphicsEffect = Effect {
        id: CLSID_D2D1GaussianBlur,
        name: "Blur".into(),
        // Deviation, the speed optimisation, and an edge that repeats instead of fading out.
        values: vec![Value::Float(0.0), Value::Uint(0), Value::Uint(1)],
        source,
    }
    .into();
    let saturation: IGraphicsEffect = Effect {
        id: CLSID_D2D1Saturation,
        name: "Color".into(),
        values: vec![Value::Float(1.0)],
        source: blur.cast()?,
    }
    .into();
    let animatable: IIterable<HSTRING> = vec![HSTRING::from(BLUR), HSTRING::from(SATURATION)].into();
    compositor.CreateEffectFactoryWithProperties(&saturation, &animatable)
}

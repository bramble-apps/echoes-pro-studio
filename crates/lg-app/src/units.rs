//! Logic's plug-ins and patches → Bramble's stand-ins (the matched-sounds table): the
//! instruments come from lg-synth, the effects from lg-fx. A name we have no stand-in for gives
//! None, and the track plays through the SoundFont instead.

/// An instrument for a Logic plug-in name ("Vintage Electric Piano") or patch name ("Deluxe
/// Classic").
pub fn instrument(name: &str, rate: f32) -> Option<Box<dyn lg_dsp::Instrument>> {
    if std::env::var_os("LG_SOUNDFONT_ONLY").is_some() {
        return None;
    }
    // a hosted third-party plug-in: "Name (CLAP)", "Name (VST3)", "Name (LV2)", "Name (LADSPA)"
    if lg_host::parse_studio_name(name).is_some() {
        return lg_host::open_by_name(name, rate).map(|i| Box::new(i) as Box<dyn lg_dsp::Instrument>);
    }
    // a sampler made from loops (Browser ▸ Create Track with Loop): "<plug-in>\u{1f}<files>"
    if name.contains('\u{1f}') {
        return crate::soundlib::sampler_instrument(name, rate);
    }
    lg_synth::by_logic_name(name, rate).or_else(|| lg_synth::for_patch(name, rate))
}

/// An effect for a Logic plug-in name ("Compressor", "ChromaVerb").
pub fn effect(name: &str, rate: f32) -> Option<Box<dyn lg_dsp::Effect>> {
    if lg_host::parse_studio_name(name).is_some() {
        return lg_host::open_by_name(name, rate).map(|i| Box::new(i) as Box<dyn lg_dsp::Effect>);
    }
    lg_fx::by_logic_name(name, rate)
}

/// The effects Studio has, by Logic's names (the Browser's Effects list).
pub fn effect_names() -> Vec<&'static str> {
    lg_fx::list().into_iter().map(|(logic, _)| logic).collect()
}

/// Logic's saved state of a sampler-family / Alchemy slot for the engine instrument `engine`
/// when that is the plug-in's own stand-in (not a family stand-in): (its kind, the state).
pub fn logic_state(engine: &str, u: &lg_core::plugin::Plugin) -> Option<(lg_synth::logic_state::Kind, std::sync::Arc<Vec<u8>>)> {
    let kind = lg_synth::logic_state::kind_for(&u.name)?;
    let plugin = crate::soundlib::plugin_of(engine);
    // (Drum Kit Designer: whichever kit stands in for the patch, sampled or the Studio Drum Kit;
    // only the controls it has are set)
    // (Quick Sampler also on Studio's Sampler playing its matched sound: logic_state aliases
    // its controls onto the Sampler's)
    let quick_on_sampler = kind == lg_synth::logic_state::Kind::Quick && plugin == "Sampler";
    if plugin != lg_synth::logic_state::standin_of(kind) && kind != lg_synth::logic_state::Kind::DrumKit && !quick_on_sampler {
        return None;
    }
    u.state.clone().map(|s| (kind, s))
}

/// The stand-in for an instrument slot with Logic's settings: its float block, or the saved
/// state (logic_state).
pub fn instrument_loaded(engine: &str, floats: &[f32], state: Option<&(lg_synth::logic_state::Kind, std::sync::Arc<Vec<u8>>)>, rate: f32) -> Option<Box<dyn lg_dsp::Instrument>> {
    let mut ins = instrument(engine, rate)?;
    if !floats.is_empty() {
        ins.load_floats(floats);
    }
    if let Some((kind, s)) = state {
        lg_synth::logic_state::apply(ins.as_mut(), *kind, s);
    }
    Some(ins)
}

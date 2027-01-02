use crate::model::{FilterMode, FxType, SynthWaveform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Tr,
    En,
}

impl Lang {
    #[inline]
    pub fn pick(self, tr: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Tr => tr,
            Lang::En => en,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::Tr => "TR",
            Lang::En => "EN",
        }
    }

    pub fn waveform_label(self, wf: SynthWaveform) -> &'static str {
        match wf {
            SynthWaveform::Saw => self.pick("Testere", "Saw"),
            SynthWaveform::Square => self.pick("Kare", "Square"),
            SynthWaveform::Sine => self.pick("Sinüs", "Sine"),
            SynthWaveform::Triangle => self.pick("Üçgen", "Triangle"),
        }
    }

    pub fn fx_label(self, fx: FxType) -> &'static str {
        match fx {
            FxType::None => self.pick("(Boş)", "(Empty)"),
            FxType::Eq3Band => self.pick("3-Bant EQ", "3-Band EQ"),
            FxType::BiquadFilter => self.pick("Biquad Filtre", "Biquad Filter"),
            FxType::StereoDelay => self.pick("Stereo Gecikme", "Stereo Delay"),
            FxType::Reverb => self.pick("Yankı (Reverb)", "Reverb"),
            FxType::Compressor => self.pick("Kompresör / Limiter", "Compressor / Limiter"),
            FxType::Saturation => self.pick("Doygunluk (Tape)", "Tape Saturation"),
            FxType::Bitcrusher => self.pick("Lo-Fi / Bitcrusher", "Lo-Fi / Bitcrusher"),
            FxType::Chorus => self.pick("Koro (Chorus)", "Chorus"),
            FxType::Widener => self.pick("Stereo Genişletici", "Stereo Widener"),
            FxType::NoiseGate => self.pick("Gürültü Kapısı (Gate)", "Noise Gate"),
            FxType::TransientShaper => self.pick("Transient Şekillendirici", "Transient Shaper"),
            FxType::GrossBeat => self.pick("Half-Time / Gate (Beat FX)", "Half-Time / Gate (Beat FX)"),
            FxType::Phaser => "Phaser",
            FxType::Flanger => "Flanger",
            FxType::AutoPan => self.pick("Auto-Pan / Tremolo", "Auto-Pan / Tremolo"),
            FxType::RingMod => self.pick("Ring Modülatör", "Ring Modulator"),
            FxType::SoftClipper => self.pick("Soft Clipper", "Soft Clipper"),
            FxType::HardDistortion => self.pick("Hard Distortion / Fuzz", "Hard Distortion / Fuzz"),
            FxType::SubHarmonic => self.pick("Sub-Harmonik Üretici", "Sub-Harmonic Generator"),
            FxType::Exciter => self.pick("Harmonik Exciter", "Harmonic Exciter"),
            FxType::AutoFilter => self.pick("Auto-Filter / Wah", "Auto-Filter / Wah"),
            FxType::FormantFilter => self.pick("Formant Filtre (Sesli)", "Formant Filter (Vowel)"),
            FxType::StereoPan => self.pick("Stereo Pan & Mono Bas", "Stereo Pan & Mono Bass"),
            FxType::HaasDelay => self.pick("Haas Stereo Genişletme", "Haas Stereo Delay"),
            FxType::FreqShifter => self.pick("Frekans Kaydırıcı", "Frequency Shifter"),
            FxType::LoFiVinyl => self.pick("Vinyl / Plak (Lo-Fi)", "Lo-Fi Vinyl"),
            FxType::DeEsser => "De-Esser",
            FxType::CombFilter => self.pick("Comb Filtre (Rezonant)", "Comb Filter"),
            FxType::Waveshaper => self.pick("Waveshaper (Foldback)", "Waveshaper"),
            FxType::TiltEq => self.pick("Tilt EQ (Analog Eğim)", "Tilt EQ"),
            FxType::MultibandComp => self.pick("Multiband Comp (Maximus)", "Multiband Comp (Maximus)"),
            FxType::PitchShifter => self.pick("Pitch Shifter (Pitcher)", "Pitch Shifter (Pitcher)"),
            FxType::AmpSim => self.pick("Gitar Amfisi (Hardcore)", "Amp Sim (Hardcore)"),
            FxType::Vocoder => self.pick("Vocoder (Vocodex)", "Vocoder (Vocodex)"),
        }
    }

    pub fn filter_mode_label(self, mode: FilterMode) -> &'static str {
        match mode {
            FilterMode::LowPass => self.pick("Alçak Geçiş", "Low-Pass"),
            FilterMode::HighPass => self.pick("Yüksek Geçiş", "High-Pass"),
        }
    }

    pub fn fmt_bars(self, bars: u32) -> String {
        match self {
            Lang::Tr => format!("{bars} ölçü"),
            Lang::En => format!("{bars} bars"),
        }
    }

    pub fn fmt_loop_bars(self, start_bar: u32, end_bar: u32) -> String {
        match self {
            Lang::Tr => format!("Ölçü {start_bar}–{end_bar}"),
            Lang::En => format!("Bars {start_bar}–{end_bar}"),
        }
    }

    pub fn fmt_saved(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("Kaydedildi: {name}"),
            Lang::En => format!("Saved {name}"),
        }
    }

    pub fn fmt_loaded(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("Yüklendi: {name}"),
            Lang::En => format!("Loaded {name}"),
        }
    }

    pub fn fmt_exported(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("Dışa aktarıldı: {name} (44.1 kHz stereo)"),
            Lang::En => format!("Exported {name} (44.1 kHz stereo)"),
        }
    }

    pub fn fmt_added_sampler(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("Sampler eklendi: {name}"),
            Lang::En => format!("Added sampler: {name}"),
        }
    }

    pub fn fmt_loading_samples(self, count: usize) -> String {
        match self {
            Lang::Tr => format!("{count} örnek yükleniyor…"),
            Lang::En => format!("Loading {count} sample(s)…"),
        }
    }

    pub fn fmt_exporting_wav(self, pct: f32) -> String {
        match self {
            Lang::Tr => format!("WAV dışa aktarılıyor: %{pct:.0}"),
            Lang::En => format!("Exporting WAV: {pct:.0}%"),
        }
    }

    pub fn fmt_render_progress(self, pct: f32) -> String {
        match self {
            Lang::Tr => format!("Render ediliyor… %{:.0}", pct * 100.0),
            Lang::En => format!("Rendering… {:.0}%", pct * 100.0),
        }
    }

    pub fn fmt_inspector_title(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("KANAL AYARLARI — {name}"),
            Lang::En => format!("INSPECTOR — {name}"),
        }
    }

    pub fn fmt_fx_rack_title(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("EFEKT RAFI — {name}"),
            Lang::En => format!("FX RACK — {name}"),
        }
    }

    pub fn fmt_mixer_summary(self, name: &str) -> String {
        match self {
            Lang::Tr => format!("Seçili: {name}  •  Master + 16 Insert Kanal  •  4 Efekt Slotu"),
            Lang::En => format!("Selected: {name}  •  Master + 16 Insert Tracks  •  4 FX Slots"),
        }
    }

    pub fn fmt_vol_tooltip(self, vol_pct: f32) -> String {
        match self {
            Lang::Tr => format!("Ses: %{vol_pct:.0} (çift tık: sıfırla)"),
            Lang::En => format!("Volume: {vol_pct:.0}% (double-click: reset)"),
        }
    }

    pub fn fmt_pan_tooltip(self, pan: f32) -> String {
        match self {
            Lang::Tr => format!("Pan: {pan:+.2} (çift tık: ortala)"),
            Lang::En => format!("Pan: {pan:+.2} (double-click: center)"),
        }
    }

    pub fn fmt_error_save(self, err: &str) -> String {
        match self {
            Lang::Tr => format!("Kaydetme hatası: {err}"),
            Lang::En => format!("Save error: {err}"),
        }
    }

    pub fn fmt_error_load(self, err: &str) -> String {
        match self {
            Lang::Tr => format!("Açma hatası: {err}"),
            Lang::En => format!("Load error: {err}"),
        }
    }

    pub fn fmt_error_export(self, err: &str) -> String {
        match self {
            Lang::Tr => format!("Dışa aktarma hatası: {err}"),
            Lang::En => format!("Export error: {err}"),
        }
    }

    pub fn fmt_error_wav(self, err: &str) -> String {
        match self {
            Lang::Tr => format!("WAV yükleme hatası: {err}"),
            Lang::En => format!("WAV load error: {err}"),
        }
    }

    pub fn demo_title(self, demo: crate::model::demos::DemoId) -> &'static str {
        use crate::model::demos::DemoId;
        match demo {
            DemoId::HouseGroove => "House Groove",
            DemoId::LoFiChill => "Lo-Fi Chill",
            DemoId::DarkTrap808 => "Dark Trap / 808",
            DemoId::SynthwaveRetro => "Synthwave / Retro",
            DemoId::LiquidDnB => "Liquid Drum & Bass",
        }
    }

    pub fn demo_genre(self, demo: crate::model::demos::DemoId) -> &'static str {
        use crate::model::demos::DemoId;
        match demo {
            DemoId::HouseGroove => self.pick("House", "House"),
            DemoId::LoFiChill => self.pick("Lo-Fi", "Lo-Fi"),
            DemoId::DarkTrap808 => self.pick("Trap", "Trap"),
            DemoId::SynthwaveRetro => self.pick("Synthwave", "Synthwave"),
            DemoId::LiquidDnB => self.pick("DnB", "DnB"),
        }
    }

    pub fn demo_desc(self, demo: crate::model::demos::DemoId) -> &'static str {
        use crate::model::demos::DemoId;
        match demo {
            DemoId::HouseGroove => self.pick(
                "4'lük kick, offbeat hat, sidechain bas ve Delay/Reverb send'leri.",
                "4-on-the-floor kick, offbeat hats, sidechained bass & Delay/Reverb sends.",
            ),
            DemoId::LoFiChill => self.pick(
                "Swing'li davullar, min7 akorlar, Tape Saturation ve Bitcrusher.",
                "Swung drums, warm min7 chords, Tape Saturation & Bitcrusher.",
            ),
            DemoId::DarkTrap808 => self.pick(
                "Senkoplu davullar, hi-hat roll'ları ve Slide notalı 808 glide.",
                "Syncopated drums, hi-hat rolls & dark minor melody with Slide 808s.",
            ),
            DemoId::SynthwaveRetro => self.pick(
                "80'ler tom fill, Outrun bas, Juno brass, Slide solo ve tam otomasyon.",
                "80s tom fills, Outrun bass, Juno brass, Slide solo & full automation.",
            ),
            DemoId::LiquidDnB => self.pick(
                "Hızlı breakbeat, Slide sub-bas ve Stereo Delay + Reverb pad.",
                "Fast breakbeat, rolling Slide sub-bass & Delay + Reverb pad.",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_lang_is_turkish_and_switches_cleanly() {
        assert_eq!(Lang::default(), Lang::Tr);
        assert_eq!(Lang::Tr.pick("ÇAL", "PLAY"), "ÇAL");
        assert_eq!(Lang::En.pick("ÇAL", "PLAY"), "PLAY");
        assert!(Lang::Tr.fmt_bars(4).contains('ö'));
        assert!(Lang::Tr.waveform_label(SynthWaveform::Triangle).contains('Ü'));
        assert!(Lang::Tr.fx_label(FxType::None).contains('ş'));
        assert!(Lang::Tr.filter_mode_label(FilterMode::LowPass).contains('ç'));
    }
}

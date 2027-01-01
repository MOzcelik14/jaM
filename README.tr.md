<div align="center">

<img src="assets/jam-icon.svg" alt="jaM. icon" width="96" />

<h1>jaM.</h1>

<p><strong>FL Studio'dan ilham alan hızlı, hafif ve tamamen yerel (native) bir DAW — saf Rust ile yazıldı.</strong><br/>Electron yok, tarayıcı sarmalayıcısı yok, telemetri yok. Aç ve direkt müzik yap.</p>

<p>
  <a href="README.md">English</a> ·
  <a href="README.tr.md"><strong>Türkçe</strong></a>
</p>

<p>
  <a href="https://github.com/MOzcelik14/jaM/releases"><img src="https://img.shields.io/github/v/release/MOzcelik14/jaM?style=flat-square&color=FF8C2A&label=s%C3%BCr%C3%BCm" alt="Sürüm" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/lisans-GPL--3.0-2DD4BF?style=flat-square" alt="Lisans: GPL-3.0" /></a>
  <img src="https://img.shields.io/badge/Rust-ile%20yaz%C4%B1ld%C4%B1-2f3542?style=flat-square" alt="Rust ile yazıldı" />
  <img src="https://img.shields.io/badge/platformlar-Linux%20%7C%20Windows%20%7C%20macOS-2f3542?style=flat-square" alt="Platformlar" />
</p>

</div>

---

## Neden jaM.?

Modern DAW'ların çoğu ya gereksiz ağır, ya pahalı, ya da web teknolojileriyle şişirilmiş durumda. **jaM.**, alışık olduğun o hızlı akışı (**Kanal Rafı, Piano Roll, Playlist, Mikser, Otomasyon Klipleri**) düşük gecikmeli, tamamen native bir motorla masana getirir.

- **Sıfır web wrapper:** Doğrudan `eframe` / `egui` (`glow`) + `cpal` ses motoru.
- **Gerçek zamanlı güvenli ses:** Audio callback içinde heap allocation, mutex kilidi veya diske dokunan işlem yok.
- **Açtığın an çalar:** Harici sample gerekmeden hazır gelen **5 tam şarkılık demo proje** (80 ölçülük *Synthwave / Retro* dahil!).
- **Çift dil:** Tek tıkla **Türkçe** ve **English** arası geçiş.

---

## Neler Var?

- **Kanal Rafı & Synth'ler**
  - 16/32 adımlık sequencer, 4'lü gruplama, Mute/Solo, Cut/Cut By ve mikser yönlendirmesi.
  - Yerleşik **Kick**, **Snare**, **Hi-Hat** ve **PolySynth** — **3x Supersaw Unison**, detune, sub-osilatör, filtre/pitch **LFO** ve 8 hazır preset.
  - `.wav`, `.mp3`, `.flac`, `.ogg` destekli **Sampler** — pitch shift, reverse ve fareyle sürüklenebilir **Başlangıç/Bitiş trim** çubuğu.
- **Piano Roll**
  - Gam vurgulama (Scale Highlighting), Akor Damgası (Chord Stamp), **Slide/Portamento** notalar, **Arpeggiator** (`Yukarı / Aşağı / Yukarı-Aşağı`), Humanize, Strum ve **Velocity Ramp**.
  - Hızlı transpoze (`↑ / ↓` yarım ton, `Ctrl+↑ / Ctrl+↓` oktav) + saf Rust `.mid` içe/dışa aktarma.
- **Playlist (Aranjman)**
  - Sağa kaydırdığında **solda sabit kalan kanal başlıkları**, 1024 ölçüye kadar otomatik genişleyen zaman çizelgesi, **waveform & pattern önizlemeleri** ve işaretçiler (marker).
  - Çiz (`P`), Boya (`B`), Kes (`C`), Seç (`E` veya her araçta **`Ctrl+Sürükle`**), Sustur (`T`), Kaydır (`S`) — ayrıca bir klibe tıkladığında aktif fırça direkt o klip olur.
  - Gerilim eğrili **Otomasyon Klipleri**, doğrudan Playlist'e canlı mikrofon/line-in kaydı ve **Time-Stretch** (pitch korumalı WSOLA & Resample).
- **16 Kanallı Mikser & Efektler**
  - Dikey fader'lar, pan, mute/solo, sidechain compression, çift Send bus, **özel kanal ismi & neon renkler**, canlı **16-bant spektrum analizör**, **osiloskop**, **LUFS metre** ve **Safety Limiter**.
  - Kanal başına sıralaması değiştirilebilen 4 FX slotu: **5-Bant Etkileşimli EQ** (düğümleri sürükle!), **Biquad Filtre** (canlı eğri), **BPM Senkron Stereo Delay**, **Reverb** (decay önizleme), **Compressor** (canlı GR çubuğu), **Tape Saturation**, **Bitcrusher**, **Chorus** ve **Stereo Widener**.
  - Neredeyse tüm Mikser knob ve FX slider'larına **sağ tık → Otomasyon Klibi Oluştur**.
- **Dışa Aktarma, Kayıt & Taşınabilirlik**
  - Çoklu format: **WAV** (16/24-bit, saf Rust), **FLAC**, **MP3**, **OPUS** (48 kHz) ve **M4A** (isteğe bağlı `ffmpeg` ile).
  - Tek tıkla **Stems Dışa Aktarma** (her aktif Mikser izi ayrı dosya) + canlı süre ve boyut tahmini.
  - **Projeyi Paketle (Tüm Sample'ları Topla)** ve tek dosya **`.zip`** arşiv dışa aktarma.
  - **Global Geri/İleri Al (`Ctrl+Z` / `Ctrl+Y`)**, **Metronom + Count-In** (`0/1/2` ölçü) ve Linux MIDI klavye desteği (`/dev/snd/midiC*D*`).
  - Dosya yöneticisinden `.jam`, `.wav`, `.mp3`, `.flac`, `.ogg` dosyalarını direkt pencereye sürükleyip bırakabilirsin.

---

## Kısayollar

| Tuş | İşlev |
| :--- | :--- |
| `Space` | Çal / Durdur |
| `F5` / `F6` / `F7` / `F9` | Playlist / Kanal Rafı / Piano Roll / Mikser |
| `Ctrl+Z` / `Ctrl+Y` | Global Geri Al / İleri Al |
| `Ctrl+S` / `Ctrl+O` / `Ctrl+N` | `.jam` Kaydet / Aç / Yeni |
| `Ctrl+Sürükle` (Playlist) | Hangi araçta olursan ol kutuyla seç |
| `↑ / ↓` & `Ctrl+↑ / ↓` (Piano Roll) | Yarım ton / Oktav kaydır |
| `Z..M` / `Q..I` | Klavyeden piyano (`KB` açıkken) |

---

## İndir

En güncel paketleri [Releases](https://github.com/MOzcelik14/jaM/releases) sayfasından indirebilirsin:

- **Linux:** `.deb` (Debian/Ubuntu/Mint), `.rpm` (Fedora/openSUSE), `.AppImage` (her dağıtım — *Flatpak yok*)
- **Windows:** `jaM-windows-x86_64.zip`
- **macOS:** `jaM-macos.dmg` (içinde `jaM.app`)

---

## Kaynaktan Derleme

Ubuntu/Debian'da önce gerekli geliştirme paketlerini kur:

```bash
sudo apt install libasound2-dev pkg-config libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libgtk-3-dev
```

*(MP3/FLAC/Opus/M4A dışa aktarma için isteğe bağlı: `sudo apt install ffmpeg`.)*

Sonra derleyip çalıştır:

```bash
git clone https://github.com/MOzcelik14/jaM.git
cd jaM
cargo run --release
```

---

## Lisans

**[GNU General Public License v3.0 (GPL-3.0-only)](LICENSE)** ile lisanslanmıştır.

---

<div align="center">

### **prisM. Suite**'in Bir Parçası

**jaM.**, Rust ile geliştirilen açık kaynaklı ve yerel-öncelikli yaratıcı uygulama ekosistemi **[prisM. Suite](https://github.com/MOzcelik14/prism-suite)**'in bir parçasıdır:

**triM.** (video) · **steM.** (ses düzenleme) · **beaM.** (RAW fotoğraf) · **draM.** (senaryo) · **jaM.** (müzik stüdyosu)

</div>

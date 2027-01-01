pub mod browser;
pub mod channel_rack;
pub mod icons;
pub mod mixer;
pub mod piano_roll;
pub mod playlist;
pub mod theme;
pub mod transport;
pub mod welcome;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActiveTab {
    ChannelRack,
    PianoRoll,
    Playlist,
    Mixer,
}

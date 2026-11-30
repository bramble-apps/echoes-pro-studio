//! The articulation sets that come with the Studio instruments: each articulation's ID and the
//! keyswitch that plays it, so a note carrying an articulation ID (Piano Roll, Step Sequencer)
//! plays it on the instrument, and Smart Controls shows the keyswitch map.

use crate::studio::{HORN_ARTS, STRING_ARTS};
use crate::studio_bass::ARTS as BASS_ARTS;

/// One instrument's articulations: (name, articulation ID) in keyswitch order, and the MIDI
/// note of the first keyswitch (Studio Bass from C-1, Studio Strings and Horns from C0).
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub arts: Vec<(&'static str, u8)>,
    pub base: u8,
}

/// The table of a Studio instrument by its plug-in name.
pub fn table(instrument: &str) -> Option<Table> {
    match instrument {
        "Studio Bass" => Some(Table { arts: BASS_ARTS.to_vec(), base: 12 }),
        "Studio Strings" => Some(Table { arts: STRING_ARTS.iter().map(|a| (a.name, a.id)).collect(), base: 24 }),
        "Studio Horns" => Some(Table { arts: HORN_ARTS.iter().map(|a| (a.name, a.id)).collect(), base: 24 }),
        _ => None,
    }
}

/// Studio Bass's table for the chosen bass (Instrument menu index; 5 = American Upright, whose
/// articulation IDs differ from the electric basses).
pub fn bass_table(instrument: usize) -> Table {
    Table { arts: crate::studio_bass::arts_for(instrument).to_vec(), base: 12 }
}

impl Table {
    /// The keyswitch that plays an articulation ID.
    pub fn key_for(&self, id: u8) -> Option<u8> {
        self.arts.iter().position(|a| a.1 == id).map(|i| self.base + i as u8)
    }
    /// The articulation ID a keyswitch note chooses.
    pub fn id_for_key(&self, key: u8) -> Option<u8> {
        key.checked_sub(self.base).and_then(|k| self.arts.get(k as usize)).map(|a| a.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lg_dsp::Instrument;

    #[test]
    fn keyswitch_and_id_map_both_ways_for_each_instrument() {
        for name in ["Studio Bass", "Studio Strings", "Studio Horns"] {
            let t = table(name).unwrap();
            for (i, (_, id)) in t.arts.iter().enumerate() {
                let k = t.key_for(*id).unwrap();
                assert_eq!(k as usize, t.base as usize + i);
                assert_eq!(t.id_for_key(k), Some(*id));
            }
        }
        assert!(table("Alchemy").is_none());
    }

    #[test]
    fn american_upright_has_its_own_articulation_ids() {
        let el = bass_table(0);
        let up = bass_table(5);
        assert_eq!(el.arts.len(), up.arts.len());
        assert_eq!(el.id_for_key(14), Some(44));
        assert_eq!(up.id_for_key(14), Some(52));
        assert_eq!(up.id_for_key(16), Some(57));
        assert_eq!(up.id_for_key(20), Some(58));
        assert_eq!(up.id_for_key(22), Some(59));
        assert_eq!(up.id_for_key(12), el.id_for_key(12));
    }

    #[test]
    fn the_table_matches_what_the_instrument_does_with_the_key() {
        // pressing the keyswitch the table names makes the instrument play that articulation
        let t = table("Studio Strings").unwrap();
        let mut s = crate::studio::StudioSection::strings(44100.0);
        let key = t.key_for(2).unwrap(); // Staccato
        s.note_on(key, 100);
        s.note_on(60, 100);
        assert_eq!(s.last_played_articulation(), "Staccato");
    }
}

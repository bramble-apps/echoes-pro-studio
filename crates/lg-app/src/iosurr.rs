//! Settings ▸ Audio ▸ I/O Assignments: every one of the 17 speaker positions has its menu (Output,
//! Input) or extension field (Bounce Extensions); those the "Show as" format doesn't use are
//! dimmed.

use lg_dsp::surround::{Ch, Format};

static INPUT_CHANNELS: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(2);

/// How many inputs the open audio interface has (set when an input device opens; 2 until one is).
pub fn set_input_channels(n: u16) {
    INPUT_CHANNELS.store(n.max(2), std::sync::atomic::Ordering::Relaxed);
}

/// The channels the interface offers a speaker position's menu: its outputs or its inputs.
pub fn interface_channels(input: bool) -> u16 {
    if input { INPUT_CHANNELS.load(std::sync::atomic::Ordering::Relaxed) } else { crate::mixplus::device_channels() }
}

/// A speaker position's menu: "Output 1" … for each output of the interface (Input for the
/// inputs), the position's current assignment kept in the list when the interface has fewer.
pub fn menu_items(input: bool, current: &str) -> Vec<String> {
    items_for(input, interface_channels(input), current)
}

pub fn items_for(input: bool, channels: u16, current: &str) -> Vec<String> {
    let word = if input { "Input" } else { "Output" };
    let mut v: Vec<String> = (1..=channels.max(1)).map(|n| format!("{word} {n}")).collect();
    if !current.is_empty() && !v.iter().any(|x| x == current) {
        v.push(current.to_string());
    }
    v
}

/// Whether the format uses this speaker position.
pub fn active(f: Format, c: Ch) -> bool {
    f.channels().contains(&c)
}

/// The positions the format leaves unused (dimmed).
pub fn dimmed(f: Format) -> Vec<Ch> {
    Ch::ALL.iter().copied().filter(|c| !active(f, *c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speaker_menu_lists_the_interfaces_channels() {
        assert_eq!(items_for(false, 2, "Output 2"), vec!["Output 1", "Output 2"]);
        assert_eq!(items_for(true, 4, "Input 1").len(), 4);
        // (an assignment beyond the interface stays visible)
        assert_eq!(items_for(false, 2, "Output 5").last().map(String::as_str), Some("Output 5"));
    }

    #[test]
    fn unused_positions_are_the_rest_of_the_seventeen() {
        for f in Format::ALL {
            assert_eq!(dimmed(f).len() + f.channels().len(), 17, "{}", f.name());
            assert!(dimmed(f).iter().all(|c| !active(f, *c)));
        }
        // Quad uses four of the seventeen
        assert!(dimmed(Format::ALL[0]).len() >= 11);
    }
}

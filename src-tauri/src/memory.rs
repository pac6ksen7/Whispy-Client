//! Ile pamięci może dostać Minecraft na tym komputerze.

use serde::Serialize;
use sysinfo::{MemoryRefreshKind, RefreshKind, System};

const GB: f64 = 1024.0 * 1024.0 * 1024.0;
/// Poniżej tej wartości Minecraft z modami nie działa płynnie.
const MIN_GB: u32 = 2;
/// Tyle zawsze zostaje dla systemu i innych programów.
const RESERVED_GB: f64 = 2.0;
const MANY_MODS: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub min_gb: u32,
    pub max_gb: u32,
    /// Przydział automatyczny.
    automatic_gb: u32,
    /// Przydział automatyczny dla profilu, który ma ponad 80 modów.
    many_mods_gb: u32,
    /// Powyżej tej wartości gra dostaje ponad połowę pamięci komputera.
    comfortable_gb: u32,
}

/// Przydział dla jednego uruchomienia gry.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assigned {
    pub gb: u32,
    free_gb: f64,
    /// Po uruchomieniu gry dla systemu zostałyby mniej niż 2 GB.
    is_low: bool,
    /// Tyle dostałby profil z wieloma modami, gdyby było więcej wolnej pamięci.
    wanted_gb: Option<u32>,
}

impl Memory {
    pub fn detect() -> Self {
        let ram = MemoryRefreshKind::nothing().with_ram();
        let system = System::new_with_specifics(RefreshKind::nothing().with_memory(ram));
        Self::for_total(system.total_memory() as f64 / GB)
    }

    /// Ile pamięci dostanie gra. `chosen` to wartość z ustawień, a `None` przydział automatyczny.
    pub fn assign(&self, chosen: Option<u32>, mods: usize) -> Assigned {
        self.assign_from(free_gb(), chosen, mods)
    }

    fn assign_from(&self, free_gb: f64, chosen: Option<u32>, mods: usize) -> Assigned {
        let wants_more = chosen.is_none() && mods > MANY_MODS;
        let gets_more = wants_more && free_gb >= f64::from(self.many_mods_gb) + RESERVED_GB;
        let gb = match chosen {
            Some(gb) => gb,
            None if gets_more => self.many_mods_gb,
            None => self.automatic_gb,
        };
        Assigned {
            gb,
            free_gb: (free_gb * 10.0).floor() / 10.0,
            is_low: free_gb < f64::from(gb) + RESERVED_GB,
            wanted_gb: (wants_more && gb < self.many_mods_gb).then_some(self.many_mods_gb),
        }
    }

    /// ZGC pracuje obok gry i zapełnia cały przydział, więc potrzebuje zapasu wątków i pamięci.
    pub fn is_roomy(&self, assigned: &Assigned) -> bool {
        !self.is_weak() && !assigned.is_low
    }

    /// Na słabym komputerze interfejs rezygnuje z ozdób.
    pub fn is_weak(&self) -> bool {
        const FEW_THREADS: usize = 4;
        let threads = std::thread::available_parallelism();
        self.automatic_gb <= MIN_GB || threads.is_ok_and(|threads| threads.get() <= FEW_THREADS)
    }

    pub fn for_total(total_gb: f64) -> Self {
        let (automatic_gb, many_mods_gb) = match total_gb {
            t if t < 7.0 => (2, 2),
            t if t < 15.0 => (3, 4),
            t if t < 30.0 => (4, 6),
            _ => (6, 8),
        };
        Self {
            min_gb: MIN_GB,
            max_gb: ((total_gb - RESERVED_GB) as u32).max(MIN_GB),
            automatic_gb,
            many_mods_gb,
            comfortable_gb: (total_gb / 2.0) as u32,
        }
    }
}

/// Pamięć, którą programy mogą zająć bez wypychania innych na dysk.
fn free_gb() -> f64 {
    let ram = MemoryRefreshKind::nothing().with_ram();
    System::new_with_specifics(RefreshKind::nothing().with_memory(ram)).available_memory() as f64
        / GB
}

#[cfg(test)]
mod tests {
    use super::*;

    fn automatic(total_gb: f64) -> (u32, u32) {
        let memory = Memory::for_total(total_gb);
        (memory.automatic_gb, memory.many_mods_gb)
    }

    #[test]
    fn automatic_follows_the_table() {
        assert_eq!(automatic(3.8), (2, 2));
        assert_eq!(automatic(7.7), (3, 4));
        assert_eq!(automatic(15.48), (4, 6));
        assert_eq!(automatic(31.2), (6, 8));
    }

    #[test]
    fn zgc_needs_free_memory() {
        let memory = Memory::for_total(15.48);
        assert!(!memory.is_roomy(&memory.assign_from(5.9, None, 0)));
        let enough = memory.assign_from(6.0, None, 0);
        assert_eq!(memory.is_roomy(&enough), !memory.is_weak());
    }

    #[test]
    fn slider_leaves_memory_for_the_system() {
        let memory = Memory::for_total(15.48);
        assert_eq!((memory.min_gb, memory.max_gb), (2, 13));
        assert_eq!(memory.comfortable_gb, 7);
    }

    #[test]
    fn automatic_always_fits_in_the_range() {
        for tenths in 0..1300 {
            let memory = Memory::for_total(f64::from(tenths) / 10.0);
            assert!(memory.min_gb <= memory.automatic_gb);
            assert!(memory.many_mods_gb <= memory.max_gb);
        }
    }

    #[test]
    fn many_mods_get_more_only_when_memory_is_free() {
        let memory = Memory::for_total(15.48);
        let assign = |free, chosen, mods| {
            let assigned = memory.assign_from(free, chosen, mods);
            (assigned.gb, assigned.wanted_gb)
        };
        assert_eq!(assign(12.0, None, 80), (4, None));
        assert_eq!(assign(12.0, None, 81), (6, None));
        assert_eq!(assign(7.9, None, 81), (4, Some(6)));
        assert_eq!(assign(7.9, Some(5), 200), (5, None));
        let small = Memory::for_total(7.7);
        assert_eq!(small.assign_from(6.0, None, 81).gb, 4);
        assert_eq!(small.assign_from(5.9, None, 81).gb, 3);
        // Na najsłabszym komputerze nie ma większego przydziału, więc nie ma też o czym mówić.
        let weak = Memory::for_total(4.0).assign_from(3.0, None, 81);
        assert_eq!((weak.gb, weak.wanted_gb), (2, None));
    }

    #[test]
    fn game_needs_two_gigabytes_more_than_its_share() {
        let memory = Memory::for_total(15.48);
        assert!(!memory.assign_from(6.0, None, 10).is_low);
        assert!(memory.assign_from(5.99, None, 10).is_low);
        assert_eq!(memory.assign_from(5.99, None, 10).free_gb, 5.9);
        assert!(memory.assign_from(9.0, Some(8), 10).is_low);
    }

    #[test]
    fn reads_this_computer() {
        assert!(Memory::detect().max_gb >= MIN_GB);
    }
}

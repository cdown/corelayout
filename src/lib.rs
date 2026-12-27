#![doc = include_str!("../README.md")]

use std::io;

mod sys;

/// A CPU set's reservation relative to the calling process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Allocation {
    /// No process has reserved it.
    Free,
    /// Reserved for the calling process.
    CurrentProcess,
    /// Reserved for a different process.
    OtherProcess,
}

/// A snapshot of a CPU set and its home logical processor, returned by [`cpu_sets`].
///
/// The indices are relative to [`group`](Self::group). Use [`id`](Self::id) to select a CPU set
/// and the pair `(group, core_index)` to group hardware threads by physical core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuSet {
    /// System-wide ID accepted by [`set_process_default_cpu_sets`].
    pub id: u32,
    /// Processor group containing the logical processor.
    pub group: u16,
    /// Index of the logical processor within its group.
    pub logical_processor_index: u8,
    /// Index of the physical core within its group.
    pub core_index: u8,
    /// Index of the last-level cache within the group.
    pub last_level_cache_index: u8,
    /// Index of the NUMA node within the group.
    pub numa_node_index: u8,
    /// Higher values indicate faster, less power-efficient cores.
    pub efficiency_class: u8,
    /// Reservation relative to the calling process.
    pub allocation: Allocation,
    /// Whether Windows currently has this logical processor parked.
    pub is_parked: bool,
}

impl CpuSet {
    /// Whether this set was free or reserved for the calling process.
    ///
    /// Parking and thread affinity can still affect where Windows schedules a thread.
    #[must_use]
    pub fn is_available(&self) -> bool {
        self.allocation != Allocation::OtherProcess
    }
}

/// Enumerate CPU sets, including those reserved for other processes.
///
/// # Errors
/// Returns the Windows error on query failure or [`InvalidData`](io::ErrorKind::InvalidData)
/// for a malformed record.
pub fn cpu_sets() -> io::Result<Vec<CpuSet>> {
    sys::cpu_sets()
}

/// Read the CPU set IDs selected by [`set_process_default_cpu_sets`].
///
/// An empty list means the process has no default selection. Individual threads can still
/// have their own selections.
///
/// # Errors
/// Returns an error if Windows can't read the process defaults.
pub fn process_default_cpu_sets() -> io::Result<Vec<u32>> {
    sys::defaults()
}

/// Replace the calling process's default CPU sets. Pass an empty slice to clear the selection.
///
/// This affects all threads without their own selection. Windows still honours affinity masks
/// and can ignore IDs reserved for other processes. Use [`CpuSet::is_available`] to exclude them.
///
/// # Errors
/// Returns an error if the list is too long or Windows rejects the selection.
pub fn set_process_default_cpu_sets(ids: &[u32]) -> io::Result<()> {
    sys::select(ids)
}

#![expect(
    unsafe_code,
    reason = "Windows CPU set records and the current process handle"
)]

use std::io::{self, Error, ErrorKind};
use std::mem::offset_of;
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::System::SystemInformation::{
    CpuSetInformation, GetSystemCpuSetInformation, SYSTEM_CPU_SET_INFORMATION,
    SYSTEM_CPU_SET_INFORMATION_ALLOCATED as ALLOCATED,
    SYSTEM_CPU_SET_INFORMATION_ALLOCATED_TO_TARGET_PROCESS as ALLOCATED_TO_PROCESS,
    SYSTEM_CPU_SET_INFORMATION_PARKED as PARKED,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetProcessDefaultCpuSets, SetProcessDefaultCpuSets,
};

use crate::{Allocation, CpuSet};

pub(super) fn cpu_sets() -> io::Result<Vec<CpuSet>> {
    // SAFETY: This pseudo-handle is valid for the lifetime of the process.
    let process = unsafe { GetCurrentProcess() };
    // AllocationTag requires 8-byte alignment even on 32-bit Windows.
    let mut words = Vec::<u64>::new();
    let mut capacity = 0;
    loop {
        let mut length = 0;
        let buffer = (capacity != 0).then(|| words.as_mut_ptr().cast());
        // SAFETY: The aligned, initialised buffer holds at least capacity bytes.
        // Passing no buffer asks Windows for the size, which can change between calls.
        if unsafe {
            GetSystemCpuSetInformation(buffer, capacity, &raw mut length, Some(process), None)
        }
        .as_bool()
        {
            if length > capacity {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "CPU set list exceeds its buffer",
                ));
            }
            // SAFETY: All length bytes are initialised and the vector is still live.
            let bytes =
                unsafe { std::slice::from_raw_parts(words.as_ptr().cast(), length as usize) };
            return parse(bytes);
        }
        let error = Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER.0.cast_signed())
            || length <= capacity
        {
            return Err(error);
        }
        capacity = length;
        words.resize((capacity as usize).div_ceil(size_of::<u64>()), 0);
    }
}

fn parse(mut records: &[u8]) -> io::Result<Vec<CpuSet>> {
    let mut sets = Vec::new();
    while !records.is_empty() {
        let (fields, _) = records.as_chunks();
        let [size, kind, ..] = fields else {
            return Err(Error::new(
                ErrorKind::InvalidData,
                "truncated CPU set header",
            ));
        };
        let size = u32::from_le_bytes(*size) as usize;
        let kind = i32::from_le_bytes(*kind);
        let (record, remaining) = records
            .split_at_checked(size)
            .filter(|(record, _)| record.len() >= offset_of!(SYSTEM_CPU_SET_INFORMATION, Anonymous))
            .ok_or_else(|| Error::new(ErrorKind::InvalidData, "invalid CPU set record length"))?;
        records = remaining;
        if kind == CpuSetInformation.0 {
            sets.push(cpu_set(record)?);
        }
    }
    Ok(sets)
}

fn cpu_set(record: &[u8]) -> io::Result<CpuSet> {
    if record.len() < size_of::<SYSTEM_CPU_SET_INFORMATION>() {
        return Err(Error::new(ErrorKind::InvalidData, "truncated CPU set"));
    }
    // SAFETY: The complete record is present. All fields accept any bit pattern,
    // and a preceding variable-sized record might leave this one unaligned.
    let info = unsafe {
        record
            .as_ptr()
            .cast::<SYSTEM_CPU_SET_INFORMATION>()
            .read_unaligned()
    };
    // SAFETY: parse checked the record type before calling us.
    let cpu = unsafe { info.Anonymous.CpuSet };
    // SAFETY: AllFlags covers the whole union.
    let flags = u32::from(unsafe { cpu.Anonymous1.AllFlags });
    let allocation = if flags & ALLOCATED == 0 {
        Allocation::Free
    } else if flags & ALLOCATED_TO_PROCESS != 0 {
        Allocation::CurrentProcess
    } else {
        Allocation::OtherProcess
    };
    Ok(CpuSet {
        id: cpu.Id,
        group: cpu.Group,
        logical_processor_index: cpu.LogicalProcessorIndex,
        core_index: cpu.CoreIndex,
        last_level_cache_index: cpu.LastLevelCacheIndex,
        numa_node_index: cpu.NumaNodeIndex,
        efficiency_class: cpu.EfficiencyClass,
        allocation,
        is_parked: flags & PARKED != 0,
    })
}

pub(super) fn defaults() -> io::Result<Vec<u32>> {
    // SAFETY: The pseudo-handle belongs to the calling process.
    let process = unsafe { GetCurrentProcess() };
    let mut ids = Vec::new();
    loop {
        let mut count = 0;
        let buffer = (!ids.is_empty()).then_some(ids.as_mut_slice());
        // SAFETY: The slice and count remain writable and disjoint for this call.
        if unsafe { GetProcessDefaultCpuSets(process, buffer, &raw mut count) }.as_bool() {
            if count as usize > ids.len() {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "CPU set selection exceeds its buffer",
                ));
            }
            ids.truncate(count as usize);
            return Ok(ids);
        }
        let error = Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER.0.cast_signed())
            || count as usize <= ids.len()
        {
            return Err(error);
        }
        ids.resize(count as usize, 0);
    }
}

pub(super) fn select(ids: &[u32]) -> io::Result<()> {
    u32::try_from(ids.len())
        .map_err(|_| Error::new(ErrorKind::InvalidInput, "too many CPU sets"))?;
    // SAFETY: The pseudo-handle belongs to the calling process.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: The IDs stay live through the call. A null pointer clears the selection.
    if unsafe { SetProcessDefaultCpuSets(process, (!ids.is_empty()).then_some(ids)) }.as_bool() {
        Ok(())
    } else {
        Err(Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cpu_record(
        id: u32,
        group: u16,
        logical_processor_index: u8,
        efficiency_class: u8,
        flags: u32,
    ) -> Vec<u8> {
        let size = size_of::<SYSTEM_CPU_SET_INFORMATION>();
        let mut record = Vec::new();
        record.extend(u32::try_from(size).unwrap().to_le_bytes());
        record.extend(CpuSetInformation.0.to_le_bytes());
        record.extend(id.to_le_bytes());
        record.extend(group.to_le_bytes());
        record.extend([
            logical_processor_index,
            7,
            5,
            3,
            efficiency_class,
            u8::try_from(flags).unwrap(),
        ]);
        record.resize(size, 0);
        record
    }

    #[test]
    fn cpu_set_topology_and_availability() {
        let sets = parse(
            &[
                cpu_record(410, 0, 0, 0, ALLOCATED),
                cpu_record(900, 1, 63, 2, ALLOCATED | ALLOCATED_TO_PROCESS),
                cpu_record(301, 2, 40, 2, PARKED),
            ]
            .concat(),
        )
        .unwrap();
        assert_eq!(sets[0].allocation, Allocation::OtherProcess);
        assert!(!sets[0].is_available());
        assert_eq!(
            sets[1],
            CpuSet {
                id: 900,
                group: 1,
                logical_processor_index: 63,
                core_index: 7,
                last_level_cache_index: 5,
                numa_node_index: 3,
                efficiency_class: 2,
                allocation: Allocation::CurrentProcess,
                is_parked: false
            }
        );
        assert!(sets[1].is_available());
        assert!(sets[2].is_parked && sets[2].is_available());
        assert_eq!(sets[2].allocation, Allocation::Free);
    }

    #[test]
    fn skip_unknown_records_and_accept_larger_cpu_sets() {
        // Leave the following CPU set unaligned.
        let size = u32::try_from(2 * size_of::<u32>() + 1).unwrap();
        let mut records = Vec::from(size.to_le_bytes());
        records.extend(u32::MAX.to_le_bytes());
        records.push(0);
        records.extend(cpu_record(10, 0, 0, 0, 0));
        let first = records.len();
        let mut padded = cpu_record(11, 0, 1, 0, 0);
        padded.extend([0; 8]);
        let size = u32::try_from(padded.len()).unwrap();
        padded[..size_of::<u32>()].copy_from_slice(&size.to_le_bytes());
        records.extend(padded);
        let sets = parse(&records).unwrap();
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0].id, 10);
        assert_eq!(sets[1].id, 11);
        for end in first + 1..records.len() {
            assert_eq!(
                parse(&records[..end]).unwrap_err().kind(),
                ErrorKind::InvalidData
            );
        }
    }

    #[test]
    fn reject_invalid_record_lengths() {
        let mut record = cpu_record(1, 0, 0, 0, 0);
        let size = u32::try_from(record.len()).unwrap();
        for length in (0..size).chain([size + 1, u32::MAX]) {
            record[..size_of::<u32>()].copy_from_slice(&length.to_le_bytes());
            assert_eq!(
                parse(&record).unwrap_err().kind(),
                ErrorKind::InvalidData,
                "record length {length}"
            );
        }
    }
}

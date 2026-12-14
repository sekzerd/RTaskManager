//! CPU topology: physical cores and their efficiency classes (Intel's P and E
//! cores), and the L1/L2/L3 caches — the hardware facts the Performance page
//! shows under the CPU chart.

use rtm_types::CpuTopology;
use windows::Win32::System::SystemInformation::{
    CACHE_RELATIONSHIP, CacheData, CacheUnified, GetLogicalProcessorInformationEx, RelationAll,
    RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

/// Reads the topology once; it cannot change while the machine runs.
pub fn cpu_topology() -> CpuTopology {
    let mut topology = CpuTopology::default();

    let mut length = 0u32;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut length);
    }
    if length == 0 {
        return topology;
    }
    let mut buffer = vec![0u8; length as usize];
    let read = unsafe {
        GetLogicalProcessorInformationEx(
            RelationAll,
            Some(buffer.as_mut_ptr() as *mut _),
            &mut length,
        )
    };
    if read.is_err() {
        return topology;
    }

    // The cores by efficiency class: the lowest class is the performance core
    // (P), every higher one the efficiency cores (E).
    let mut classes: std::collections::BTreeMap<u8, usize> = std::collections::BTreeMap::new();

    let mut offset = 0usize;
    while offset + std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= buffer.len() {
        let entry = unsafe {
            &*(buffer.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX)
        };
        let size = entry.Size as usize;
        if size == 0 || offset + size > buffer.len() {
            break;
        }
        if entry.Relationship == RelationProcessorCore {
            let processor = unsafe { &entry.Anonymous.Processor };
            *classes.entry(processor.EfficiencyClass).or_insert(0) += 1;
            topology.logical += processor.GroupMask[0].Mask.count_ones() as usize;
        } else if entry.Relationship == windows::Win32::System::SystemInformation::RelationCache {
            let cache: &CACHE_RELATIONSHIP = unsafe { &entry.Anonymous.Cache };
            // Instruction caches would double L1: Task Manager counts the data
            // and unified ones.
            let counts = cache.Type == CacheUnified || cache.Type == CacheData;
            if counts {
                let size = cache.CacheSize as u64;
                match cache.Level {
                    1 => {
                        topology.l1_bytes += size;
                        topology.l1_caches += 1;
                    }
                    2 => {
                        topology.l2_bytes += size;
                        topology.l2_caches += 1;
                    }
                    3 => {
                        topology.l3_bytes += size;
                        topology.l3_caches += 1;
                    }
                    _ => {}
                }
            }
        }
        offset += size;
    }

    topology.physical_cores = classes.values().sum();
    if let Some((_, performance)) = classes.iter().next() {
        topology.performance_cores = *performance;
        topology.efficiency_cores = topology.physical_cores - performance;
    }
    topology.hybrid = classes.len() > 1;
    topology
}

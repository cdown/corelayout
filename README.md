# corelayout

corelayout is a small Rust library for querying CPU topology on Windows 10
and later.

Features

- View processor groups, physical cores and logical processors
- Shared LLC and NUMA nodes
- Efficiency classes, eg. for picking out the faster cores on a hybrid CPU
- Check which CPUs are parked or reserved
- Read and set the default CPU sets for the current process

## Example

```rust
use std::collections::BTreeMap;

fn main() -> std::io::Result<()> {
    let mut cores = BTreeMap::new();

    for cpu in corelayout::cpu_sets()? {
        cores
            .entry((cpu.group, cpu.core_index))
            .or_insert_with(Vec::new)
            .push(cpu.logical_processor_index);
    }

    for ((group, core), processors) in cores {
        println!("group {group}, core {core}, logical processors {processors:?}");
    }
    Ok(())
}
```

## Process defaults

CPU set IDs are unique across groups. To use the available CPU sets in
group 0, for example, pass their IDs to `set_process_default_cpu_sets()`.

```rust,no_run
use corelayout::{CpuSet, cpu_sets, set_process_default_cpu_sets};

fn main() -> std::io::Result<()> {
    let ids: Vec<_> = cpu_sets()?
        .into_iter()
        .filter(CpuSet::is_available)
        .filter(|cpu| cpu.group == 0)
        .map(|cpu| cpu.id)
        .collect();

    if !ids.is_empty() {
        set_process_default_cpu_sets(&ids)?;
    }
    Ok(())
}
```

This affects all threads without their own CPU set selection. Pass `&[]`
to clear it. If you want to restore the previous defaults, save the
result of `corelayout::process_default_cpu_sets()?` first.

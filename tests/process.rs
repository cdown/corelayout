//! Exercise process defaults in a child so other tests keep their scheduling policy.

use std::{io, process::Command};

#[test]
fn replace_clear_and_restore_process_defaults() -> io::Result<()> {
    const CHILD: &str = "CORELAYOUT_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let status = Command::new(std::env::current_exe()?)
            .args(["--exact", "replace_clear_and_restore_process_defaults"])
            .env(CHILD, "1")
            .status()?;
        assert!(
            status.success(),
            "failed to change CPU sets in child ({status})"
        );
        return Ok(());
    }

    let previous = corelayout::process_default_cpu_sets()?;
    let ids: Vec<_> = corelayout::cpu_sets()?
        .into_iter()
        .filter(corelayout::CpuSet::is_available)
        .take(2)
        .map(|cpu| cpu.id)
        .collect();
    assert!(!ids.is_empty(), "no CPU sets available to the child");
    for count in (1..=ids.len()).rev() {
        corelayout::set_process_default_cpu_sets(&ids[..count])?;
        let selected = corelayout::process_default_cpu_sets()?;
        assert_eq!(selected.len(), count);
        for id in &ids[..count] {
            assert!(
                selected.contains(id),
                "CPU set {id} missing from {selected:?}"
            );
        }
    }
    corelayout::set_process_default_cpu_sets(&[])?;
    assert!(corelayout::process_default_cpu_sets()?.is_empty());
    corelayout::set_process_default_cpu_sets(&previous)?;
    assert_eq!(corelayout::process_default_cpu_sets()?, previous);
    Ok(())
}
